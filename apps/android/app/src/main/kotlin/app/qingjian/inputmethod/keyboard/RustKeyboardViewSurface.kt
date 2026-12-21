package app.qingjian.inputmethod.keyboard

import android.graphics.Bitmap
import android.graphics.ColorSpace
import android.hardware.HardwareBuffer
import android.os.Build
import android.view.View
import app.qingjian.inputmethod.BuildConfig
import app.qingjian.inputmethod.core.AppLog
import app.qingjian.inputmethod.core.Native

// 出帧：HardwareBuffer 零拷贝或软件位图两条路径，按脏矩形渲染。

internal fun RustKeyboardView.useHardwareBufferPath(): Boolean =
    !hwDisabled && Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q

internal fun RustKeyboardView.ensureSurface(h: Long): Pair<Int, Int>? {
    val packed = Native.mobileSize(h)
    val w = (packed ushr 32).toInt()
    val hPx = (packed and 0xFFFF_FFFFL).toInt()
    if (w <= 0 || hPx <= 0) return null
    if (useHardwareBufferPath()) {
        if (ensureHardwareBuffers(w, hPx)) {
            return w to hPx
        }
        hwDisabled = true
        releaseHardwareBuffers()
    }
    ensureSoftwareBitmap(w, hPx)
    return w to hPx
}

internal fun RustKeyboardView.ensureHardwareBuffers(w: Int, hPx: Int): Boolean {
    if (Build.VERSION.SDK_INT < Build.VERSION_CODES.Q) return false
    if (hwWidth == w && hwHeight == hPx && hwBuffers[0] != null && hwBuffers[1] != null) {
        return true
    }
    releaseHardwareBuffers()
    return try {
        val usage = HardwareBuffer.USAGE_CPU_READ_OFTEN or
            HardwareBuffer.USAGE_CPU_WRITE_OFTEN or
            HardwareBuffer.USAGE_GPU_SAMPLED_IMAGE
        if (!HardwareBuffer.isSupported(w, hPx, HardwareBuffer.RGBA_8888, 1, usage)) {
            return false
        }
        val b0 = HardwareBuffer.create(w, hPx, HardwareBuffer.RGBA_8888, 1, usage)
        val b1 = try {
            HardwareBuffer.create(w, hPx, HardwareBuffer.RGBA_8888, 1, usage)
        } catch (t: Throwable) {
            b0.close()
            throw t
        }
        hwBuffers[0] = b0
        hwBuffers[1] = b1
        hwSlotDirty[0].setEmpty()
        hwSlotDirty[1].setEmpty()
        hwSlotInitialized[0] = false
        hwSlotInitialized[1] = false
        hwActiveSlot = 0
        hwWidth = w
        hwHeight = hPx
        bitmap?.recycle()
        bitmap = null
        true
    } catch (t: Throwable) {
        AppLog.warn("HardwareBuffer allocation failed, falling back to software Bitmap: $t")
        false
    }
}

internal fun RustKeyboardView.releaseHardwareBuffers() {
    for (i in 0..1) {
        hwBitmaps[i]?.recycle()
        hwBitmaps[i] = null
        hwBuffers[i]?.close()
        hwBuffers[i] = null
        hwSlotDirty[i].setEmpty()
        hwSlotInitialized[i] = false
    }
    hwActiveSlot = 0
    hwWidth = 0
    hwHeight = 0
}

internal fun RustKeyboardView.ensureSoftwareBitmap(w: Int, hPx: Int): Bitmap {
    val existing = bitmap
    if (existing != null && !existing.isRecycled && existing.width == w && existing.height == hPx) {
        return existing
    }
    existing?.recycle()
    val created = Bitmap.createBitmap(w, hPx, Bitmap.Config.ARGB_8888)
    bitmap = created
    return created
}

internal fun RustKeyboardView.canRenderNow(): Boolean =
    !destroyed && handle != 0L && windowVisible && isAttachedToWindow &&
        windowVisibility == View.VISIBLE && visibility == View.VISIBLE

