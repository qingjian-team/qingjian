//! 主窗口句柄封装：透传给 `rfd::FileDialog::set_parent`，让系统文件对话框归属本窗口。
//! Windows 上只留 `HWND`（天然 `Send + Sync`），可在后台线程弹保存框，避开 `WndProc` 模态重入卡死。

#[cfg(target_os = "windows")]
use std::num::NonZeroIsize;
use std::sync::Arc;

use winit::raw_window_handle::{
    DisplayHandle, HandleError, HasDisplayHandle, HasWindowHandle, WindowHandle,
};
#[cfg(target_os = "windows")]
use winit::raw_window_handle::{
    RawDisplayHandle, RawWindowHandle, Win32WindowHandle, WindowsDisplayHandle,
};
use winit::window::Window;

#[derive(Clone)]
pub struct ParentWindow {
    #[cfg(target_os = "windows")]
    hwnd: Option<NonZeroIsize>,
    #[cfg(not(target_os = "windows"))]
    window: Arc<Window>,
}

impl ParentWindow {
    pub(super) fn from_window(window: &Arc<Window>) -> Self {
        #[cfg(target_os = "windows")]
        {
            let hwnd = window
                .window_handle()
                .ok()
                .and_then(|handle| match handle.as_raw() {
                    RawWindowHandle::Win32(win32) => Some(win32.hwnd),
                    _ => None,
                });
            Self { hwnd }
        }
        #[cfg(not(target_os = "windows"))]
        {
            Self {
                window: Arc::clone(window),
            }
        }
    }
}

impl HasWindowHandle for ParentWindow {
    fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
        #[cfg(target_os = "windows")]
        {
            let hwnd = self.hwnd.ok_or(HandleError::Unavailable)?;
            let raw = RawWindowHandle::Win32(Win32WindowHandle::new(hwnd));
            // SAFETY: 句柄来自主窗口，只要设置窗口存活，该 HWND 一直有效。
            Ok(unsafe { WindowHandle::borrow_raw(raw) })
        }
        #[cfg(not(target_os = "windows"))]
        {
            self.window.window_handle()
        }
    }
}

impl HasDisplayHandle for ParentWindow {
    fn display_handle(&self) -> Result<DisplayHandle<'_>, HandleError> {
        #[cfg(target_os = "windows")]
        {
            let raw = RawDisplayHandle::Windows(WindowsDisplayHandle::new());
            // SAFETY: Windows 的显示句柄无状态，随进程生命周期有效。
            Ok(unsafe { DisplayHandle::borrow_raw(raw) })
        }
        #[cfg(not(target_os = "windows"))]
        {
            self.window.display_handle()
        }
    }
}
