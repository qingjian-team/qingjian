//! 字族表：用到的回退链去重后排成一张表，文字样式里只存序号（[`FamilyId`]），样式因此仍可按值复制。
//! 使用方建一次交给 [`crate::TextPainter::use_families`]，画笔按序号查链、挑第一个装了的字族。

use super::{FamilyChain, FamilyId, FamilyList};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FamilyTable {
    /// 回退链，序号就是 [`FamilyId`]；第 0 条是缺省字族。
    chains: Vec<FamilyChain>,
}

impl FamilyTable {
    /// 只有缺省字族的表。
    pub fn new(default: impl Into<FamilyChain>) -> Self {
        Self {
            chains: vec![default.into()],
        }
    }

    /// 这条链的序号；表里没有就加在末尾。
    pub fn intern(&mut self, chain: impl Into<FamilyChain>) -> FamilyId {
        let chain = chain.into();
        let index = match self.chains.iter().position(|known| *known == chain) {
            Some(index) => index,
            None => {
                self.chains.push(chain);
                self.chains.len() - 1
            }
        };
        FamilyId(u16::try_from(index).unwrap_or(0))
    }

    /// 全部回退链，按序号排。
    pub fn chains(&self) -> &[FamilyChain] {
        &self.chains
    }

    /// 链里写到的字族名（不含 `system`），去重；使用方按名字查字体文件交给画笔加载。
    pub fn names(&self) -> Vec<String> {
        let mut names: Vec<String> = Vec::new();
        let lists = self
            .chains
            .iter()
            .flat_map(|chain| std::iter::once(&chain.main).chain(&chain.latin));
        for name in lists.flat_map(|list| &list.0) {
            if !FamilyList::is_system(name) && !names.contains(name) {
                names.push(name.clone());
            }
        }
        names
    }
}

impl Default for FamilyTable {
    fn default() -> Self {
        Self::new(FamilyList::system())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chain(names: &[&str]) -> FamilyChain {
        FamilyList(names.iter().map(|name| (*name).to_owned()).collect()).into()
    }

    #[test]
    fn same_chain_shares_one_id() {
        let mut table = FamilyTable::default();
        let songti = table.intern(chain(&["Songti SC", "system"]));
        assert_eq!(songti, FamilyId(1));
        assert_eq!(table.intern(chain(&["Songti SC", "system"])), songti);
        assert_eq!(table.intern(FamilyList::system()), FamilyId(0));
        assert_eq!(table.names(), ["Songti SC"]);

        let with_latin = FamilyChain {
            latin: Some(FamilyList(vec!["Georgia".to_owned()])),
            ..chain(&["Songti SC", "system"])
        };
        assert_eq!(table.intern(with_latin), FamilyId(2));
        assert_eq!(table.names(), ["Songti SC", "Georgia"]);
    }
}
