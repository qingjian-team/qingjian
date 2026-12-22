//! 自定义短语的编辑：新增或改一条时的草稿（输入码、权重、备注、内容在 `Settings::fields` 里），
//! 保存前比对打开时的原条目，若被别处改过则不覆盖。

use qingjian_core::CustomPhrase;

/// 编辑中的一条。
#[derive(Debug, Clone)]
pub struct PhraseEditor {
    /// 改的是第几条；`None` 是新增。
    pub index: Option<usize>,

    /// 打开时那一条的样子，保存前比一下有没有被别处改过。
    pub original: Option<CustomPhrase>,

    pub enabled: bool,

    /// 下拉选中的候选位置（`None` 与 `Some(1)` 均显示 1，存盘按空串处理）。
    pub position: Option<usize>,

    /// 保存不了的原因，显示在卡片里。
    pub error: Option<String>,

    /// 「删除」点过一次，等第二次确认。
    pub confirm_delete: bool,
}

impl PhraseEditor {
    pub fn new() -> Self {
        Self {
            index: None,
            original: None,
            enabled: true,
            position: None,
            error: None,
            confirm_delete: false,
        }
    }

    pub fn edit(index: usize, phrase: &CustomPhrase) -> Self {
        Self {
            index: Some(index),
            original: Some(phrase.clone()),
            enabled: phrase.enabled,
            position: phrase.position.filter(|&p| p > 1),
            error: None,
            confirm_delete: false,
        }
    }
}
