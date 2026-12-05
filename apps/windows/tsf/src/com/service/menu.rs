//! 任务栏「中 / 英」图标右键菜单的转发：由 Server 在独立进程与线程里弹出，
//! 避免在宿主（`explorer.exe` / `InputHost.dll`）UI 线程跑 Win32 模态菜单循环（#1232 / #1219 / #1261）。

use windows::Win32::Foundation::POINT;
use windows::Win32::UI::WindowsAndMessaging::{ASFW_ANY, AllowSetForegroundWindow};

use qingjian_platform::protocol::IndicatorCommand;

use super::TextService_Impl;
use crate::com::log::log;

impl TextService_Impl {
    pub(super) fn show_indicator_menu(&self, point: POINT) {
        // 菜单与菜单触发的设置窗都由 Server 进程弹出；把前台权让出去，菜单才能正确获焦并在点外部时关闭。
        let _ = unsafe { AllowSetForegroundWindow(ASFW_ANY) };
        match self.engine.borrow_mut().as_mut() {
            Some(client) => {
                if let Err(error) = client.indicator(IndicatorCommand::ShowMenu {
                    x: point.x,
                    y: point.y,
                }) {
                    log(&format!(
                        "failed to request indicator menu from server: {error}"
                    ));
                }
            }
            None => log("indicator menu skipped: server not connected"),
        }
    }
}
