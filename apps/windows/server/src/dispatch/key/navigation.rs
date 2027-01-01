//! 方向键与拼音光标：`↑` `↓` `←` `→` 在拼音行与候选之间怎么走，规则与 macOS 壳的 `move_cells` / `two_area_arrow` 同一份。

use qingjian_core::candidate::arrows::{self, Arrow, ArrowAction};
use qingjian_platform::{HighlightKeys, LayoutMode};

use super::Effect;
use crate::dispatch::Router;

impl Router {
    /// 横排、高亮移动键选 `←` / `→` 时（`RouterConfig::two_area_arrows`）方向键照 Core 的 `arrows::route` 在拼音行与候选两区之间走，
    /// 规则与 macOS 壳的 `two_area_arrow` 同一份。没有候选时 ← / → 照旧移拼音光标。
    pub(super) fn two_area_key(&mut self, arrow: Arrow) -> Effect {
        // 方向键即使用在无候选的提示态，也算用户离开提示、主动导航。
        self.dismiss_transpose_hint();
        if self.candidate_count() == 0 {
            return match arrow {
                Arrow::Left | Arrow::Right => {
                    self.move_caret(if arrow == Arrow::Left { -1 } else { 1 });
                    Effect::Changed(None)
                }
                Arrow::Up | Arrow::Down => Effect::Navigated,
            };
        }
        match arrows::route(arrow, self.focus, self.matrix()) {
            ArrowAction::MoveCursor(delta) => {
                self.move_caret(delta);
                return Effect::Changed(None);
            }
            ArrowAction::MoveHighlight(delta) => self.move_cells_or_highlight(delta),
            ArrowAction::MoveRow(delta) => {
                self.move_rows(delta);
            }
            ArrowAction::Expand => {
                self.move_rows(1);
            }
            ArrowAction::Focus(focus) => self.focus = focus,
            ArrowAction::Stay => {}
        }
        Effect::Navigated
    }

    /// 候选窗口当前在光标上方倒着排（1 号在最底，9 号在最顶）：`↑` 往序号大的方向走、`↓` 往序号小的方向走。
    pub(super) fn candidates_reversed(&self) -> bool {
        self.config.reverse_above
            && self.config.layout == LayoutMode::Vertical
            && self.candidates.reversed()
    }

    /// `↑` / `↓`：按 `[shortcut] highlight_keys` 移高亮。高亮键配成 `←` / `→` 时它俩没活干，
    /// 这一下吃掉但不动——不吃掉会漏给应用去挪插入符。
    pub(super) fn vertical_key(&mut self, step: isize) -> Effect {
        self.dismiss_transpose_hint();
        if self.config.highlight_keys == HighlightKeys::UpDown {
            self.move_highlight(step);
        }
        Effect::Navigated
    }

    /// `←` / `→`：缺省只走拼音光标；高亮键配成 `←` / `→` 或横排矩阵开着时两键一起管，
    /// 把「拼音行 + 候选栏」当成一条从左到右的序列走——拼音行在左边，所以 `→` 先走光标、
    /// 到末位溢出成选词，`←` 先退候选、到首位回光标（macOS 壳的 `move_cells` 是同一套规则）。
    pub(super) fn horizontal_key(&mut self, step: isize) -> Effect {
        self.dismiss_transpose_hint();
        if self.config.highlight_keys == HighlightKeys::UpDown && !self.grid_keys() {
            self.move_caret(step);
            return Effect::Changed(None);
        }
        if step > 0 {
            if self.move_caret(1) {
                return Effect::Changed(None);
            }
            self.move_cells_or_highlight(1);
            return Effect::Navigated;
        }
        if self.highlight > 0 {
            self.move_cells_or_highlight(-1);
            return Effect::Navigated;
        }
        // 高亮已在首位：把这一下还给拼音光标；光标也在开头时没有去处，照样吃掉
        if self.move_caret(-1) {
            return Effect::Changed(None);
        }
        Effect::Navigated
    }

    /// 拼音光标左右移一格。已在开头 / 末尾时返回 `false`，调用方据此溢出到另一个动作。
    pub(super) fn move_caret(&mut self, step: isize) -> bool {
        self.dismiss_transpose_hint();
        if step < 0 {
            self.engine.move_cursor_left()
        } else {
            self.engine.move_cursor_right()
        }
    }

    /// 横排矩阵展开着时按阅读顺序移一格（跨行、跳过空位），否则逐个移动高亮（到页边自动翻页）。
    pub(super) fn move_cells_or_highlight(&mut self, delta: isize) {
        if self.grid.is_some() {
            self.move_cells(delta);
        } else {
            self.move_highlight(delta);
        }
    }
}
