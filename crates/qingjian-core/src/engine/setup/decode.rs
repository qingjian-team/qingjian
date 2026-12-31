//! 把缓冲区里的键解成读法：双拼 / 注音的解码、混输与简拼的多条读法，以及光标后剩余段的显示。

use std::sync::Arc;

use crate::engine::decoded::{EngineDecoded, raw_keys};
use crate::engine::keys::marked_rest;
use crate::engine::query::RawDisplay;
use crate::shuangpin::{Decoded, Layout};
use crate::{Candidate, CandidateKind, Engine};

impl Engine {
    /// 双拼开着时把一段键解成全拼；全拼下为 `None`，调用方原样用键。
    pub(in crate::engine) fn decode(&self, keys: &str) -> Option<EngineDecoded> {
        if self.zhuyin {
            Some(EngineDecoded::Zhuyin(crate::zhuyin::decode(keys)))
        } else {
            self.shuangpin
                .as_deref()
                .map(|layout| EngineDecoded::Shuangpin(layout.decode_fuzzy(keys, &self.fuzzy)))
        }
    }

    /// 双拼（含同时接受全拼、多韵母自定义双拼）或注音下，整段键能否完整解码（不含残缺音节或未解尾巴）。
    /// 双拼混输开着时同时识别纯双拼、纯全拼以及两者在音节边界交替的读法（如 `mwyou` = `mei'you`、`vexie` = `zhe'xie`）。
    pub(in crate::engine) fn shuangpin_mixed_is_complete(&self, keys: &str) -> bool {
        if self.zhuyin {
            return self
                .decode(keys)
                .is_some_and(|d| d.is_complete() && !d.pinyin().is_empty());
        }
        let Some(layout) = self.shuangpin.as_deref() else {
            return false;
        };
        let pure = layout.decode_fuzzy(keys, &self.fuzzy);
        if pure.is_complete() && !pure.pinyin().is_empty() {
            return true;
        }
        if self.shuangpin_full_pinyin && self.is_fully_segmentable(keys) {
            return true;
        }
        self.shuangpin_readings(layout, keys)
            .iter()
            .any(|r| r.is_complete() && !r.pinyin().is_empty())
    }

    /// 一段键在当前方案下最合理的那条读法，学习键、云联想与中英混输的显示都用它：
    /// 全拼、注音与只有一条读法的双拼就是 [`Self::decode`]；双拼有多条读法时见 [`Self::best_shuangpin_reading`]。
    pub(in crate::engine) fn best_decoded(&self, keys: &str) -> Option<EngineDecoded> {
        let Some(layout) = self.shuangpin.as_deref().filter(|_| !self.zhuyin) else {
            return self.decode(keys);
        };
        let (readings, best) = self.best_shuangpin_reading(layout, keys)?;
        Some(EngineDecoded::Shuangpin(readings[best].clone()))
    }

    /// 双拼的全部读法（开了同时接受全拼时含全拼与交替混输），按键串缓存：同一次查询里好几处要看同一段键。
    fn shuangpin_readings(&self, layout: &Layout, keys: &str) -> Arc<[Decoded]> {
        if let Some(readings) = self.mixed_readings.borrow().readings(keys) {
            return readings;
        }
        let readings: Arc<[Decoded]> = if self.shuangpin_full_pinyin {
            layout.decode_mixed(keys, &self.fuzzy)
        } else {
            layout.decode_all_fuzzy(keys, &self.fuzzy)
        }
        .into();
        self.mixed_readings
            .borrow_mut()
            .insert(keys, readings.clone());
        readings
    }

    /// 双拼多条读法里整句得分最高的那条（连同全部读法与它的下标）。
    /// 有完整读法时只在完整的里挑，否则在解到底（没有解不动的尾巴）的里挑：
    /// 同时接受全拼时 `tongguo` 要读成 `tong'guo`，不是纯双拼的残读 `tuo'neng'gu'o…`。结果随读法一起缓存。
    pub(in crate::engine) fn best_shuangpin_reading(
        &self,
        layout: &Layout,
        keys: &str,
    ) -> Option<(Arc<[Decoded]>, usize)> {
        let readings = self.shuangpin_readings(layout, keys);
        if readings.len() <= 1 {
            return (!readings.is_empty()).then_some((readings, 0));
        }
        if let Some(best) = self.mixed_readings.borrow().best(keys) {
            return Some((readings, best));
        }
        let complete = |r: &Decoded| r.is_complete() && !r.pinyin().is_empty();
        let resolved = |r: &Decoded| r.tail().is_empty() && !r.pinyin().is_empty();
        let pool: Vec<usize> = if readings.iter().any(complete) {
            (0..readings.len())
                .filter(|&i| complete(&readings[i]))
                .collect()
        } else if readings.iter().any(resolved) {
            (0..readings.len())
                .filter(|&i| resolved(&readings[i]))
                .collect()
        } else {
            (0..readings.len()).collect()
        };
        let mut best = pool[0];
        if pool.len() > 1 {
            // 都解不到底时先比谁解得多，再比分
            let mut best_covered = 0;
            let mut best_score = f64::NEG_INFINITY;
            for &index in &pool {
                let reading = &readings[index];
                let covered = keys.len() - reading.tail().len();
                let score = reading
                    .segmentation()
                    .and_then(|seg| self.convert_sentence(&seg.patterns(), true))
                    .filter(|conversion| !conversion.has_placeholder())
                    .map_or(f64::NEG_INFINITY, |conversion| conversion.score);
                if covered > best_covered || (covered == best_covered && score > best_score) {
                    best = index;
                    best_covered = covered;
                    best_score = score;
                }
            }
        }
        self.mixed_readings.borrow_mut().set_best(keys, best);
        Some((readings, best))
    }

