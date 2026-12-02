/// 设置程序跑在哪个平台上。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Platform {
    MacOs,
    Windows,
    Linux,
}

impl Platform {
    #[cfg(test)]
    pub const ALL: [Self; 3] = [Self::MacOs, Self::Windows, Self::Linux];

    pub const CURRENT: Self = if cfg!(target_os = "macos") {
        Self::MacOs
    } else if cfg!(windows) {
        Self::Windows
    } else {
        Self::Linux
    };

    /// 「默认英文模式」与「按应用记住中英模式」是否只在勾了「单击 Shift」时生效：
    /// macOS 未勾选单击 Shift 时中英状态由系统 Caps Lock 决定，青简不能替系统切它。
    pub const fn mode_policy_requires_shift(self) -> bool {
        matches!(self, Self::MacOs)
    }

    #[cfg(test)]
    pub fn label(self) -> &'static str {
        match self {
            Self::MacOs => "macOS",
            Self::Windows => "Windows",
            Self::Linux => "Linux",
        }
    }
}
