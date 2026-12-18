//! 一次上屏消耗了哪段键：作用域字节数、按输入串记学习的键、简拼记录键、接受了哪些敲错。

use crate::candidate::Candidate;
use crate::engine::keys::choice_key;
use crate::engine::{ABBREVIATION_CHOICE_PREFIX, Engine};

impl Engine {
    /// 这个候选上屏算接受了哪些音节级敲错：词图里靠敲错变体对上的音节，加上整段纠错落在的那个音节（吃到了编辑处才算）。
    /// 双拼不记（键与全拼对不上）。
    pub(in crate::engine) fn accepted_typos(&self, candidate: &Candidate) -> Vec<(String, String)> {
        let keys = self.composition.scope();
        if self.nine_key || self.decode(keys).is_some() {
            return Vec::new();
        }
        match self.active_correction(keys) {
            Some(c) => {
                let alignment = self.align(&c.corrected, &candidate.syllables);
                let mut typos = alignment.typos;
                typos.extend(c.typo_pair(alignment.consumed));
                typos
            }
            None => self.align(keys, &candidate.syllables).typos,
        }
    }

    /// 候选消耗多少作用域字节，以及按输入串记学习用的键（候选覆盖的那段全拼字母）。
    /// 纠错生效时按纠正后的拼音算，再按那处编辑换算回原串；双拼按解出的全拼算，再换算回键数。
    pub(in crate::engine) fn consumed_by(&self, candidate: &Candidate) -> (usize, String) {
        let keys = self.composition.scope();
        // 九宫格：按音节长度消耗，学习键用候选自己的拼音（与全拼共用）
        if self.nine_key {
            return (
                self.nine_key_consumed(candidate),
                candidate.syllables.concat(),
            );
        }
        // 双拼直接辅码：按最近一次查询记下的精确字节数消耗（把 3 键辅码 / 5 键聚拢锁一并吃净），
        // 学习键仍用解码后的纯全拼串（不含辅码与聚拢键）
        if self.direct_aux_active() {
            let snapshot = self.direct_aux_consumptions.borrow();
            if snapshot.scope == keys
                && let Some(&(_, _, _, consumed)) =
                    snapshot.consumptions.iter().find(|(t, k, s, _)| {
                        t == &candidate.text && *k == candidate.kind && s == &candidate.syllables
                    })
            {
                return (consumed.min(keys.len()), candidate.syllables.concat());
            }
            drop(snapshot);
            if let Some(result) = self.direct_aux_consumed_fallback(keys, candidate) {
                return result;
            }
        }
        // 纯五笔 `z` 临时拼音反查：去掉前导 `z` 对齐拼音，吃满整段连 `z` 一起消耗
        if let Some(body) = self.wubi_temp_pinyin(keys) {
            let body_consumed = match self.active_correction(body) {
                Some(c) => c
                    .edit
                    .to_original(self.align(&c.corrected, &candidate.syllables).consumed)
                    .min(body.len()),
                None => self.align(body, &candidate.syllables).consumed,
            };
            return (1 + body_consumed, choice_key(body, body_consumed));
        }
        // 英文头 + 拼音尾整句（`firefoxliulanqi` → Firefox浏览器、`githubvhhc` → GitHub账号）：
        // 候选音节首项是英文头原字母，上屏吃掉整段，学习键为「英文头 + 尾段全拼」。
        if !self.zhuyin
            && candidate.kind == crate::candidate::CandidateKind::Sentence
            && let Some(head) = self.split_english_head(keys)
            && candidate
                .syllables
                .first()
                .is_some_and(|first| first == &keys[..head.head_len])
        {
            let tail_key = self.choice_input_key(&keys[head.head_len..]);
            return (keys.len(), format!("{}{tail_key}", &keys[..head.head_len]));
        }
        // 句末中英混输（`woderust` → 我的rust、`duanhash` → 短hash）：候选音节最后一项是尾段英文原字母，
        // 上屏吃掉整段拼音头 + 英文尾，学习键记为「头段全拼 + 英文尾」（不落入整段纠错对齐）。
        if !self.zhuyin
            && candidate.kind == crate::candidate::CandidateKind::Sentence
            && let Some(tail) = self.split_english_tail(keys)
            && candidate
                .syllables
                .last()
                .is_some_and(|last| last == &keys[tail.head_len..])
        {
            let head_key = self.choice_input_key(&keys[..tail.head_len]);
            return (keys.len(), format!("{head_key}{}", &keys[tail.head_len..]));
        }
        // 双拼断尾纠错生效：按纠正后的双拼串解出全拼对齐，再经编辑映射回原缓冲区的字节消费量
        if let Some(layout) = self.shuangpin.as_deref()
            && let Some(c) = self.active_correction(keys)
        {
            let decoded = layout.decode_fuzzy(&c.corrected, &self.fuzzy);
            let pinyin_len = self.align(decoded.pinyin(), &candidate.syllables).consumed;
            if pinyin_len > 0 {
                let corrected_keys = decoded.keys_for(pinyin_len);
                let consumed = c.edit.to_original(corrected_keys).min(keys.len());
                return (consumed, choice_key(decoded.pinyin(), pinyin_len));
            }
        }
        // 混输时候选可能来自全拼或交替读法：挑对得上最多音节的那条读法换算键数与学习键
        let readings = self.decode_readings(keys);
        if !readings.is_empty() {
            let mut best: Option<(usize, String)> = None;
            for decoded in &readings {
                let pinyin_len = self.align(decoded.pinyin(), &candidate.syllables).consumed;
                if pinyin_len == 0 {
                    continue;
                }
                let consumed = decoded.keys_for(pinyin_len);
                if best
                    .as_ref()
                    .is_none_or(|(keys_used, _)| consumed > *keys_used)
                {
                    best = Some((consumed, choice_key(decoded.pinyin(), pinyin_len)));
                }
            }
            if let Some(best) = best {
                return best;
            }
        }
        let consumed = match self.active_correction(keys) {
            Some(c) => c
                .edit
                .to_original(self.align(&c.corrected, &candidate.syllables).consumed)
                .min(keys.len()),
            None => self.align(keys, &candidate.syllables).consumed,
        };
        (consumed, choice_key(keys, consumed))
    }

