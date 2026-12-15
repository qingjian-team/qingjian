//! 端侧轻量字音约束与 `head` 行剪枝索引（与训练侧 `train/p2c/constraints.py` 对齐）。
//!
//! 从词库单字读音在初始化时一次性构建「音节 / 声母 / ASCII 字面 → 词表 token ID」倒排表；
//! 束搜索每步只计算各活性束允许的合法 token 并集（通常仅 100–450 行，替代全量 8,022 行 `head` 投影），
//! 同步消除读音漂移幻觉并大幅降低输出层延迟。`GenerationMode::Typo` 保持放行以保留纠错逃生口。

use std::collections::HashMap;

use qingjian_core::sentence::GenerationMode;

use super::vocab::{EOS, UNK, Vocab};

/// 与训练侧 `p2c/format.py` 一致的行内 ASCII 符号白名单。
fn is_inline_ascii_literal(ch: char) -> bool {
    ch.is_ascii_alphanumeric()
        || matches!(
            ch,
            '.' | '_'
                | '-'
                | '+'
                | '/'
                | ','
                | ':'
                | ';'
                | '%'
                | '@'
                | '#'
                | '&'
                | '='
                | '('
                | ')'
                | '!'
                | '?'
                | '$'
        )
}

/// 声母提取（与 `train/p2c/corrupt.py` 一致：`zh/ch/sh` 取前两字母，其余取首字母）。
fn syllable_initial(syl: &str) -> &str {
    if syl.starts_with("zh") || syl.starts_with("ch") || syl.starts_with("sh") {
        &syl[..2]
    } else if !syl.is_empty() {
        &syl[..1]
    } else {
        ""
    }
}

/// 预构建的倒排字音索引（跨查询共享，只读）。
#[derive(Debug, Clone)]
pub(crate) struct PhoneticIndex {
    /// 完整拼音音节（如 `"tian"`）→ 词表内所有该读音汉字的 token ID（升序去重）。
    syllable_tokens: HashMap<String, Vec<u32>>,
    /// 声母（如 `"t"`, `"zh"`）→ 词表内该声母汉字的 token ID（供 `Abbreviated` 模式）。
    initial_tokens: HashMap<String, Vec<u32>>,
    /// 排序后的 `(音节, token 列表)`，供 `Partial` 模式对末残缺音节做前缀匹配。
    all_syllables: Vec<(String, Vec<u32>)>,
    /// 小写 ASCII 字节 → 词表内对应的大小写/符号 token ID（如 `b'a' -> ['a', 'A']`）。
    ascii_tokens: HashMap<u8, Vec<u32>>,
    /// 英文词间空格 token（存在时允许插在英文字母后，不消耗输入键）。
    space_tok: Option<u32>,
    /// 按 token ID 索引的单字全部合法读音（供状态转移 `advance`）。
    token_readings: Vec<Vec<String>>,
    /// 按 token ID 索引的单字符（用于快速判 ASCII / 空格）。
    token_char: Vec<Option<char>>,
}

