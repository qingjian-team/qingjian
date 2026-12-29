//! 形码方案：重新导出 [`qingjian_schemes::code`]，与移动端共用同一套实现。

pub use qingjian_schemes::code::{
    CodeSchemeEntry, CodeWords, DESCRIPTOR, DIR, KIND, WUBI86, find, from_dir, is_valid_id, list,
    list_words, user_schemes_dir, user_words_dir, words_snapshot,
};

#[cfg(test)]
mod tests;
