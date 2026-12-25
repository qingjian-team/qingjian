//! 字族回退链与去重后的字族表。

mod chain;
mod id;
mod list;
mod table;

pub use chain::FamilyChain;
pub use id::FamilyId;
pub use list::FamilyList;
pub use table::FamilyTable;