impl PhoneticIndex {
    /// 从词表与词库单字读音表构建倒排索引。
    pub fn build(vocab: &Vocab, readings: &[(char, Vec<String>)]) -> Self {
        let vocab_len = vocab.len();
        let mut syllable_tokens: HashMap<String, Vec<u32>> = HashMap::new();
        let mut initial_tokens: HashMap<String, Vec<u32>> = HashMap::new();
        let mut token_readings: Vec<Vec<String>> = vec![Vec::new(); vocab_len];
        let mut token_char: Vec<Option<char>> = vec![None; vocab_len];
        let mut ascii_tokens: HashMap<u8, Vec<u32>> = HashMap::new();

        for (id, ch) in vocab.single_chars() {
            let idx = id as usize;
            if idx < vocab_len {
                token_char[idx] = Some(ch);
            }
            if is_inline_ascii_literal(ch) {
                ascii_tokens
                    .entry(ch.to_ascii_lowercase() as u8)
                    .or_default()
                    .push(id);
            }
        }
        let space_tok = {
            let id = vocab.encode_char(' ');
            (id != UNK).then_some(id)
        };

        for (ch, syls) in readings {
            if ch.is_ascii() {
                continue;
            }
            let tok = vocab.encode_char(*ch);
            if tok == UNK || (tok as usize) >= vocab_len {
                continue;
            }
            let entry = &mut token_readings[tok as usize];
            for raw in syls {
                let syl = raw.trim().to_ascii_lowercase();
                if syl.is_empty() || !syl.bytes().all(|b| b.is_ascii_lowercase()) {
                    continue;
                }
                if !entry.contains(&syl) {
                    entry.push(syl.clone());
                }
                syllable_tokens.entry(syl.clone()).or_default().push(tok);
                let init = syllable_initial(&syl);
                if !init.is_empty() {
                    initial_tokens.entry(init.to_owned()).or_default().push(tok);
                }
            }
        }

        for list in syllable_tokens.values_mut() {
            list.sort_unstable();
            list.dedup();
        }
        for list in initial_tokens.values_mut() {
            list.sort_unstable();
            list.dedup();
        }
        for list in ascii_tokens.values_mut() {
            list.sort_unstable();
            list.dedup();
        }
        let mut all_syllables: Vec<(String, Vec<u32>)> = syllable_tokens
            .iter()
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect();
        all_syllables.sort_by(|a, b| a.0.cmp(&b.0));

        Self {
            syllable_tokens,
            initial_tokens,
            all_syllables,
            ascii_tokens,
            space_tok,
            token_readings,
            token_char,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.syllable_tokens.is_empty()
    }
}

/// 单条束的字音对齐状态：已消费到的规范键位置集合（通常 1–3 个）+ 末字符属性。
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct BeamConstraintState {
    positions: Vec<u16>,
    last_is_ascii_alpha: bool,
    last_is_space: bool,
}

impl BeamConstraintState {
    pub fn initial() -> Self {
        Self {
            positions: vec![0],
            last_is_ascii_alpha: false,
            last_is_space: false,
        }
    }

    pub fn can_finish(&self, keys_len: usize) -> bool {
        !self.last_is_space && self.positions.contains(&(keys_len as u16))
    }
}

/// 单次查询的轻量字音约束器。
pub(crate) struct InputConstraint<'a> {
    index: &'a PhoneticIndex,
    keys: String,
    mode: GenerationMode,
}

impl<'a> InputConstraint<'a> {
    /// 构造约束器；`Typo` 模式、空键或索引为空时返回 `None`（走无约束路径）。
    pub fn new(index: &'a PhoneticIndex, keys: &str, mode: GenerationMode) -> Option<Self> {
        if index.is_empty() || mode == GenerationMode::Typo {
            return None;
        }
        let norm: String = keys
            .chars()
            .filter(|&c| c != '\'')
            .map(|c| c.to_ascii_lowercase())
            .collect();
        if norm.is_empty() || !norm.is_ascii() || norm.len() > u16::MAX as usize {
            return None;
        }
        Some(Self {
            index,
            keys: norm,
            mode,
        })
    }

    pub fn keys_len(&self) -> usize {
        self.keys.len()
    }

