//! `scheme.toml` 里可以写单个字符串、也可以写字符串数组的项。

use serde::Deserialize;

/// 写一个可以不加方括号。
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(untagged)]
pub(crate) enum OneOrMany {
    /// 单个值。
    One(String),

    /// 按优先级排列的多个值。
    Many(Vec<String>),
}

impl OneOrMany {
    /// 拆成去除首尾空白后的列表；单个空串表示撤掉这一条。
    pub fn into_vec(self) -> Vec<String> {
        match self {
            Self::One(one) if one.trim().is_empty() => Vec::new(),
            Self::One(one) => vec![one.trim().to_owned()],
            Self::Many(many) => many.into_iter().map(|s| s.trim().to_owned()).collect(),
        }
    }
}
