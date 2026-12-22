//! 数据表格的选区、焦点行与键盘滚动状态（按稳定行 id 跟踪，不绑定任何具体业务类型）。

use std::collections::HashSet;

use crate::ui::Modifiers;

#[derive(Debug, Default, Clone)]
pub struct TableState {
    /// 当前选中的行 id 集合。
    pub selected: HashSet<u64>,

    /// Shift 连续多选的锚点行下标。
    pub anchor: Option<usize>,

    /// 键盘方向键当前所在行下标。
    pub cursor: Option<usize>,

    /// 需要滚进视野的行下标。
    pub scroll_target: Option<usize>,

    /// 每次请求主动滚动时递增，让交互层每步只滚一次。
    pub scroll_epoch: u64,
}

impl TableState {
    pub fn is_selected(&self, id: u64) -> bool {
        self.selected.contains(&id)
    }

    pub fn selected_count(&self, ids: &[u64]) -> usize {
        if self.selected.is_empty() {
            return 0;
        }
        ids.iter().filter(|id| self.selected.contains(id)).count()
    }

    pub fn selected_indices(&self, ids: &[u64]) -> Vec<usize> {
        if self.selected.is_empty() {
            return Vec::new();
        }
        ids.iter()
            .enumerate()
            .filter_map(|(index, id)| self.selected.contains(id).then_some(index))
            .collect()
    }

    /// 丢弃已经不在当前列表里的旧选中 id（如搜索词变更或删除后）。
    pub fn retain_valid(&mut self, ids: &[u64]) {
        if !self.selected.is_empty() {
            let valid: HashSet<u64> = ids.iter().copied().collect();
            self.selected.retain(|id| valid.contains(id));
        }
        if ids.is_empty() {
            self.anchor = None;
            self.cursor = None;
        } else {
            let last = ids.len() - 1;
            if let Some(anchor) = self.anchor.as_mut() {
                *anchor = (*anchor).min(last);
            }
            if let Some(cursor) = self.cursor.as_mut() {
                *cursor = (*cursor).min(last);
            }
        }
    }

    /// 单击第 `index` 行：按修饰键决定单选、Shift 区间选或 Ctrl / ⌘ 增减选。
    pub fn click(&mut self, ids: &[u64], index: usize, modifiers: Modifiers) {
        let Some(&id) = ids.get(index) else {
            return;
        };
        if modifiers.shift
            && let Some(anchor) = self.anchor
        {
            self.select_range(ids, anchor, index);
        } else if modifiers.command {
            if !self.selected.remove(&id) {
                self.selected.insert(id);
            }
            self.anchor = Some(index);
        } else {
            self.selected.clear();
            self.selected.insert(id);
            self.anchor = Some(index);
        }
        self.cursor = Some(index);
    }

    /// 通过左侧勾选框切换单行选中状态；按着 Shift 从上次那行连着选到这行。
    pub fn toggle_select(&mut self, ids: &[u64], index: usize, modifiers: Modifiers) {
        if modifiers.shift && self.anchor.is_some() {
            self.click(ids, index, modifiers);
            return;
        }
        let Some(&id) = ids.get(index) else {
            return;
        };
        if !self.selected.remove(&id) {
            self.selected.insert(id);
        }
        self.anchor = Some(index);
        self.cursor = Some(index);
    }

    /// 通过表头勾选框在「全选当前列表」与「清空选中」间切换。
    pub fn toggle_select_all(&mut self, ids: &[u64]) {
        if !ids.is_empty() && self.selected_count(ids) == ids.len() {
            self.clear();
        } else {
            self.select_all(ids);
        }
    }

    /// 方向键移动一行（`delta` 为 `-1` 或 `+1`），并请求把目标行滚进视野。
    pub fn step(&mut self, ids: &[u64], delta: i32, shift: bool) {
        if ids.is_empty() {
            return;
        }
        let next = match self.cursor {
            Some(current) => {
                (current as isize + delta as isize).clamp(0, (ids.len() - 1) as isize) as usize
            }
            None => {
                if delta >= 0 {
                    0
                } else {
                    ids.len() - 1
                }
            }
        };
        if shift && let Some(anchor) = self.anchor {
            self.select_range(ids, anchor, next);
        } else {
            self.selected.clear();
            self.selected.insert(ids[next]);
            self.anchor = Some(next);
        }
        self.cursor = Some(next);
        self.scroll_to(next);
    }

    pub fn select_all(&mut self, ids: &[u64]) {
        self.selected = ids.iter().copied().collect();
    }

    pub fn clear(&mut self) {
        self.selected.clear();
        self.anchor = None;
        self.cursor = None;
    }

    /// 请求在下一帧把第 `index` 行滚进视野。
    pub fn scroll_to(&mut self, index: usize) {
        self.scroll_target = Some(index);
        self.scroll_epoch = self.scroll_epoch.wrapping_add(1).max(1);
    }

    fn select_range(&mut self, ids: &[u64], a: usize, b: usize) {
        let from = a.min(b).min(ids.len().saturating_sub(1));
        let to = a.max(b).min(ids.len().saturating_sub(1));
        self.selected = ids[from..=to].iter().copied().collect();
    }
}
