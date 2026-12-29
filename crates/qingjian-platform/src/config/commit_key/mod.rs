//! 组句中上屏用的两个键集合（`[shortcut] commit_candidate` / `commit_raw`）：单个键的写法与解析在 [`CommitKey`]，
//! 单键 / 多键列表的兼容序列化在 [`CommitKeySet`]，一次按键该走哪条在 [`CommitKeys::route`]，Windows 与 Linux 的 Server 共用。

mod key;
mod route;
mod set;

pub use key::CommitKey;
pub use route::{CommitKeys, CommitRoute};
pub use set::CommitKeySet;
