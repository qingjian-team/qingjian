//! 系统剪贴板 → v 模式的 `cb` 参数。
//!
//! 评审意见：`cb` 就该是「系统剪贴板里现在的内容」，不该依赖青简剪贴板那份历史库
//! （没装剪贴板就用不了，Server 还多背一层存储依赖）。这里直接读系统剪贴板，
//! 只在参数里真的打了 `cb` 时才读（`shortcut::clipboard::substitute_with` 决定）。

use qingjian_core::shortcut::clipboard::Source;

/// 太长的内容不读：`cb` 是往候选里放文本，几十万字的剪贴板没有意义，也拖慢一次上屏。
const MAX_CHARS: usize = 4096;

/// 读系统剪贴板里的文本。
pub struct SystemClipboard;

impl SystemClipboard {
    pub fn system() -> Self {
        Self
    }
}

impl Source for SystemClipboard {
    fn text(&self) -> Option<String> {
        // 读失败（剪贴板被别的进程占着、里面不是文本）就当没有，`cb` 退化成普通参数
        let mut board = arboard::Clipboard::new().ok()?;
        let text = board.get_text().ok()?;
        if text.is_empty() || text.chars().count() > MAX_CHARS {
            return None;
        }
        Some(text)
    }
}
