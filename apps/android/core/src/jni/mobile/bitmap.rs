//! Android `android.graphics.Bitmap` 零拷贝锁像素桥接（`AndroidBitmap_lockPixels`）。
//!
//! 直接把 `MobileKeyboard` 的脏矩形行写进 Java 侧复用的 `ARGB_8888`（内存序为预乘 RGBA8）位图，
//! 省去 `ByteBuffer` 中转与整帧 `copyPixelsFromBuffer` 拷贝。

use ::jni::JNIEnv;
use ::jni::objects::JObject;
use bamboo_slip::DirtyRect;
use qingjian_mobile::MobileKeyboard;

/// 把 `keyboard` 中 `dirty` 区域按行直写进 `bitmap`。
#[cfg(target_os = "android")]
pub fn blit_dirty_to_bitmap<'local>(
    env: &JNIEnv<'local>,
    bitmap: &JObject<'local>,
    keyboard: &MobileKeyboard,
    dirty: DirtyRect,
) -> Result<bool, String> {
    use ndk::bitmap::{Bitmap, BitmapFormat};

    if dirty.is_empty() {
        return Ok(false);
    }
    if bitmap.is_null() {
        return Err("target bitmap is null".to_owned());
    }

    // SAFETY: `env` 与 `bitmap` 在本次 JNI 调用期间由 JVM 保证有效且非空。
    let native_bitmap = unsafe { Bitmap::from_jni(env.get_raw(), bitmap.as_raw()) };
    let info = native_bitmap
        .info()
        .map_err(|err| format!("AndroidBitmap_getInfo failed: {err}"))?;
    if info.format() != BitmapFormat::RGBA_8888 {
        return Err(format!(
            "unsupported bitmap format {:?}, expected RGBA_8888",
            info.format()
        ));
    }

    let right = dirty.x.saturating_add(dirty.width);
    let bottom = dirty.y.saturating_add(dirty.height);
    if right > info.width() || bottom > info.height() {
        return Err(format!(
            "dirty rect ({},{} {}x{}) exceeds bitmap {}x{}",
            dirty.x,
            dirty.y,
            dirty.width,
            dirty.height,
            info.width(),
            info.height()
        ));
    }

    let stride = info.stride() as usize;
    let byte_len = stride
        .checked_mul(info.height() as usize)
        .ok_or_else(|| "bitmap byte size overflow".to_owned())?;
    let locked = LockedBitmap::lock(&native_bitmap, stride, byte_len)?;
    // SAFETY: `LockedBitmap` 持有锁直至作用域结束，且 `byte_len == stride * height` 来自 `AndroidBitmap_getInfo`。
    let dst = unsafe { std::slice::from_raw_parts_mut(locked.ptr, locked.byte_len) };
    let copied = keyboard.copy_dirty_to_strided(dirty, dst, locked.stride);
    drop(locked);
    Ok(copied)
}

/// 把 `keyboard` 中 `dirty` 区域按行直写进 `HardwareBuffer`（API 29+ 零拷贝共享显存路径）。
#[cfg(target_os = "android")]
pub fn blit_dirty_to_hardware_buffer<'local>(
    env: &JNIEnv<'local>,
    hardware_buffer: &JObject<'local>,
    keyboard: &MobileKeyboard,
    dirty: DirtyRect,
) -> Result<bool, String> {
    use ndk::hardware_buffer::{HardwareBuffer, HardwareBufferUsage};
    use ndk::hardware_buffer_format::HardwareBufferFormat;

    if dirty.is_empty() {
        return Ok(false);
    }
    if hardware_buffer.is_null() {
        return Err("target hardware buffer is null".to_owned());
    }

    // SAFETY: `env` 与 `hardware_buffer` 在本次 JNI 调用期间由 JVM 保证有效且非空；
    // `from_jni` 返回借用句柄，不会在退出时错误释放 Java 持有的引用。
    let hw = unsafe { HardwareBuffer::from_jni(env.get_raw(), hardware_buffer.as_raw()) };
    let desc = hw.describe();
    if desc.format != HardwareBufferFormat::R8G8B8A8_UNORM {
        return Err(format!(
            "unsupported hardware buffer format {:?}, expected R8G8B8A8_UNORM",
            desc.format
        ));
    }
    let right = dirty.right();
    let bottom = dirty.bottom();
    if right > desc.width || bottom > desc.height {
        return Err(format!(
            "dirty rect ({},{} {}x{}) exceeds hardware buffer {}x{}",
            dirty.x, dirty.y, dirty.width, dirty.height, desc.width, desc.height
        ));
    }

    let stride_bytes = (desc.stride as usize)
        .checked_mul(4)
        .ok_or_else(|| "hardware buffer stride overflow".to_owned())?;
    let byte_len = stride_bytes
        .checked_mul(desc.height as usize)
        .ok_or_else(|| "hardware buffer byte size overflow".to_owned())?;
    let locked = LockedHardwareBuffer::lock(
        &hw,
        HardwareBufferUsage::CPU_WRITE_OFTEN,
        None,
        stride_bytes,
        byte_len,
    )
    .map_err(|err| format!("{err} (desc={desc:?})"))?;
    // SAFETY: `LockedHardwareBuffer` 持有写锁直至作用域结束，且 `byte_len == stride_bytes * height`。
    let dst = unsafe { std::slice::from_raw_parts_mut(locked.ptr, locked.byte_len) };
    let copied = keyboard.copy_dirty_to_strided(dirty, dst, locked.stride);
    drop(locked);
    Ok(copied)
}

