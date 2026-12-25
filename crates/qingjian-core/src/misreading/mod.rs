//! 常见错音纠错表（`misreadings.tsv`）：按无调误读拼音查正词并附带错字正音标注。

mod entry;
mod error;
mod table;
#[cfg(test)]
mod tests;

pub use entry::MisreadingEntry;
pub use error::MisreadingLineError;
pub use table::MisreadingTable;
