//! 字族表里的一条：文字用的回退链，可以另给拉丁字母与数字一条。

use super::FamilyList;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct FamilyChain {
    pub main: FamilyList,

    /// 拉丁字母与数字用的回退链；`None`，或里面的字族都没装时，与别的字一样用 [`Self::main`]。
    pub latin: Option<FamilyList>,
}

impl From<FamilyList> for FamilyChain {
    fn from(main: FamilyList) -> Self {
        Self { main, latin: None }
    }
}
