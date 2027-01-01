//! 一次要绘制的组句状态：preedit 行加候选页。

pub mod preedit;
mod transpose_hint;

pub use preedit::{PreeditKind, PreeditSegment};
pub use transpose_hint::TransposeHint;

use std::ops::Range;

use serde::{Deserialize, Serialize};

use qingjian_core::CandidateList;

use crate::{Appearance, LayoutMode, PreeditMode};

/// Server 告诉 DLL「现在屏幕上该是什么样」：组句的拼音行、候选页、高亮与页码。
/// 空 [`Frame`]（`preedit` 与 `candidates` 都空）表示没有在组句，DLL 收起候选窗口。
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Frame {
    /// 组句拼音行的分段，按顺序拼成整行。
    pub preedit: Vec<PreeditSegment>,

    /// 拼音显示在哪（`[general] preedit`）：DLL 按 [`PreeditMode::inline`] 决定要不要往应用里放行内拼音，
    /// 窗口顶部画不画拼音行由 Server 自己按 [`PreeditMode::in_window`] 定。
    #[serde(default)]
    pub preedit_mode: PreeditMode,

    /// 光标在拼音行里的位置，按 `preedit` 拼接后的字符（`char`）数算。
    pub cursor: usize,

    /// 候选窗口顶部拼音行的分段与光标，与 `preedit` / `cursor` 不同时才有（带调拼音，见 `Query::window_segments`）；
    /// 应用里的行内拼音仍按 `preedit`。由 Server 自绘候选窗与 Linux 面板消费，DLL 不读。
    #[serde(default)]
    pub window_preedit: Option<Box<(Vec<PreeditSegment>, usize)>>,

    /// 当前页的候选（已排好序、不带译文由后续 [`super::ServerMessage::Update`] 补）。
    pub candidates: CandidateList,

    /// `candidates` 各条里和整份候选的首选不一样的字（候选词的字节范围，见 [`qingjian_core::differs_from_lead`]），
    /// 与 `candidates.items` 一一对应，短了的按没有算。由 Server 自绘候选窗消费；DLL 不读。
    #[serde(default)]
    pub differs: Vec<Vec<Range<usize>>>,

    /// 当前页里高亮的候选下标（页内，从 0 起）。
    pub highlight: usize,

    /// 当前页码（从 0 起）。
    pub page: usize,

    /// 总页数；翻页键是否可用看它。
    pub page_count: usize,

    /// 候选排布（竖排 / 横排）。DLL 是纯渲染端，布局由 Server 按 `[general] layout` 配置随帧下发。
    pub layout: LayoutMode,

    /// 横排展开成矩阵时每行几格，0 为没展开。展开时 `candidates` 是视口里的格子（按行优先排开，
    /// 空位是 `text` 为空的占位候选），`highlight` 是高亮格在视口里的下标，`page` 是高亮所在行的页号。
    /// 由 Server 自绘候选窗消费；DLL 不画候选，读不到也照旧。
    #[serde(default)]
    pub columns: usize,

    /// 矩阵各列要留几个候选字宽（按整份候选估的，滚动、移动高亮时不变，窗口才不跳）；没展开为空。
    #[serde(default)]
    pub column_ems: Vec<f32>,

    /// 候选窗口外观（跟随系统 / 浅色 / 深色）。`System` 由绘制端按当前系统深浅色解析。
    /// 线上字段名仍是 `theme`（2026-09-18 之前的名字），没重启的应用里的旧 DLL 要求有这个字段，改名会让它解不出帧。
    #[serde(rename = "theme")]
    pub appearance: Appearance,

    /// 候选上是否显示编码（`Engine::shows_candidate_code`：含 `[general] aux_code_show`、
    /// 形码 `[code.<id>] show_code` 与纯 86 五笔 `z` 临时拼音反查）：候选带 `aux_code` 时画在候选旁。
    /// 与 `layout` / `theme` 一样，显示开关由 Server 按引擎状态随帧下发。
    #[serde(default)]
    pub aux_code_show: bool,

    /// 译词旁是否显示词性标注（`[general] translation_pos`）：关掉时注记里不出 v. / n. / adj. 段，译词保留。
    /// 与 `aux_code_show` 一样，显示开关由 Server 按配置随帧下发；帧的渲染消费者只有 Server 自己的候选窗，
    /// DLL 不读这个字段。纯加 `#[serde(default)]` 字段不 bump 协议版本（会整条解帧失败的枚举变体才必须 bump）。
    #[serde(default)]
    pub translation_pos: bool,

    /// 英文候选的 `reading` 是音标（`[general] show_english_pronunciation`）：候选窗据此用淡色画它，
    /// 与问字模式那种含义不同、同色的带调拼音区分开。
    /// 音标本身由 Core 填进 `Candidate::reading`，这里只传「怎么画」。
    #[serde(default)]
    pub english_reading_ipa: bool,

    /// 整句补全（云联想给的整段拼音的整句结果）：画在 preedit 行右侧，按 Tab 上屏。无则 `None`。
    /// 与换位提示同时存在时由显示端让位给提示，见 [`Frame::visible_transpose_hint`]。
    pub sentence: Option<String>,

    /// 全拼相邻错位纠错提示：`label` 画在拼音行右侧，`key` 是组句期采用的组合键。
    /// 与整句补全 [`sentence`](Self::sentence) 同时存在时提示优先；TSF 只在提示存在时把 `key`
    /// 动态登记为组句期保留键，不改 Tab / 空格 / 回车的上屏行为。
    /// 纯加 `#[serde(default)]` 字段不 bump 协议版本。
    #[serde(default)]
    pub transpose_hint: Option<TransposeHint>,

    /// 屏幕提示（删候选后的「已删除…」一句）：画在 preedit 行下方，显示到下一次按键。无则 `None`。
    /// 不参与 [`is_empty`](Self::is_empty)：单有提示不算在组句，否则空组句也会撑开候选窗口。
    #[serde(default)]
    pub notice: Option<String>,

    /// 符号面板开着：缓冲区可能是空的（从菜单打开），DLL 仍要把键交给 Server、照常轮询。
    /// 面板由 Server 自绘，这一帧的候选不画。
    #[serde(default)]
    pub symbol_panel: bool,

    /// 面板停在翻译组、没在打拼音：框里的字归 Server 编辑，DLL 把 Ctrl+A 也交给 Server（全选框里的字），不放给应用。
    #[serde(default)]
    pub panel_text_box: bool,

    /// 当前组句中可被 `Ctrl + 字母`（`[shortcut] syllable_jump`）命中的首字母位图（bit 0 = `'a'` .. bit 25 = `'z'`）。
    /// Windows TSF 据此只在组句中把真正命中的纯 `Ctrl + 字母` 动态登记为保留键，避免 Electron 等应用抢走 `Ctrl + Z` 等快捷键。
    #[serde(default)]
    pub syllable_jump_mask: u32,
}

impl Frame {
    /// 拼音行右侧实际显示的错位提示；与整句补全并存时提示优先，空帧和符号面板不使用。
    pub fn visible_transpose_hint(&self) -> Option<&TransposeHint> {
        if self.is_empty() || self.symbol_panel {
            return None;
        }
        self.transpose_hint
            .as_ref()
            .filter(|hint| !hint.label.is_empty())
    }

    /// 没有在组句：DLL 据此收起候选窗口。提示不算数（见 [`notice`](Self::notice)），开着的符号面板算。
    pub fn is_empty(&self) -> bool {
        self.preedit.is_empty() && self.candidates.items.is_empty() && !self.symbol_panel
    }
}
