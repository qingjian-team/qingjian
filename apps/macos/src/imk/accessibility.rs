//! 系统的「辅助功能」授权：能不能向某个应用投递合成按键，以及弹出授权提示。
//!
//! macOS 27.3 起用户可以只允许控制选中的几个应用，这时不带目标的 `AXIsProcessTrusted` 也返回真，
//! 所以要带上目标应用的 bundle identifier 问。用户随时能改授权，结果不缓存。

use std::ffi::{CStr, c_char, c_void};

use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2_foundation::{NSDictionary, NSNumber, NSString};

/// `RTLD_DEFAULT`：在进程已加载的所有动态库里找符号。
const RTLD_DEFAULT: *mut c_void = -2isize as *mut c_void;

unsafe extern "C" {
    fn dlsym(handle: *mut c_void, symbol: *const c_char) -> *mut c_void;
}

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGPreflightPostEventAccess() -> bool;
    fn CGRequestPostEventAccess() -> bool;
}

#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    static kAXTrustedCheckOptionPrompt: *const c_void;
    fn AXIsProcessTrusted() -> bool;
    fn AXIsProcessTrustedWithOptions(options: *const c_void) -> bool;
}

/// 按名字取系统框架导出的 `CFStringRef` 常量；27.3 才有的常量不能直接链接，旧系统上会启动不了。
fn string_constant(name: &CStr) -> Option<&'static NSString> {
    // SAFETY: 调用方只传 `CFStringRef` 常量的名字；符号地址处是指向常量字符串的指针，进程内一直有效，
    // CFString 与 NSString 免费桥接。
    unsafe {
        let symbol = dlsym(RTLD_DEFAULT, name.as_ptr()).cast::<*const NSString>();
        symbol.as_ref()?.as_ref()
    }
}

fn trusted_with(key: &NSString, value: &AnyObject) -> bool {
    let options = NSDictionary::from_slices(&[key], &[value]);
    // SAFETY: 字典在调用期间有效，键值都是 CF 能读的类型。
    unsafe { AXIsProcessTrustedWithOptions(Retained::as_ptr(&options).cast()) }
}

/// 能不能向 `app`（bundle identifier）投递合成按键；不知道是哪个应用时要求允许控制所有应用。
pub fn may_control(app: Option<&str>) -> bool {
    let target_key = string_constant(c"kAXTrustedCheckOptionTargetBundleIdentifier");
    let all_apps = string_constant(c"kAXTrustedCheckTargetAllApplications");
    if let (Some(key), Some(all_apps)) = (target_key, all_apps) {
        return match app {
            Some(app) => trusted_with(key, &NSString::from_str(app)),
            None => trusted_with(key, all_apps),
        };
    }
    // `CGPreflightPostEventAccess` 按进程缓存首次结果，授权后不重启仍可能是旧的 `false`，所以先问 AX
    // SAFETY: 无参数的只读查询。
    unsafe { AXIsProcessTrusted() || CGPreflightPostEventAccess() }
}

/// 没有任何授权时弹出系统的授权提示；已经允许过（哪怕只允许了几个应用）就不打扰。
pub fn request_if_missing() {
    // SAFETY: 无参数的只读查询。
    if unsafe { AXIsProcessTrusted() } {
        return;
    }
    // 后台进程调 `CGRequestPostEventAccess` 常常不弹窗，带 Prompt 选项的 AX 查询才会弹
    // SAFETY: 系统定义的常量字符串，与 NSString 免费桥接。
    let prompt: &NSString = unsafe { &*kAXTrustedCheckOptionPrompt.cast::<NSString>() };
    let ax_trusted = trusted_with(prompt, &NSNumber::new_bool(true));
    // 再登记一次 PostEvent，系统设置的列表里才会直接有青简这一项
    // SAFETY: 无参数调用。
    let post_event = ax_trusted || unsafe { CGRequestPostEventAccess() };
    tracing::info!(
        ax_trusted,
        post_event,
        "requested macOS Accessibility access for paired punctuation"
    );
}

#[cfg(test)]
mod tests {
    use super::string_constant;

    #[test]
    fn looks_up_exported_constants_and_tolerates_missing_ones() {
        let prompt = string_constant(c"kAXTrustedCheckOptionPrompt").map(ToString::to_string);
        assert_eq!(prompt.as_deref(), Some("AXTrustedCheckOptionPrompt"));
        assert!(string_constant(c"kQingjianNoSuchConstant").is_none());
    }
}
