//! 外观页能分开调字体、字号与粗细的四类文字：候选、拼音、译文、序号。

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextKind {
    Candidate,
    Preedit,
    Annotation,
    Index,
}
