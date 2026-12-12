//! `[translate]` 分节：本机翻译（Apple Translation）的开关。
//!
//! 只在 macOS 且系统/SDK 满足、并且打包时显式启用 Swift 桥的构建里才有实际作用；
//! 其它平台或低版本上即使写 true 也无害（provider 不会被挂上）。

use serde::{Deserialize, Serialize};

/// 本机翻译配置。缺省关闭：用户不主动开时，输入法行为与以前完全一样。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct TranslateConfig {
    /// 用 macOS 系统自带的本地模型翻译「选中的文字」与「符号面板框译」。
    /// 需要 macOS 15+ 且已下载对应语言包；关闭时快捷键交回应用（等同云服务关着）。
    pub native_macos: bool,
}

impl Default for TranslateConfig {
    fn default() -> Self {
        Self {
            native_macos: false,
        }
    }
}
