//! 有界增量撤销栈：最多保留 50 步增量补丁（不整表拷贝，避免十万条数据时占满内存）。

use std::collections::VecDeque;

/// 连续撤销的最大步数。
pub const MAX_UNDO_STEPS: usize = 50;

#[derive(Debug, Clone)]
struct UndoEntry<T> {
    patch: T,
}

#[derive(Debug, Clone)]
pub struct UndoStack<T> {
    entries: VecDeque<UndoEntry<T>>,

    /// 状态行右侧提示（例如「已删除 3 条」「已撤销」「已导出…」）。
    notice: Option<String>,

    /// 提示旁是否显示可点的「撤销」链接（只有可撤销改动后的那条提示才显示）。
    offered: bool,
}

impl<T> Default for UndoStack<T> {
    fn default() -> Self {
        Self {
            entries: VecDeque::new(),
            notice: None,
            offered: false,
        }
    }
}

impl<T> UndoStack<T> {
    pub fn new() -> Self {
        Self::default()
    }

    /// 记入一步可撤销的增量改动；超过 [`MAX_UNDO_STEPS`] 时丢弃最旧的一步。
    pub fn push(&mut self, patch: T, notice: Option<String>) {
        if self.entries.len() == MAX_UNDO_STEPS {
            self.entries.pop_front();
        }
        self.entries.push_back(UndoEntry { patch });
        self.offered = notice.is_some();
        self.notice = notice;
    }

    /// 仅更新状态行提示（例如导出完成或无条目可导出），不清空已记录的撤销历史。
    pub fn set_notice(&mut self, notice: impl Into<String>) {
        self.notice = Some(notice.into());
        self.offered = false;
    }

    pub fn clear_notice(&mut self) {
        self.notice = None;
        self.offered = false;
    }

    /// 弹出最近一步补丁供调用方回滚，并更新状态提示。
    pub fn pop(&mut self, undone_notice: impl Into<String>) -> Option<T> {
        let entry = self.entries.pop_back()?;
        self.notice = Some(undone_notice.into());
        self.offered = false;
        Some(entry.patch)
    }

    pub fn can_undo(&self) -> bool {
        !self.entries.is_empty()
    }

    pub fn offered(&self) -> bool {
        self.offered && self.can_undo()
    }

    pub fn notice(&self) -> Option<&str> {
        self.notice.as_deref()
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// 不可撤销的操作（如清空全部）或外部文件变更后清空历史。
    pub fn clear(&mut self) {
        self.entries.clear();
        self.offered = false;
    }
}
