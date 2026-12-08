//! 符号面板样例。

use crate::{PanelCell, PanelFrame};

/// 符号面板：「符号」组的标点分类，第一格高亮。
pub fn panel() -> PanelFrame {
    let symbols = "，。、；：？！…—·「」『』（）《》〈〉【】〔〕“”‘’～￥％＃＆＊＠";
    PanelFrame {
        groups: vec!["搜索".into(), "符号".into(), "表情".into(), "颜文字".into()],
        group: 1,
        sections: ["标点", "数学", "箭头", "单位", "序号", "希腊"]
            .map(String::from)
            .to_vec(),
        section: 0,
        cells: symbols
            .chars()
            .map(|c| {
                Some(PanelCell {
                    text: c.to_string(),
                    name: None,
                })
            })
            .collect(),
        columns: 10,
        rows: 4,
        highlight: 0,
        footer: Some("1/2".into()),
        hint: "Tab 换组  ↑↓←→ 选择  Esc 关闭".into(),
        translate: None,
        locale: "zh-CN".into(),
    }
}
