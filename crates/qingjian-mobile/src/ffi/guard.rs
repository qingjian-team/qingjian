//! C 出口的 panic 护栏：panic 跨 `extern "C"` 边界会直接中止进程（键盘扩展整个退掉、系统换回默认键盘；宿主 App 闪退），
//! 所以每个出口都在这里接住 panic、记一条日志并返回兜底值，这一下操作当没发生。

use std::panic::{AssertUnwindSafe, catch_unwind};

use super::types::{QjCommand, QjDirtyRect, QjFrameView, QjTouchResult};

/// 出口 panic 时返回给调用方的值：数字为 0、指针为空、结构体为缺省值。
pub(crate) trait FfiFallback {
    fn fallback() -> Self;
}

macro_rules! fallback_by_default {
    ($($ty:ty),* $(,)?) => {
        $(impl FfiFallback for $ty {
            fn fallback() -> Self {
                Self::default()
            }
        })*
    };
}

fallback_by_default!(
    (),
    u8,
    u32,
    u64,
    i32,
    f32,
    QjTouchResult,
    QjCommand,
    QjDirtyRect,
    QjFrameView
);

impl<T> FfiFallback for *const T {
    fn fallback() -> Self {
        std::ptr::null()
    }
}

impl<T> FfiFallback for *mut T {
    fn fallback() -> Self {
        std::ptr::null_mut()
    }
}

/// 跑一个出口的函数体，panic 时返回 [`FfiFallback::fallback`]。
///
/// 句柄里的状态在 panic 后可能只改了一半；按键事件彼此独立，下一次调用照常进行，不另做恢复。
pub(crate) fn ffi_guard<T: FfiFallback>(name: &'static str, body: impl FnOnce() -> T) -> T {
    catch_unwind(AssertUnwindSafe(body)).unwrap_or_else(|_| {
        tracing::error!(export = name, "mobile FFI export panicked");
        T::fallback()
    })
}

#[cfg(test)]
mod tests {
    use super::ffi_guard;

    #[test]
    fn a_panicking_export_returns_its_fallback() {
        assert_eq!(ffi_guard("test", || -> u32 { panic!("boom") }), 0);
        assert!(ffi_guard("test", || -> *const u8 { panic!("boom") }).is_null());
        assert_eq!(ffi_guard("test", || 7u8), 7);
    }
}
