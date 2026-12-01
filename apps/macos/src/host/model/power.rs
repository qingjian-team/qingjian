//! 监听 macOS 供电状态与低电量模式系统通知，在电源变化时更新知意「自动」档位。

use std::ffi::c_void;
use std::ptr::NonNull;

use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::{AnyClass, AnyObject};
use objc2::{MainThreadMarker, msg_send};
use objc2_core_foundation::{CFRetained, CFString, CFType};
use objc2_foundation::{NSProcessInfo, NSString};

#[link(name = "IOKit", kind = "framework")]
unsafe extern "C" {
    fn IOPSCopyPowerSourcesInfo() -> *const c_void;
    fn IOPSGetProvidingPowerSourceType(blob: *const c_void) -> *const CFString;
    fn IOPSNotificationCreateRunLoopSource(
        callback: unsafe extern "C" fn(*mut c_void),
        context: *mut c_void,
    ) -> *mut CFType;
}

// CoreFoundation 与 Foundation 已由 objc2-core-foundation / objc2-foundation 链接
unsafe extern "C" {
    fn CFRunLoopGetMain() -> *const c_void;
    fn CFRunLoopAddSource(rl: *const c_void, source: *const CFType, mode: NonNull<CFString>);
    fn CFRunLoopSourceInvalidate(source: *const CFType);
    static kCFRunLoopCommonModes: NonNull<CFString>;
    static NSProcessInfoPowerStateDidChangeNotification: &'static NSString;
}

/// 挂在主运行循环与通知中心上的电源监听句柄；随 `Host` 存活，析构时自动注销。
pub struct PowerObserver {
    /// IOKit 外接电源 / 电池切换的 RunLoop 事件源。
    power_source: Option<CFRetained<CFType>>,

    /// Foundation 低电量模式切换通知的观察者令牌。
    low_power_token: Option<Retained<AnyObject>>,
}

impl PowerObserver {
    /// 在主线程注册供电与低电量模式变化监听。
    pub fn new(_mtm: MainThreadMarker) -> Self {
        // SAFETY: Create 规则，返回的 CFRunLoopSource 归这里经 CFRetained 管理；
        // 挂到主线程 RunLoop 的 CommonModes，插拔电源时在主线程回调。
        let power_source = unsafe {
            NonNull::new(IOPSNotificationCreateRunLoopSource(
                power_source_changed,
                std::ptr::null_mut(),
            ))
            .map(|raw| {
                let source = CFRetained::from_raw(raw);
                let main_loop = CFRunLoopGetMain();
                if !main_loop.is_null() {
                    CFRunLoopAddSource(
                        main_loop,
                        CFRetained::as_ptr(&source).as_ptr(),
                        kCFRunLoopCommonModes,
                    );
                }
                source
            })
        };
        let main_queue = AnyClass::get(c"NSOperationQueue").map(|cls| {
            // SAFETY: mainQueue 返回主线程关联的全局队列，保证通知回调落在主线程。
            let queue: Retained<AnyObject> = unsafe { msg_send![cls, mainQueue] };
            queue
        });
        let low_power_token = observe_low_power(None, main_queue.as_deref(), notify_host);
        Self {
            power_source,
            low_power_token,
        }
    }
}

impl Drop for PowerObserver {
    fn drop(&mut self) {
        if let Some(source) = self.power_source.take() {
            // SAFETY: Invalidate 会把事件源从挂过的所有 RunLoop 中一并移除。
            unsafe {
                CFRunLoopSourceInvalidate(CFRetained::as_ptr(&source).as_ptr());
            }
        }
        if let Some(token) = self.low_power_token.take() {
            remove_low_power_observer(&token);
        }
    }
}

/// 当前是否由电池供电（台式机或外接电源返回 `false`）。
pub fn on_battery() -> bool {
    // SAFETY: Copy 规则，返回的电源信息快照由这里经 CFRetained 释放；
    // ProvidingPowerSourceType 返回的字符串归快照所有，只读不释放。
    unsafe {
        let Some(blob) = NonNull::new(IOPSCopyPowerSourcesInfo().cast_mut()) else {
            return false;
        };
        let blob: CFRetained<CFType> = CFRetained::from_raw(blob.cast());
        IOPSGetProvidingPowerSourceType(CFRetained::as_ptr(&blob).as_ptr().cast())
            .as_ref()
            .is_some_and(|source| source.to_string() == "Battery Power")
    }
}

/// 系统是否开启了 macOS「低电量模式」。
pub fn low_power_mode() -> bool {
    NSProcessInfo::processInfo().isLowPowerModeEnabled()
}

unsafe extern "C" fn power_source_changed(_context: *mut c_void) {
    notify_host();
}

