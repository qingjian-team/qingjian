//! 配置文件 `[aux_code]` 分节：辅码开关与用哪一套码表。

use serde::{Deserialize, Serialize};

/// 配置文件 `[aux_code]` 分节：辅码开关与用哪一套码表。
///
/// 码表来自两处：用户目录 `codes/` 下导入的 `.qj`（按文件名，不含扩展名）与 `schemes/` 里的辅码方案（按 id）。
/// 同一时间只用一套：几套码混着筛，同一个字母在不同方案里意思不同，筛得反而松。
/// `enabled` 是整条辅码线的总开关（缺省关）：关着时 `;` 完全保持原生行为，开着但没有可用码表也不进辅码态。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AuxCodeConfig {
    /// 辅码总开关，缺省关。关着时触发键 `;` 完全保持原生行为（全角标点 / 双拼韵母键）。
    pub enabled: bool,

    /// 用哪一套（码表文件名或方案 id）；空着或找不到时用第一套没被关掉的。
    pub scheme: String,

    /// 老配置逐张关掉的码表。现在只在 `scheme` 没选时用来跳过，设置程序不再写它。
    pub disabled: Vec<String>,
}

impl AuxCodeConfig {
    /// 用户目录里的码表是否启用。
    pub fn is_enabled(&self, stem: &str) -> bool {
        !self.disabled.iter().any(|d| d == stem)
    }

    /// 没选方案时先试哪一套：随包两套里笔画排第一（与历史行为一致，也是取码最不需要学的一套）。
    pub const DEFAULT_SCHEME: &str = "aux-stroke";

    /// 从可用的几套里挑当前用的。
    ///
    /// 顺序：配置里选了且在 → 它；否则随包的笔画（[`Self::DEFAULT_SCHEME`]，没被关掉时）；
    /// 否则第一套没被关掉的。选了但**已经不在**（码表被删了）时同样落到后面两条，
    /// 这样删掉码表不会让辅码整个不可用。
    pub fn pick<'a>(&self, ids: impl IntoIterator<Item = &'a str>) -> Option<&'a str> {
        let ids: Vec<&'a str> = ids.into_iter().collect();
        let chosen = self.scheme.trim();
        ids.iter()
            .find(|id| !chosen.is_empty() && **id == chosen)
            .or_else(|| {
                ids.iter()
                    .find(|id| **id == Self::DEFAULT_SCHEME && self.is_enabled(id))
            })
            .or_else(|| ids.iter().find(|id| self.is_enabled(id)))
            .copied()
    }
}

#[cfg(test)]
mod tests {
    use super::AuxCodeConfig;

    fn cfg(scheme: &str, disabled: &[&str]) -> AuxCodeConfig {
        AuxCodeConfig {
            enabled: true,
            scheme: scheme.to_owned(),
            disabled: disabled.iter().map(|s| (*s).to_owned()).collect(),
        }
    }

    /// 选了的优先，其次随包笔画，最后第一套没被关掉的。
    #[test]
    fn picks_the_chosen_then_stroke_then_any() {
        // 随包的只剩笔画、部首两套；my-table 是用户自己导入的一张
        let ids = ["aux-radical", "aux-stroke", "my-table"];
        assert_eq!(cfg("aux-radical", &[]).pick(ids), Some("aux-radical"));
        assert_eq!(cfg("", &[]).pick(ids), Some("aux-stroke"));
        assert_eq!(cfg("", &["aux-stroke"]).pick(ids), Some("aux-radical"));
        assert_eq!(cfg("gone", &[]).pick(ids), Some("aux-stroke"));
        assert_eq!(
            cfg("", &["aux-stroke", "aux-radical", "my-table"]).pick(ids),
            None
        );
        // 用户自己导的码表（不带 aux- 前缀）也一样按「选了就用」走
        assert_eq!(
            cfg("my-table", &[]).pick(["my-table", "aux-stroke"]),
            Some("my-table")
        );
    }
}
