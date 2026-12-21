//! 一条常用语，核心字段与 `qingjian_learning::Phrase` 保持一致。

/// 没指定分组时归入的默认分组。
pub const DEFAULT_PHRASE_GROUP: &str = "默认";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClipPhrase {
    /// 唯一标识（如 `phrase-<序号>`），用于编辑、删除与界面稳定键。
    pub id: String,

    pub text: String,

    /// 所在分组，缺省为 [`DEFAULT_PHRASE_GROUP`]。
    pub group: String,

    /// 输入码：小写 ASCII 字母，空为没有，预留与移动端常用语对齐。
    pub code: String,

    /// 最后一次新增或修改的时刻（Unix 毫秒）；列表按它倒序排。
    pub updated_at: i64,
}