/// 非 Android 主机测试占位：仅校验脏区非空。
#[cfg(not(target_os = "android"))]
pub fn blit_dirty_to_hardware_buffer<'local>(
    _env: &JNIEnv<'local>,
    _hardware_buffer: &JObject<'local>,
    _keyboard: &MobileKeyboard,
    dirty: DirtyRect,
) -> Result<bool, String> {
    Ok(!dirty.is_empty())
}

/// `AHardwareBuffer_lock` 的 RAII 守卫，确保任意路径退出都调用 `unlock`。
#[cfg(target_os = "android")]
struct LockedHardwareBuffer<'a> {
    hw: &'a ndk::hardware_buffer::HardwareBuffer,
    ptr: *mut u8,
    stride: usize,
    byte_len: usize,
}

#[cfg(target_os = "android")]
impl<'a> LockedHardwareBuffer<'a> {
    fn lock(
        hw: &'a ndk::hardware_buffer::HardwareBuffer,
        usage: ndk::hardware_buffer::HardwareBufferUsage,
        rect: Option<ndk::hardware_buffer::Rect>,
        stride: usize,
        byte_len: usize,
    ) -> Result<Self, String> {
        let raw = hw
            .lock(usage, None, rect)
            .map_err(|err| format!("AHardwareBuffer_lock failed: {err}"))?;
        if raw.is_null() {
            let _ = hw.unlock();
            return Err("AHardwareBuffer_lock returned null".to_owned());
        }
        Ok(Self {
            hw,
            ptr: raw.cast::<u8>(),
            stride,
            byte_len,
        })
    }
}

#[cfg(target_os = "android")]
impl Drop for LockedHardwareBuffer<'_> {
    fn drop(&mut self) {
        let _ = self.hw.unlock();
    }
}

/// 非 Android 主机测试占位：仅校验脏区非空。
#[cfg(not(target_os = "android"))]
pub fn blit_dirty_to_bitmap<'local>(
    _env: &JNIEnv<'local>,
    _bitmap: &JObject<'local>,
    _keyboard: &MobileKeyboard,
    dirty: DirtyRect,
) -> Result<bool, String> {
    Ok(!dirty.is_empty())
}

/// `AndroidBitmap_lockPixels` 的 RAII 守卫，确保任意路径退出都调用 `unlock_pixels`。
#[cfg(target_os = "android")]
struct LockedBitmap<'a> {
    /// 已锁定的位图引用。
    bitmap: &'a ndk::bitmap::Bitmap,

    /// 锁定后的像素基址。
    ptr: *mut u8,

    /// 位图行步长（字节）。
    stride: usize,

    /// 位图总字节数。
    byte_len: usize,
}

#[cfg(target_os = "android")]
impl<'a> LockedBitmap<'a> {
    fn lock(
        bitmap: &'a ndk::bitmap::Bitmap,
        stride: usize,
        byte_len: usize,
    ) -> Result<Self, String> {
        let raw = bitmap
            .lock_pixels()
            .map_err(|err| format!("AndroidBitmap_lockPixels failed: {err}"))?;
        if raw.is_null() {
            let _ = bitmap.unlock_pixels();
            return Err("AndroidBitmap_lockPixels returned null".to_owned());
        }
        Ok(Self {
            bitmap,
            ptr: raw.cast::<u8>(),
            stride,
            byte_len,
        })
    }
}

#[cfg(target_os = "android")]
impl Drop for LockedBitmap<'_> {
    fn drop(&mut self) {
        let _ = self.bitmap.unlock_pixels();
    }
}
