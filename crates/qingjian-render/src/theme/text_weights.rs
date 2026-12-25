//! 设置里的字重（100–900），盖过主题 `candidate` 样式与译文的；`None` 用主题的。节点上自己写了字重的不动。

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct TextWeights {
    pub candidate: Option<u16>,

    pub annotation: Option<u16>,
}
