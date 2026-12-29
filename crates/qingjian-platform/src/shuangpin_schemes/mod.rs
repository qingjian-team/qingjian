//! 用户的双拼方案：重新导出 [`qingjian_schemes::shuangpin`]，与移动端共用同一套实现。

pub use qingjian_schemes::shuangpin::{KIND, ShuangpinSchemeEntry, find, from_dir, list};

#[cfg(test)]
mod tests;