    /// 整段作用域对应的候选（英文词、云端词、快捷候选）：吃掉全部键，学习键是整段全拼。
    pub(in crate::engine) fn whole_scope(&self) -> (usize, String) {
        let keys = self.composition.scope();
        let input = match self.decode(keys) {
            Some(decoded) => choice_key(decoded.pinyin(), decoded.pinyin().len()),
            None => choice_key(keys, keys.len()),
        };
        (keys.len(), input)
    }

    /// 选了一个多音节词时它的简拼记录键（[`ABBREVIATION_CHOICE_PREFIX`] + 各音节首字母）：用全拼选过的词，
    /// 下次打简拼也排在前面（`shishan` 选过 屎山，`ss` 也排它在前）。和真在简拼下的选择分开记：
    /// 在 `zj` 下选过 自己 的不被全拼选的 直接 盖过，`cd` 原样上屏的英文也不被全拼选的 才对 挤到后面。
    /// 只有全拼这样记：双拼、注音、九宫格的同一串键是别的意思；不足两个音节或就是敲的那串键时为空串。
    pub(in crate::engine) fn abbreviation_key(&self, syllables: &[String], input: &str) -> String {
        if syllables.len() < 2 || self.shuangpin.is_some() || self.zhuyin || self.nine_key {
            return String::new();
        }
        let key: String = syllables.iter().filter_map(|s| s.chars().next()).collect();
        if key == input {
            String::new()
        } else {
            format!("{ABBREVIATION_CHOICE_PREFIX}{key}")
        }
    }
}