    /// 列出该状态下所有合法的下一步 token（升序去重；含允许结束时的 `EOS`）。
    pub fn allowed_tokens(
        &self,
        state: &BeamConstraintState,
        forbidden: &[u32],
        block_eos: bool,
    ) -> Vec<u32> {
        let mut out: Vec<u32> = Vec::with_capacity(256);
        let bytes = self.keys.as_bytes();
        let total = bytes.len();

        for &pos_u16 in &state.positions {
            let pos = pos_u16 as usize;
            if pos == total {
                if !block_eos && !state.last_is_space {
                    out.push(EOS);
                }
                continue;
            }
            if pos > total {
                continue;
            }
            // ASCII 字面（英文/数字/行内符号）永远作为逃生口保留
            if let Some(toks) = self.index.ascii_tokens.get(&bytes[pos]) {
                if state.last_is_space {
                    // 空格后面只允许英文字母
                    for &tok in toks {
                        if self
                            .index
                            .token_char
                            .get(tok as usize)
                            .and_then(|c| *c)
                            .is_some_and(|c| c.is_ascii_alphabetic())
                        {
                            out.push(tok);
                        }
                    }
                } else {
                    out.extend_from_slice(toks);
                }
            }
            if state.last_is_space {
                continue;
            }
            // 完整拼音音节（最长 6 字母：zhuang/chuang/shuang）
            let max_len = 6.min(total - pos);
            for len in 1..=max_len {
                let slice = &self.keys[pos..pos + len];
                if !slice.bytes().all(|b| b.is_ascii_lowercase()) {
                    break;
                }
                if let Some(toks) = self.index.syllable_tokens.get(slice) {
                    out.extend_from_slice(toks);
                }
            }
            // 简拼模式：允许按首字母 / 双字母声母匹配
            if self.mode == GenerationMode::Abbreviated {
                let b0 = bytes[pos];
                if b0.is_ascii_lowercase() {
                    if let Some(toks) = self.index.initial_tokens.get(&self.keys[pos..pos + 1]) {
                        out.extend_from_slice(toks);
                    }
                    if pos + 2 <= total {
                        let two = &self.keys[pos..pos + 2];
                        if matches!(two, "zh" | "ch" | "sh")
                            && let Some(toks) = self.index.initial_tokens.get(two)
                        {
                            out.extend_from_slice(toks);
                        }
                    }
                }
            }
            // 末残缺音节模式：允许以 `keys[pos..]` 为前缀的完整拼音音节消费到末尾
            if self.mode == GenerationMode::Partial {
                let rem = &self.keys[pos..];
                if rem.len() <= 6 && rem.bytes().all(|b| b.is_ascii_lowercase()) {
                    let start = self
                        .index
                        .all_syllables
                        .partition_point(|(s, _)| s.as_str() < rem);
                    for (syl, toks) in &self.index.all_syllables[start..] {
                        if !syl.starts_with(rem) {
                            break;
                        }
                        out.extend_from_slice(toks);
                    }
                }
            }
        }

        if state.last_is_ascii_alpha
            && !state.last_is_space
            && let Some(sp) = self.index.space_tok
        {
            out.push(sp);
        }

        if !forbidden.is_empty() {
            out.retain(|tok| !forbidden.contains(tok));
        }
        out.sort_unstable();
        out.dedup();
        out
    }

