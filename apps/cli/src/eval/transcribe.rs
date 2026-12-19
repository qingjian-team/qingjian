//! 汉字 → 全拼：按语言模型把句子切成词（[`segment_text`]），每个词查词库里的读音，
//! 词库没有的词退到逐字查；多音字取词库里那个词（或那个字最常用）的读音。任何一个字查不到就放弃这句。

use std::collections::HashMap;

use qingjian_core::sentence::{LanguageModel, segment_text};
use qingjian_dictionary::Dictionary;

/// 汉字到读音的反查表。
pub struct Transcriber {
    /// 词文本 → 无分隔全拼；同一个词多个读音时取词频最高的。
    readings: HashMap<String, (String, u32)>,
}

impl Transcriber {
    /// 从词库（主词库 + 附加词库）建反查表。
    pub fn new<'a>(dictionaries: impl IntoIterator<Item = &'a Dictionary>) -> Self {
        let mut readings: HashMap<String, (String, u32)> = HashMap::new();
        for dictionary in dictionaries {
            for entry in dictionary.entries() {
                let pinyin: String = entry.pinyin.split(' ').collect();
                match readings.get_mut(entry.text) {
                    Some(best) if best.1 >= entry.frequency => {}
                    Some(best) => *best = (pinyin, entry.frequency),
                    None => {
                        readings.insert(entry.text.to_owned(), (pinyin, entry.frequency));
                    }
                }
            }
        }
        Self { readings }
    }

    pub fn len(&self) -> usize {
        self.readings.len()
    }

    /// 一句纯汉字的全拼；有字查不到读音就 `None`。
    pub fn transcribe(&self, text: &str, model: &dyn LanguageModel) -> Option<String> {
        let words: Vec<String> = match segment_text(text, model) {
            Some(clauses) => clauses.into_iter().flatten().collect(),
            None => text.chars().map(String::from).collect(),
        };
        let mut pinyin = String::new();
        for word in &words {
            match self.readings.get(word) {
                Some((reading, _)) => pinyin.push_str(reading),
                None => {
                    for c in word.chars() {
                        let (reading, _) = self.readings.get(c.encode_utf8(&mut [0; 4]))?;
                        pinyin.push_str(reading);
                    }
                }
            }
        }
        Some(pinyin)
    }
}

/// 汉字 → 合法单字拼音集合，用于把冻结集里无分隔的全拼按原文精准切回逐字音节
/// （避免贪心切分把 `keneng` 切成 `ken'eng`、`tiqianganxie` 切成 `ti'qiang'an'xie`，
/// 导致双拼评测键码失真）。
pub struct CharReadings {
    /// 每个汉字对应的 `(音节, log 权重)`，按权重降序排列。
    by_char: HashMap<char, Vec<(String, f64)>>,
}

