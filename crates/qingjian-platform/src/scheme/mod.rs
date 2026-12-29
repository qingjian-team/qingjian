//! 形码与双拼方案共用的部分：`scheme.toml` 的元信息，与壳手里「现在装着哪套方案」。

mod prepared;
mod slot;

pub use prepared::PreparedScheme;
pub use qingjian_schemes::SchemeMeta;
pub use slot::SchemeSlot;