internal fun RustKeyboardView.hasRenderedFrame(): Boolean {
    val bmp = if (useHardwareBufferPath()) hwBitmaps[hwActiveSlot] else bitmap
    return bmp != null && !bmp.isRecycled
}

internal fun RustKeyboardView.renderDirty(invalidateView: Boolean = true) {
    val h = handle
    if (destroyed || h == 0L) return
    if (!canRenderNow()) {
        pendingRender = true
        return
    }
    pendingRender = false
    val (surfW, surfH) = ensureSurface(h) ?: return
    val r0 = if (BuildConfig.DEBUG) System.nanoTime() else 0L
    val rendered = if (useHardwareBufferPath() && Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
        val nextSlot = 1 - hwActiveSlot
        val hb = hwBuffers[nextSlot] ?: return
        // 先释放两帧前的旧 Bitmap 包装，确保写锁期间无任何硬件位图引用该缓冲
        hwBitmaps[nextSlot]?.recycle()
        hwBitmaps[nextSlot] = null
        val extraX: Int
        val extraY: Int
        val extraW: Int
        val extraH: Int
        if (!hwSlotInitialized[nextSlot]) {
            extraX = 0
            extraY = 0
            extraW = surfW
            extraH = surfH
        } else {
            val r = hwSlotDirty[nextSlot]
            extraX = r.left
            extraY = r.top
            extraW = r.width()
            extraH = r.height()
        }
        val status = Native.mobileRenderToHardwareBuffer(
            h,
            hb,
            extraX,
            extraY,
            extraW,
            extraH,
            dirtyOut,
        )
        when {
            status > 0 -> {
                val wrapped = Bitmap.wrapHardwareBuffer(hb, ColorSpace.get(ColorSpace.Named.SRGB))
                if (wrapped != null) {
                    hwSlotInitialized[nextSlot] = true
                    hwSlotDirty[nextSlot].setEmpty()
                    val dx = dirtyOut[0]
                    val dy = dirtyOut[1]
                    val dw = dirtyOut[2]
                    val dh = dirtyOut[3]
                    if (dw > 0 && dh > 0) {
                        hwSlotDirty[1 - nextSlot].union(dx, dy, dx + dw, dy + dh)
                    }
                    hwBitmaps[nextSlot] = wrapped
                    hwActiveSlot = nextSlot
                    true
                } else {
                    hwDisabled = true
                    releaseHardwareBuffers()
                    val bmp = ensureSoftwareBitmap(surfW, surfH)
                    Native.mobileRenderToBitmap(h, bmp, dirtyOut)
                }
            }
            status < 0 -> {
                // 驱动不支持 CPU 锁写时当帧立即降级到软件 Bitmap，保证绝不白屏
                hwDisabled = true
                releaseHardwareBuffers()
                val bmp = ensureSoftwareBitmap(surfW, surfH)
                Native.mobileRenderToBitmap(h, bmp, dirtyOut)
            }
            else -> false
        }
    } else {
        val bmp = ensureSoftwareBitmap(surfW, surfH)
        Native.mobileRenderToBitmap(h, bmp, dirtyOut)
    }
    if (rendered) {
        a11yDirty = true
        refreshVisibleClipImages(h)
        val x = dirtyOut[0]
        val y = dirtyOut[1]
        val w = dirtyOut[2]
        val hPx = dirtyOut[3]
        if (BuildConfig.DEBUG) {
            val renderMs = (System.nanoTime() - r0) / 1_000_000f
            val totalPx = (surfW.toLong() * surfH.toLong()).coerceAtLeast(1L)
            val dirtyPct = ((w.toLong() * hPx.toLong()) * 100L / totalPx).toInt().coerceIn(0, 100)
            recordRenderLatency(renderMs, dirtyPct)
        }
        if (invalidateView) {
            val topOff = hudOffsetPx
            if (w > 0 && hPx > 0) {
                @Suppress("DEPRECATION")
                invalidate(x, y + topOff, x + w, y + hPx + topOff)
                if (BuildConfig.DEBUG && topOff > 0) {
                    @Suppress("DEPRECATION")
                    invalidate(0, 0, width, topOff)
                }
            } else {
                invalidate()
            }
        }
    }
}
