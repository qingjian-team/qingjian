//! 上屏后的接续词或以原词开头的补全词。

use qingjian_core::engine::CodeCompletion;

#[derive(Clone)]
pub(in crate::dispatch) enum AssociationWord {
    FollowUp(String),
    Completion(CodeCompletion),
}
