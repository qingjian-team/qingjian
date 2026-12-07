//! 给整句生成器的单字读音表：端侧字音约束与输出层 `head` 行剪枝都靠它。

use crate::Engine;

impl Engine {
    /// 收集主词库与附加词库中的单字读音表（供 P2C 生成器构建端侧字音约束与 `head` 行剪枝索引）；
    /// 跳过百万级通用词库以避免冷启动扫描开销（主词库已完整覆盖单字读音）。
    pub(super) fn extract_single_char_readings(&self) -> Vec<(char, Vec<String>)> {
        let mut map: std::collections::HashMap<char, Vec<String>> =
            std::collections::HashMap::with_capacity(8192);
        for dict in std::iter::once(&self.dictionary).chain(&self.extra_dictionaries) {
            for hit in dict.entries() {
                let mut chars = hit.text.chars();
                if let (Some(ch), None) = (chars.next(), chars.next())
                    && !ch.is_ascii()
                    && hit.syllable_count() == 1
                    && let Some(syl) = hit.syllables().next()
                {
                    let entry = map.entry(ch).or_default();
                    if !entry.iter().any(|s| s == syl) {
                        entry.push(syl.to_owned());
                    }
                }
            }
        }
        map.into_iter().collect()
    }
}
