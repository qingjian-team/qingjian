//! 符号面板与键位提示的装饰：排法固定的显示面上另加的一层普通节点（写法同候选窗口），
//! 可以 `use` 组件、放图片。装饰不参与格子与按键的排版、不接收点击，位置用 `"position": "absolute"` 与 `inset` 写，
//! 相对整块的外框；`inset` 写负数可以伸出窗口。

use serde::Deserialize;

use super::node::NodeSpec;

#[derive(Debug, Clone, Default, Deserialize)]
pub(crate) struct DecorationsSpec {
    /// 画在格子与按键后面、底的上面。
    #[serde(default)]
    pub(crate) back: Vec<NodeSpec>,

    /// 画在格子与按键前面。
    #[serde(default)]
    pub(crate) front: Vec<NodeSpec>,
}

impl DecorationsSpec {
    /// 全部装饰节点，先后面再前面。
    pub(crate) fn nodes(&self) -> impl Iterator<Item = &NodeSpec> {
        self.back.iter().chain(&self.front)
    }
}
