//! 自定义双拼与形码方案：描述解析、目录扫描、码表装载与导入移除。
//!
//! 桌面端（`qingjian-platform`）与移动端（`qingjian-mobile`、`qingjian-android`）共用这一套格式与找法，
//! 保持轻依赖，不引入网络、桌面配置编辑或渲染层。

pub mod code;
mod code_rules;
pub mod import;
mod meta;
pub mod shuangpin;

use qingjian_core::ShuangpinScheme;

pub use code_rules::CodeRules;
pub use meta::SchemeMeta;

/// 方案目录名，随包与用户数据目录下都叫这个。
pub const DIR: &str = "schemes";

/// 方案描述文件名，与码表放在同一方案目录下。
pub const DESCRIPTOR: &str = "scheme.toml";

/// 随包的 86 五笔方案 id。
pub const WUBI86: &str = "wubi86";

/// 辅码方案的 `type` 值；形码与双拼扫描时跳过。
pub const AUX_KIND: &str = "aux";

/// 能当方案 id 的写法：小写字母、数字、`-` `_`，而且不能与拼音侧的写法或日志里 86 五笔的 `wubi` 撞上——
/// 输入日志把两侧拼成 `xiaohe+<id>`，撞了回放就认错方案。`wubi86` 例外：它在拼音侧是老配置的写法，
/// 在这里就是随包五笔本身（用户目录里放 `schemes/wubi86/` 是换掉随包那套）。
pub fn is_valid_id(id: &str) -> bool {
    if id == WUBI86 {
        return true;
    }
    !id.is_empty()
        && id
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '-' | '_'))
        && !matches!(id, "pinyin" | "zhuyin" | "wubi" | "none" | "off")
        && id.parse::<ShuangpinScheme>().is_err()
}
