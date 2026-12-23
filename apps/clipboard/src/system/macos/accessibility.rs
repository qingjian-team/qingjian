//! 系统的「辅助功能」授权：能不能向原来的程序模拟 ⌘V。
//!
//! macOS 27.3 起用户可以只允许控制选中的几个应用，这时不带目标去问也返回真，所以要带上目标应用的
//! bundle identifier。输入法壳的 `imk/accessibility.rs` 是同一套查法，改一边时看一下另一边。

use std::ffi::CStr;

use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2_foundation::{NSDictionary, NSNumber, NSString};

use super::ffi::{AXIsProcessTrustedWithOptions, RTLD_DEFAULT, dlsym, kAXTrustedCheckOptionPrompt};

/// 按名字取系统框架导出的 `CFStringRef` 常量；27.3 才有的常量不能直接链接，旧系统上会启动不了。
fn string_constant(name: &CStr) -> Option<&'static NSString> {
    // SAFETY: 调用方只传 `CFStringRef` 常量的名字；符号地址处是指向常量字符串的指针，进程内一直有效，
    // CFString 与 NSString 免费桥接。
    unsafe {
        let symbol = dlsym(RTLD_DEFAULT, name.as_ptr()).cast::<*const NSString>();
        symbol.as_ref()?.as_ref()
    }
}

/// 能不能向 `app`（bundle identifier）发按键，不能时让系统弹授权提示（弹不弹由系统定，不会每次都弹）；
/// 不知道是哪个应用时要求允许控制所有应用。
pub fn may_control_or_ask(app: Option<&str>) -> bool {
    // SAFETY: 系统定义的常量字符串，与 NSString 免费桥接。
    let prompt: &NSString = unsafe { &*kAXTrustedCheckOptionPrompt.cast::<NSString>() };
    let yes = NSNumber::new_bool(true);
    let mut keys = vec![prompt];
    let mut values: Vec<&AnyObject> = vec![&yes];
    let name = app.map(NSString::from_str);
    let all_apps = string_constant(c"kAXTrustedCheckTargetAllApplications");
    let target_key = string_constant(c"kAXTrustedCheckOptionTargetBundleIdentifier");
    if let (Some(key), Some(target)) = (target_key, name.as_deref().or(all_apps)) {
        keys.push(key);
        values.push(target);
    }
    let options = NSDictionary::from_slices(&keys, &values);
    // SAFETY: 字典在调用期间有效，键值都是 CF 能读的类型。
    unsafe { AXIsProcessTrustedWithOptions(Retained::as_ptr(&options).cast()) }
}
