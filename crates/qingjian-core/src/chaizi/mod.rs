//! 拆字：问字模式下按部件读音、按笔顺、或两者混着找字。
//!
//! ```text
//! umumu        林      部件读音
//! uhspn        木      整字笔顺（h 横 s 竖 p 撇 n 点捺 z 折）
//! umuhspn      林      木(mu) + 木的笔顺
//! uheszh       和      禾(he) + 口(szh)
//! ukoumu       困      囗 认 kou（部件的俗名，见 parts.tsv）
//! ```
//!
//! 三张表：
//! - 拆字表 `chaizi.tsv`、笔顺表 `stroke-order.tsv`：数据在词库仓库 qingjian-dicts 的 `official/chars/`，随包带，
//!   壳用 [`Engine::set_char_tables`](crate::Engine::set_char_tables) 给目录，第一次用到才读；
//! - `data/parts.tsv`：部件别名（俗名读音、笔顺表没有的笔画符号），编进 Core、手工维护，格式见 `data/README.md`。
//!
//! 查询是「输入串 × 每种拆法」的对齐：每个部件要么吃掉它的一个读音，要么吃掉它笔顺的前几笔，
//! 吃完的部分可以停在任意位置——敲到一半就出候选。笔画键只有 `h` 横 / `s` 竖 / `p` 撇 /
//! `n` 点捺 / `z` 折五个，与大陆厂商的习惯一致；整串都是笔画键时再走一遍整字笔顺表（正序与倒序）。

mod align;
mod source;
mod stroke_hit;
mod table;

pub(crate) use source::CharTables;
pub(crate) use stroke_hit::StrokeHit;
pub use table::{Hit, Tier};