fn notify_host() {
    if crate::imk::catch_panic("power state notification", || {
        crate::host::with(|h| h.refresh_choice_tier());
    })
    .is_none()
    {
        crate::imk::recover_from_panic(None);
    }
}

fn observe_low_power(
    object: Option<&AnyObject>,
    queue: Option<&AnyObject>,
    on_change: impl Fn() + 'static,
) -> Option<Retained<AnyObject>> {
    let center_cls = AnyClass::get(c"NSNotificationCenter")?;
    let block = RcBlock::new(move |_notification: NonNull<AnyObject>| {
        on_change();
    });
    // SAFETY: defaultCenter 返回进程级单例；NSProcessInfoPowerStateDidChangeNotification 为系统导出常量；
    // 返回的观察者令牌由调用方持有，Drop 时经 removeObserver: 注销。
    unsafe {
        let center: Retained<AnyObject> = msg_send![center_cls, defaultCenter];
        let token: Retained<AnyObject> = msg_send![
            &*center,
            addObserverForName: NSProcessInfoPowerStateDidChangeNotification,
            object: object,
            queue: queue,
            usingBlock: &*block,
        ];
        Some(token)
    }
}

fn remove_low_power_observer(token: &AnyObject) {
    let Some(center_cls) = AnyClass::get(c"NSNotificationCenter") else {
        return;
    };
    // SAFETY: 成对注销 addObserverForName 返回的观察者令牌。
    unsafe {
        let center: Retained<AnyObject> = msg_send![center_cls, defaultCenter];
        let _: () = msg_send![&*center, removeObserver: token];
    }
}

#[cfg(test)]
mod tests {
    use std::ffi::c_void;
    use std::ptr::NonNull;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use objc2::msg_send;
    use objc2::rc::Retained;
    use objc2::runtime::{AnyClass, AnyObject};
    use objc2_core_foundation::{CFRetained, CFType};
    use objc2_foundation::NSObject;
    use qingjian_core::ChoiceTier;
    use qingjian_platform::ZhiyiTier;

    use super::{
        CFRunLoopSourceInvalidate, IOPSNotificationCreateRunLoopSource,
        NSProcessInfoPowerStateDidChangeNotification, low_power_mode, observe_low_power,
        on_battery, remove_low_power_observer,
    };

    unsafe extern "C" fn noop_power_callback(_context: *mut c_void) {}

    #[test]
    fn power_queries_succeed_and_resolve_valid_tier() {
        let battery = on_battery();
        let low_power = low_power_mode();
        let resolved = ZhiyiTier::Auto.resolve(battery, low_power);
        if low_power {
            assert_eq!(resolved, ChoiceTier::Saver);
        } else if battery {
            assert_eq!(resolved, ChoiceTier::Balanced);
        } else {
            assert_eq!(resolved, ChoiceTier::Accurate);
        }
    }

    #[test]
    fn power_notifications_register_fire_and_unregister() {
        let name = unsafe { NSProcessInfoPowerStateDidChangeNotification.to_string() };
        assert_eq!(name, "NSProcessInfoPowerStateDidChangeNotification");

        let source = unsafe {
            NonNull::new(IOPSNotificationCreateRunLoopSource(
                noop_power_callback,
                std::ptr::null_mut(),
            ))
            .map(|raw| CFRetained::<CFType>::from_raw(raw))
        };
        assert!(source.is_some());
        if let Some(source) = source {
            unsafe { CFRunLoopSourceInvalidate(CFRetained::as_ptr(&source).as_ptr()) };
        }

        let sender = NSObject::new();
        let sender_obj: &AnyObject = &sender;
        let hits = Arc::new(AtomicUsize::new(0));
        let hits_clone = Arc::clone(&hits);
        let token = observe_low_power(Some(sender_obj), None, move || {
            hits_clone.fetch_add(1, Ordering::SeqCst);
        })
        .expect("NSNotificationCenter should register observer");

        let center_cls = AnyClass::get(c"NSNotificationCenter").unwrap();
        let center: Retained<AnyObject> = unsafe { msg_send![center_cls, defaultCenter] };
        let _: () = unsafe {
            msg_send![
                &*center,
                postNotificationName: NSProcessInfoPowerStateDidChangeNotification,
                object: Some(sender_obj),
            ]
        };
        assert_eq!(hits.load(Ordering::SeqCst), 1);

        remove_low_power_observer(&token);
        let _: () = unsafe {
            msg_send![
                &*center,
                postNotificationName: NSProcessInfoPowerStateDidChangeNotification,
                object: Some(sender_obj),
            ]
        };
        assert_eq!(hits.load(Ordering::SeqCst), 1);
    }
}
