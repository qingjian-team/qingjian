//! 设置里的字重（100–900），盖过主题候选、拼音、译文、序号的字重；`None` 用主题的。节点上自己写了字重的不动。

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct TextWeights {
    pub candidate: Option<u16>,

    pub preedit: Option<u16>,

    pub annotation: Option<u16>,

    pub index: Option<u16>,
}
