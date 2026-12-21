//! [`PanelTab`]：面板当前显示的是剪贴板历史的某个筛选，还是常用语页。

use qingjian_clipboard::ClipFilter;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PanelTab {
    Clip(ClipFilter),

    Phrases,
}
