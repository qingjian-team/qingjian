//! 把下好的安装包交给系统安装：macOS 打开「安装器」，Windows 过一次管理员确认后自动装完。

use std::path::Path;

/// 这个系统能不能在程序里安装更新；Linux 有几种装法，仍去下载页。
pub const SUPPORTED: bool = cfg!(any(windows, target_os = "macos"));

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(not(windows), allow(dead_code))]
pub enum Outcome {
    /// 安装程序打开了，余下的由用户在那边做。
    Opened,

    /// 用户没同意管理员确认。
    Declined,
}

/// `Err` 是给用户看的原因。
#[cfg(target_os = "macos")]
pub fn launch(package: &Path) -> Result<Outcome, String> {
    super::action::open(&package.to_string_lossy()).map(|()| Outcome::Opened)
}

/// 安装程序的退出码：开始前就取消（没同意管理员确认），或装到一半取消。
#[cfg(windows)]
const CANCELLED_BEFORE: u32 = 2;

#[cfg(windows)]
const CANCELLED_DURING: u32 = 5;

/// 静默安装，只显示进度；装的过程中本程序会被结束，装好后安装程序再打开它，所以正常不会等到返回。
/// 不用 `runas`：由安装程序自己申请管理员权限，它才记得原来的用户，装完以普通权限重新打开 Server 与设置。
#[cfg(windows)]
pub fn launch(package: &Path) -> Result<Outcome, String> {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Threading::{GetExitCodeProcess, INFINITE, WaitForSingleObject};
    use windows::Win32::UI::Shell::{
        SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW, ShellExecuteExW,
    };
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
    use windows::core::{HSTRING, PCWSTR, w};

    use crate::i18n::tr_args;

    let failed =
        |error: &dyn std::fmt::Display| tr_args("about.install_failed", &[("error", error)]);
    let file = HSTRING::from(package.as_os_str());
    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC,
        lpFile: PCWSTR(file.as_ptr()),
        lpParameters: w!("/SP- /SILENT /SUPPRESSMSGBOXES /NORESTART /FROMSETTINGS=1"),
        nShow: SW_SHOWNORMAL.0,
        ..Default::default()
    };
    unsafe { ShellExecuteExW(&mut info) }.map_err(|error| failed(&error))?;
    let mut code = 0;
    unsafe {
        WaitForSingleObject(info.hProcess, INFINITE);
        let exited = GetExitCodeProcess(info.hProcess, &mut code);
        let _ = CloseHandle(info.hProcess);
        exited.map_err(|error| failed(&error))?;
    }
    match code {
        0 => Ok(Outcome::Opened),
        CANCELLED_BEFORE | CANCELLED_DURING => Ok(Outcome::Declined),
        _ => Err(failed(&code)),
    }
}

#[cfg(not(any(windows, target_os = "macos")))]
pub fn launch(_package: &Path) -> Result<Outcome, String> {
    Err(crate::i18n::tr("about.open_site").to_owned())
}