    /// 一段键的全部读法：纯双拼（含自定义双拼一键多韵展开）或注音，开了混输时还有全拼与两种打法交替的读法；
    /// 双拼下出现不可解断尾时会自动用字节偏移 DAG 补充高质量简拼/混拼读法，开了 `shuangpin_abbreviation` 时
    /// 即使纯双拼可完整解码也会同时产出简拼与双拼+简拼混拼读法。
    /// 第一条是主读法，拼音行、尾巴与上屏消耗默认按它算；其余读法参与候选与整句比分数。
    pub(in crate::engine) fn decode_readings(&self, keys: &str) -> Vec<EngineDecoded> {
        let mut readings: Vec<EngineDecoded> = match (
            self.zhuyin,
            self.shuangpin.as_deref(),
            self.shuangpin_full_pinyin,
        ) {
            (false, Some(layout), true) => layout
                .decode_mixed(keys, &self.fuzzy)
                .into_iter()
                .map(EngineDecoded::Shuangpin)
                .collect(),
            (false, Some(layout), false) => layout
                .decode_all_fuzzy(keys, &self.fuzzy)
                .into_iter()
                .map(EngineDecoded::Shuangpin)
                .collect(),
            _ => self.decode(keys).into_iter().collect(),
        };
        if !self.zhuyin && self.shuangpin.is_some() {
            let all_broken = !readings.is_empty() && readings.iter().all(|r| !r.tail().is_empty());
            if self.shuangpin_abbreviation || all_broken {
                let rescue_only = !self.shuangpin_abbreviation;
                for (decoded, _) in self.shuangpin_abbr_readings(keys, &readings, rescue_only) {
                    if !readings
                        .iter()
                        .any(|existing| existing.pinyin() == decoded.pinyin())
                    {
                        readings.push(decoded);
                    }
                }
            }
        }
        readings
    }

    /// 光标后剩余拼音的显示形式：双拼先解码；能切就按音节用 `'` 连上，切不动就原样。
    /// 只用形码时剩余段是编码，原样显示。双拼「显示按键」的剩余段另见 [`Self::shuangpin_raw_display`]。
    pub(in crate::engine) fn marked_rest(&self, rest: &str) -> String {
        if self.code_only() {
            return rest.to_owned();
        }
        if self.nine_key {
            return self.nine_key_rest(rest);
        }
        if self.stroke {
            return crate::stroke::format_preedit(rest);
        }
        match self.decode(rest) {
            Some(decoded) => decoded.marked(),
            None => marked_rest(rest, self.fuzzy_trie.as_ref()),
        }
    }

    /// 双拼「显示按键」的分段显示（作用域 + 光标后剩余段），两个开关都关着或不是双拼时为 `None`。
    /// `scope` 给出作用域的显示串，以及它是不是以落单声母结尾；`top` 是首选。
    ///
    /// 首选就是在打的英文词（`hello`）时整个原样显示：开着「显示按键」的人常在双拼里打英文，切成音节反而认不出。
    /// 光标落在完整音节边界时，剩余段也按音节插入 `'`，两段之间补一个；
    /// 作用域以落单声母结尾（如 `k|dfa`、`kdf|a`）时剩余段保持原样、不插 `'`，避免把同一音节拆断。
    pub(in crate::engine) fn shuangpin_raw_display(
        &self,
        top: Option<&Candidate>,
        scope: impl FnOnce() -> (String, bool),
    ) -> Option<RawDisplay> {
        if self.shuangpin.is_none() || !(self.shuangpin_raw_preedit || self.shuangpin_raw_window) {
            return None;
        }
        let raw_rest = self.composition.rest();
        let keys = self.composition.scope();
        let english = top.is_some_and(|top| {
            top.kind == CandidateKind::English
                && top
                    .text
                    .get(..keys.len())
                    .is_some_and(|typed| typed.eq_ignore_ascii_case(keys))
        });
        let (scope, pending_initial) = if english {
            (keys.to_owned(), true)
        } else {
            scope()
        };
        if raw_rest.is_empty() || pending_initial {
            return Some(RawDisplay {
                scope,
                rest: raw_rest.to_owned(),
            });
        }
        let mut rest = self
            .direct_aux_raw_keys(raw_rest)
            .unwrap_or_else(|| raw_keys(self.best_decoded(raw_rest).as_ref(), raw_rest).0);
        if !scope.is_empty() && !scope.ends_with('\'') && !rest.starts_with('\'') {
            rest.insert(0, '\'');
        }
        Some(RawDisplay { scope, rest })
    }
}