    /// 生成了 `tok` 后推进状态；若无法合法消费输入则返回 `None`。
    pub fn advance(&self, state: &BeamConstraintState, tok: u32) -> Option<BeamConstraintState> {
        if self.index.space_tok == Some(tok) {
            if state.last_is_ascii_alpha && !state.last_is_space {
                return Some(BeamConstraintState {
                    positions: state.positions.clone(),
                    last_is_ascii_alpha: false,
                    last_is_space: true,
                });
            }
            return None;
        }

        let ch = self.index.token_char.get(tok as usize).and_then(|c| *c)?;
        let bytes = self.keys.as_bytes();
        let total = bytes.len();
        let mut next_pos: Vec<u16> = Vec::with_capacity(4);

        if is_inline_ascii_literal(ch) {
            if state.last_is_space && !ch.is_ascii_alphabetic() {
                return None;
            }
            let target_b = ch.to_ascii_lowercase() as u8;
            for &pos_u16 in &state.positions {
                let pos = pos_u16 as usize;
                if pos < total && bytes[pos] == target_b {
                    next_pos.push((pos + 1) as u16);
                }
            }
            if next_pos.is_empty() {
                return None;
            }
            next_pos.sort_unstable();
            next_pos.dedup();
            return Some(BeamConstraintState {
                positions: next_pos,
                last_is_ascii_alpha: ch.is_ascii_alphabetic(),
                last_is_space: false,
            });
        }

        if state.last_is_space {
            return None;
        }
        let readings = self.index.token_readings.get(tok as usize)?;
        if readings.is_empty() {
            return None;
        }
        for &pos_u16 in &state.positions {
            let pos = pos_u16 as usize;
            if pos >= total {
                continue;
            }
            let rest = &self.keys[pos..];
            for r in readings {
                if rest.starts_with(r.as_str()) {
                    next_pos.push((pos + r.len()) as u16);
                } else if self.mode == GenerationMode::Partial && r.starts_with(rest) {
                    next_pos.push(total as u16);
                }
                if self.mode == GenerationMode::Abbreviated {
                    let init = syllable_initial(r);
                    if !init.is_empty() && rest.starts_with(init) {
                        next_pos.push((pos + init.len()) as u16);
                    }
                }
            }
        }
        if next_pos.is_empty() {
            return None;
        }
        next_pos.sort_unstable();
        next_pos.dedup();
        Some(BeamConstraintState {
            positions: next_pos,
            last_is_ascii_alpha: false,
            last_is_space: false,
        })
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;

    #[test]
    fn full_and_partial_and_mixed_ascii_constraints() {
        let vocab = Vocab::from_json(
            r#"{"tokens": ["<pad>", "<unk>", "<eos>", "<sep>", "今", "天", "气", "金", "r", "R", "u", "s", "t", " "]}"#,
            Path::new("vocab.json"),
        )
        .unwrap();
        let readings = vec![
            ('今', vec!["jin".to_owned()]),
            ('金', vec!["jin".to_owned()]),
            ('天', vec!["tian".to_owned()]),
            ('气', vec!["qi".to_owned()]),
        ];
        let idx = PhoneticIndex::build(&vocab, &readings);

        let c = InputConstraint::new(&idx, "jintian", GenerationMode::Full).unwrap();
        let s0 = BeamConstraintState::initial();
        let a0 = c.allowed_tokens(&s0, &[0, 1, 3], true);
        assert!(a0.contains(&vocab.encode_char('今')));
        assert!(a0.contains(&vocab.encode_char('金')));
        assert!(!a0.contains(&vocab.encode_char('天')));
        assert!(!a0.contains(&EOS));

        let s1 = c.advance(&s0, vocab.encode_char('今')).unwrap();
        let a1 = c.allowed_tokens(&s1, &[0, 1, 3], false);
        assert!(a1.contains(&vocab.encode_char('天')));
        assert!(!a1.contains(&vocab.encode_char('今')));

        let s2 = c.advance(&s1, vocab.encode_char('天')).unwrap();
        assert!(s2.can_finish(c.keys_len()));
        let a2 = c.allowed_tokens(&s2, &[0, 1, 3], false);
        assert_eq!(a2, vec![EOS]);

        // Partial 末尾残缺音节 `jintia` 仍允许 `天`
        let cp = InputConstraint::new(&idx, "jintia", GenerationMode::Partial).unwrap();
        let sp1 = cp.advance(&s0, vocab.encode_char('今')).unwrap();
        let ap1 = cp.allowed_tokens(&sp1, &[0, 1, 3], false);
        assert!(ap1.contains(&vocab.encode_char('天')));
        let sp2 = cp.advance(&sp1, vocab.encode_char('天')).unwrap();
        assert!(sp2.can_finish(cp.keys_len()));

        // 中英混输 `jinrust`
        let cm = InputConstraint::new(&idx, "jinrust", GenerationMode::Full).unwrap();
        let sm1 = cm.advance(&s0, vocab.encode_char('今')).unwrap();
        let am1 = cm.allowed_tokens(&sm1, &[0, 1, 3], false);
        assert!(am1.contains(&vocab.encode_char('r')));
        assert!(am1.contains(&vocab.encode_char('R')));
    }
}
