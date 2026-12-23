//! 候选窗与各提示窗口的层级：跟着当前应用的窗口走，不被截图标注、悬浮词典这类高层级窗口挡住。

use objc2_app_kit::{NSRunningApplication, NSWindowLevel};
use objc2_core_foundation::{CFArray, CFDictionary, CFNumber, CFRetained, CFString, CFType};
use objc2_core_graphics::{
    CGWindowListCopyWindowInfo, CGWindowListOption, kCGNullWindowID, kCGWindowLayer,
    kCGWindowOwnerPID,
};
use objc2_foundation::NSString;

use crate::candidates::{POPUP_MENU_LEVEL, level_for_client};
use crate::host::Host;

impl Host {
    /// 按当前应用的窗口层级调整候选窗、双拼键位提示与中英模式提示的层级。`reported` 是应用经 IMK 报的层级。
    ///
    /// 有的应用（PixPin）窗口实际在 102 层，报的却和普通窗口一样，所以报得低时再向系统查一次。
    /// 查一次要问窗口服务器，只在候选窗还没显示时查，组句中途沿用。
    pub fn set_client_window_level(&mut self, reported: Option<NSWindowLevel>) {
        if !self.window.is_visible() {
            self.on_screen_level = match self.engine.application() {
                Some(bundle) if needs_lookup(reported) => highest_on_screen(bundle),
                _ => None,
            };
        }
        self.apply_window_level(level_for_client(reported.max(self.on_screen_level)));
    }

    /// 输入框失焦：各窗口回到缺省层级。
    pub fn reset_window_level(&mut self) {
        self.on_screen_level = None;
        self.apply_window_level(POPUP_MENU_LEVEL);
    }

    fn apply_window_level(&mut self, level: NSWindowLevel) {
        self.window.set_level(level);
        self.osd.set_level(level);
    }
}

/// 应用报的层级已经不低于候选窗的缺省层级时，说明它报的是实际值，不用再查。
fn needs_lookup(reported: Option<NSWindowLevel>) -> bool {
    reported.is_none_or(|level| level < POPUP_MENU_LEVEL)
}

/// `bundle` 这个应用显示在屏幕上的窗口里最高的层级；没有窗口时为 `None`。
/// 只读窗口的层级与所属进程，不要屏幕录制权限。
fn highest_on_screen(bundle: &str) -> Option<NSWindowLevel> {
    let processes: Vec<i64> =
        NSRunningApplication::runningApplicationsWithBundleIdentifier(&NSString::from_str(bundle))
            .iter()
            .map(|app| i64::from(app.processIdentifier()))
            .collect();
    if processes.is_empty() {
        return None;
    }
    let windows =
        CGWindowListCopyWindowInfo(CGWindowListOption::OptionOnScreenOnly, kCGNullWindowID)?;
    // SAFETY: 窗口列表的每一项都是以 CFString 为键的字典
    let windows: CFRetained<CFArray<CFDictionary<CFString, CFType>>> =
        unsafe { CFRetained::cast_unchecked(windows) };
    // SAFETY: 这两个键是 CoreGraphics 导出的常量
    let (layer, owner) = unsafe { (kCGWindowLayer, kCGWindowOwnerPID) };
    let number = |window: &CFDictionary<CFString, CFType>, key: &CFString| {
        window
            .get(key)
            .and_then(|value| value.downcast::<CFNumber>().ok())
            .and_then(|value| value.as_i64())
    };
    windows
        .iter()
        .filter(|window| number(window, owner).is_some_and(|pid| processes.contains(&pid)))
        .filter_map(|window| number(&window, layer))
        .max()
        .map(|level| level as NSWindowLevel)
}

#[cfg(test)]
mod tests {
    use super::{highest_on_screen, needs_lookup};

    #[test]
    fn looks_up_only_when_the_reported_level_is_below_the_candidate_window() {
        assert!(needs_lookup(None));
        assert!(needs_lookup(Some(0)));
        assert!(needs_lookup(Some(19)));
        assert!(!needs_lookup(Some(101)));
        assert!(!needs_lookup(Some(102)));
    }

    #[test]
    fn unknown_application_has_no_level() {
        assert_eq!(highest_on_screen("app.qingjian.no-such-application"), None);
    }
}
