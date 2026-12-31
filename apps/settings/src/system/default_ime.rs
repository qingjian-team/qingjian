//! Windows 默认输入法：把青简加入当前登录用户的输入法列表，再设为默认。
//! 写的是当前用户的设置，必须在普通权限、当前用户身份的进程里调用（设置程序或安装完成后的 `runasoriginaluser`）。

use windows::Win32::Foundation::{FreeLibrary, GetLastError, HMODULE};
use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
use windows::core::{PCSTR, s, w};

use crate::i18n::{tr, tr_args};

/// 青简的 InputTip：语言 zh-CN + 文本服务 CLSID + 语言配置 GUID。
pub const INPUT_TIP: &str =
    "0804:{4FDCA82D-E923-49BF-9E75-BB906B93B8BB}{8119F8E0-CF81-423B-9189-C0D7374324B3}";

/// 用户配置里存「替代默认输入法」的键；Windows 设置的「高级键盘设置」读它。
const PROFILE_KEY: &str = r"Control Panel\International\User Profile";

/// 当前用户启用着的输入法清单（Windows 设置里的「键盘」列表）。
const LANGUAGE_KEY: &str = r"Control Panel\International\User Profile\zh-Hans-CN";

const OVERRIDE_VALUE: &str = "InputMethodOverride";

/// `InstallLayoutOrTip` 的 `ILOT_DEFPROFILE`：把指定输入法同时设为默认。
const ILOT_DEFPROFILE: u32 = 0x0000_0002;

type InstallLayoutOrTipFn = unsafe extern "system" fn(*const u16, u32) -> i32;
type SetDefaultLayoutOrTipFn = unsafe extern "system" fn(*const u16, u32) -> i32;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ImeStatus {
    /// 是否已经加入当前用户的输入法列表。
    pub enabled: bool,

    /// 当前用户的默认输入法覆盖项是不是青简。
    pub is_default: bool,
}

/// 读当前用户的状态：只看 Windows 自己写的用户配置，不改任何东西。
pub fn status() -> ImeStatus {
    let enabled = windows_registry::CURRENT_USER
        .open(LANGUAGE_KEY)
        .and_then(|key| key.get_value(INPUT_TIP))
        .is_ok();
    let is_default = windows_registry::CURRENT_USER
        .open(PROFILE_KEY)
        .and_then(|key| key.get_string(OVERRIDE_VALUE))
        .is_ok_and(|value| value.eq_ignore_ascii_case(INPUT_TIP));
    ImeStatus {
        enabled,
        is_default,
    }
}

/// 把青简加入当前用户的输入法列表并设为默认。可重复调用。
pub fn set_default() -> Result<(), String> {
    let tip = wide(INPUT_TIP);
    let module = unsafe { LoadLibraryW(w!("input.dll")) }
        .map_err(|error| tr_args("language.default_ime_failed", &[("error", &error)]))?;
    let result = set_default_with(module, &tip);
    let _ = unsafe { FreeLibrary(module) };
    result
}

fn set_default_with(module: HMODULE, tip: &[u16]) -> Result<(), String> {
    let install: InstallLayoutOrTipFn = unsafe { symbol(module, s!("InstallLayoutOrTip")) }?;
    let set_default: SetDefaultLayoutOrTipFn =
        unsafe { symbol(module, s!("SetDefaultLayoutOrTip")) }?;
    // 先启用（加入当前用户的输入法列表），否则设置默认时系统可能找不到这个输入法。
    if unsafe { install(tip.as_ptr(), 0) } == 0 {
        return Err(last_error());
    }
    // 立刻生效（当前会话）；它不写用户默认覆盖项，持久化仍靠下面的 InputMethodOverride。
    if unsafe { set_default(tip.as_ptr(), 0) } == 0 {
        let _ = unsafe { install(tip.as_ptr(), ILOT_DEFPROFILE) };
    }
    // Windows 设置的「替代默认输入法」与 Set-WinDefaultInputMethodOverride 写的都是这个值。
    windows_registry::CURRENT_USER
        .create(PROFILE_KEY)
        .and_then(|key| key.set_string(OVERRIDE_VALUE, INPUT_TIP))
        .map_err(|error| tr_args("language.default_ime_failed", &[("error", &error)]))?;
    let status = status();
    if status.enabled && status.is_default {
        Ok(())
    } else {
        Err(tr("language.default_ime_not_applied").to_owned())
    }
}

unsafe fn symbol<T: Copy>(module: HMODULE, name: PCSTR) -> Result<T, String> {
    let address = unsafe { GetProcAddress(module, name) }
        .ok_or_else(|| tr("language.default_ime_unavailable").to_owned())?;
    Ok(unsafe { std::mem::transmute_copy::<_, T>(&address) })
}

fn last_error() -> String {
    let error = windows::core::Error::from(unsafe { GetLastError() });
    tr_args("language.default_ime_failed", &[("error", &error)])
}

/// 以 0 结尾的宽字符串。
fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

#[cfg(test)]
mod tests {
    use super::{ILOT_DEFPROFILE, INPUT_TIP, wide};

    #[test]
    fn input_tip_has_language_clsid_and_profile() {
        assert_eq!(INPUT_TIP.matches(':').count(), 1);
        assert_eq!(INPUT_TIP.matches('{').count(), 2);
        assert_eq!(INPUT_TIP.matches('}').count(), 2);
        assert!(INPUT_TIP.starts_with("0804:{4FDCA82D-"));
    }

    #[test]
    fn install_flag_matches_windows_header() {
        assert_eq!(ILOT_DEFPROFILE, 0x2);
    }

    #[test]
    fn wide_is_nul_terminated() {
        let value = wide("abc");
        assert_eq!(value, [b'a' as u16, b'b' as u16, b'c' as u16, 0]);
    }
}
