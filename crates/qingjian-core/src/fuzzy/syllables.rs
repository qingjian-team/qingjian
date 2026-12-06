//! 模糊音补充音节表：开了规则后能映射回合法音节、但本身不在标准音节表里的写法，供切分器当完整音节用。

use std::collections::BTreeSet;

use super::FuzzyRules;
use crate::parser;

impl FuzzyRules {
    /// 当前模糊音规则下，不在标准普通话音节表里但能经规则映射回合法音节的补充音节
    /// （如 `z=zh` 下的 `zuang`、`in=ing` 下的 `din`、`en=eng` 下的 `len`/`ten`、`f=h` 下的 `fui`/`fuang`）。
    ///
    /// 没开任何规则时返回空；结果按字典序去重，且每条都满足 `self.readings(s).len() > 1`、长度不超过
    /// [`parser::MAX_SYLLABLE_LEN`]，保证进入切分后一定能在词库查词与上屏对齐阶段展开成合法读音。
    pub fn virtual_syllables(&self) -> Vec<String> {
        if !self.any() {
            return Vec::new();
        }
        let custom = self.custom_rules();
        let mut candidates = BTreeSet::new();
        for &syllable in parser::SYLLABLES {
            for candidate in self.apply_once_unchecked(syllable, true, &custom) {
                if !candidate.is_empty()
                    && candidate.len() <= parser::MAX_SYLLABLE_LEN
                    && candidate.bytes().all(|b| b.is_ascii_lowercase())
                    && !parser::is_syllable(&candidate)
                {
                    candidates.insert(candidate);
                }
            }
        }
        candidates
            .into_iter()
            .filter(|syllable| self.readings(syllable).len() > 1)
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn disabled_rules_produce_no_virtual_syllables() {
        assert!(FuzzyRules::default().virtual_syllables().is_empty());
    }

    #[test]
    fn builtin_rules_produce_expected_virtual_syllables() {
        let z_zh = FuzzyRules {
            z_zh: true,
            ..FuzzyRules::default()
        };
        let extra = z_zh.virtual_syllables();
        assert_eq!(extra, ["zua", "zuai", "zuang"]);

        let in_ing = FuzzyRules {
            in_ing: true,
            ..FuzzyRules::default()
        };
        assert_eq!(in_ing.virtual_syllables(), ["din", "tin"]);

        let en_eng = FuzzyRules {
            en_eng: true,
            ..FuzzyRules::default()
        };
        assert_eq!(en_eng.virtual_syllables(), ["len", "ten"]);

        let f_h = FuzzyRules {
            f_h: true,
            ..FuzzyRules::default()
        };
        let extra = f_h.virtual_syllables();
        for expected in [
            "fe", "fai", "fao", "fong", "fua", "fuai", "fuan", "fuang", "fui", "fun", "fuo",
        ] {
            assert!(
                extra.iter().any(|s| s == expected),
                "missing {expected}: {extra:?}"
            );
        }
    }

    #[test]
    fn custom_rules_produce_virtual_syllables_and_respect_off_list() {
        let mut rules = FuzzyRules {
            custom: vec!["zh=j".into(), "ian=iang".into()],
            ..FuzzyRules::default()
        };
        let extra = rules.virtual_syllables();
        assert!(extra.iter().any(|s| s == "zhiang"), "{extra:?}");
        assert!(extra.iter().any(|s| s == "diang"), "{extra:?}");
        assert!(extra.iter().all(|s| !parser::is_syllable(s)));
        assert!(extra.iter().all(|s| rules.readings(s).len() > 1));

        rules.custom_off = vec!["zh=j".into(), "ian=iang".into()];
        assert!(rules.virtual_syllables().is_empty());
    }
}
