//! 联想锚点与异步有效性检查。

mod anchor;
mod check;

pub(crate) use self::anchor::AssociationAnchor;
pub(crate) use self::check::request_association_check;
