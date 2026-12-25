//! 外观页能分开调字号与粗细的两种文字：候选、译文。

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextKind {
    Candidate,
    Annotation,
}