impl CharReadings {
    /// 从主词库与附加词库收集每个汉字的所有合法单字读音（单字与多字词里的对齐音节都计入）。
    pub fn new<'a>(dictionaries: impl IntoIterator<Item = &'a Dictionary>) -> Self {
        let mut counts: HashMap<char, HashMap<String, u64>> = HashMap::new();
        for dictionary in dictionaries {
            for entry in dictionary.entries() {
                let char_count = entry.text.chars().count();
                let syl_count = entry.pinyin.split(' ').count();
                if char_count == 0 || char_count != syl_count {
                    continue;
                }
                let weight = u64::from(entry.frequency).max(1);
                for (ch, syl) in entry.text.chars().zip(entry.pinyin.split(' ')) {
                    let syl = syl.to_ascii_lowercase();
                    let slot = counts.entry(ch).or_default().entry(syl).or_insert(0);
                    *slot = slot.saturating_add(weight);
                }
            }
        }
        let by_char = counts
            .into_iter()
            .map(|(ch, map)| {
                let mut list: Vec<(String, f64)> = map
                    .into_iter()
                    .map(|(syl, freq)| (syl, (freq as f64).ln_1p()))
                    .collect();
                list.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
                (ch, list)
            })
            .collect();
        Self { by_char }
    }

    /// 用原文汉字引导无分隔全拼切分：返回与 `text` 逐字对齐的音节序列。
    /// 任意位置无法按词库读音对齐时返回 `None`，由调用方回退到纯拼音切分。
    pub fn align(&self, text: &str, pinyin: &str) -> Option<Vec<String>> {
        let chars: Vec<char> = text.chars().collect();
        if chars.is_empty() {
            return None;
        }
        let py = pinyin.to_ascii_lowercase();
        let bytes = py.as_bytes();
        let n = chars.len();
        let m = bytes.len();

        // memo[i * (m + 1) + pos]: None = 未访问, Some(None) = 不可达, Some(Some((score, reading_idx)))
        let stride = m + 1;
        let mut memo: Vec<Option<Option<(f64, usize)>>> = vec![None; (n + 1) * stride];

        fn solve(
            i: usize,
            mut pos: usize,
            chars: &[char],
            py: &str,
            by_char: &HashMap<char, Vec<(String, f64)>>,
            memo: &mut [Option<Option<(f64, usize)>>],
            stride: usize,
        ) -> Option<(f64, usize)> {
            let bytes = py.as_bytes();
            while pos < bytes.len() && bytes[pos] == b'\'' {
                pos += 1;
            }
            let key = i * stride + pos;
            if let Some(cached) = memo[key] {
                return cached;
            }
            if i == chars.len() {
                let res = (pos == bytes.len()).then_some((0.0, 0));
                memo[key] = Some(res);
                return res;
            }
            let Some(readings) = by_char.get(&chars[i]) else {
                memo[key] = Some(None);
                return None;
            };
            let rest = &py[pos..];
            let mut best: Option<(f64, usize)> = None;
            for (idx, (syl, weight)) in readings.iter().enumerate() {
                if rest.starts_with(syl.as_str())
                    && let Some((tail_score, _)) =
                        solve(i + 1, pos + syl.len(), chars, py, by_char, memo, stride)
                {
                    let total = weight + tail_score;
                    if best.is_none_or(|(best_score, _)| total > best_score) {
                        best = Some((total, idx));
                    }
                }
            }
            memo[key] = Some(best);
            best
        }

        solve(0, 0, &chars, &py, &self.by_char, &mut memo, stride)?;

        let mut syllables = Vec::with_capacity(n);
        let mut pos = 0;
        for (i, ch) in chars.iter().enumerate() {
            while pos < m && bytes[pos] == b'\'' {
                pos += 1;
            }
            let (_, idx) = memo[i * stride + pos]??;
            let syl = &self.by_char[ch][idx].0;
            syllables.push(syl.clone());
            pos += syl.len();
        }
        Some(syllables)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use qingjian_core::sentence::NoLanguageModel;

    const SAMPLE: &str =
        "长\tzhang\t900\n长\tchang\t800\n大\tda\t1000\n长度\tchang du\t500\n度\tdu\t700\n";

    #[test]
    fn prefers_the_word_reading_over_the_most_common_char_reading() {
        let dictionary = Dictionary::parse(SAMPLE).unwrap();
        let transcriber = Transcriber::new([&dictionary]);
        // 没有语言模型时逐字：长 取词频高的 zhang
        assert_eq!(
            transcriber.transcribe("长大", &NoLanguageModel).as_deref(),
            Some("zhangda")
        );
        // 词库有「长度」这个词：整词查到 chang
        struct Model;
        impl LanguageModel for Model {
            fn log_prob(&self, _: Option<&str>, word: &str) -> Option<f64> {
                (word == "长度").then_some(-3.0)
            }
        }
        assert_eq!(
            transcriber.transcribe("长度", &Model).as_deref(),
            Some("changdu")
        );
        assert_eq!(transcriber.transcribe("长短", &NoLanguageModel), None);
    }

    #[test]
    fn char_readings_aligns_ambiguous_pinyin_by_text() {
        let sample = "\
可\tke\t1000\n\
能\tneng\t1000\n\
肯\tken\t500\n\
提\tti\t800\n\
前\tqian\t900\n\
感\tgan\t900\n\
谢\txie\t900\n\
和\the\t1000\n\
很\then\t1000\n\
奶\tnai\t800\n\
爱\tai\t900\n\
的\tde\t2000\n\
那\tna\t1500\n\
西\txi\t900\n\
安\tan\t900\n\
先\txian\t900\n\
长\tzhang\t900\n\
长\tchang\t800\n\
大\tda\t1000\n\
度\tdu\t700\n\
女\tnv\t900\n\
";
        let dictionary = Dictionary::parse(sample).unwrap();
        let readings = CharReadings::new([&dictionary]);

        assert_eq!(
            readings.align("可能", "keneng").unwrap(),
            vec!["ke", "neng"]
        );
        assert_eq!(
            readings.align("提前感谢", "tiqianganxie").unwrap(),
            vec!["ti", "qian", "gan", "xie"]
        );
        assert_eq!(readings.align("和奶", "henai").unwrap(), vec!["he", "nai"]);
        assert_eq!(readings.align("很爱", "henai").unwrap(), vec!["hen", "ai"]);
        assert_eq!(readings.align("的那", "dena").unwrap(), vec!["de", "na"]);
        assert_eq!(readings.align("西安", "xian").unwrap(), vec!["xi", "an"]);
        assert_eq!(readings.align("西安", "xi'an").unwrap(), vec!["xi", "an"]);
        assert_eq!(readings.align("先", "xian").unwrap(), vec!["xian"]);
        assert_eq!(
            readings.align("长度", "changdu").unwrap(),
            vec!["chang", "du"]
        );
        assert_eq!(
            readings.align("长大", "zhangda").unwrap(),
            vec!["zhang", "da"]
        );
        assert_eq!(readings.align("女", "nv").unwrap(), vec!["nv"]);
        assert_eq!(readings.align("未知", "weizhi"), None);
    }
}
