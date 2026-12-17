package app.qingjian.inputmethod.keyboard

import android.graphics.Canvas
import android.os.Debug
import android.os.SystemClock
import java.io.File
import kotlin.concurrent.thread

// Debug 版顶部的延迟与内存读数。

internal fun RustKeyboardView.recordTouchLatency(ms: Float) {
    lastTouchMs = ms
    updatePeak(lastTouchMs + lastRenderMs)
}

internal fun RustKeyboardView.recordRenderLatency(ms: Float, dirtyPct: Int) {
    lastRenderMs = ms
    lastDirtyPct = dirtyPct
    updatePeak(lastTouchMs + lastRenderMs)
    sampleMemoryIfDue()
}

internal fun RustKeyboardView.updatePeak(frameMs: Float) {
    val now = SystemClock.uptimeMillis()
    if (now - peakWindowStartMs > 10_000L || frameMs > peakFrameMs) {
        peakFrameMs = frameMs
        peakWindowStartMs = now
    }
}

internal fun RustKeyboardView.sampleMemoryIfDue() {
    val now = SystemClock.uptimeMillis()
    if (memSampling || (now - lastMemSampleMs < 1200L && lastMemSampleMs != 0L)) return
    lastMemSampleMs = now
    memSampling = true
    thread(name = "qingjian-hud-mem") {
        try {
            nativeMb = Debug.getNativeHeapAllocatedSize() / (1024f * 1024f)
            rssMb = readVmRssMb()
        } finally {
            memSampling = false
        }
    }
}

internal fun RustKeyboardView.readVmRssMb(): Float = try {
    var kb = 0L
    File("/proc/self/status").forEachLine { line ->
        if (line.startsWith("VmRSS:")) {
            val num = line.substring(6).trim().substringBefore(' ')
            kb = num.toLongOrNull() ?: 0L
        }
    }
    kb / 1024f
} catch (_: Throwable) {
    0f
}

internal fun RustKeyboardView.drawDebugHud(canvas: Canvas) {
    sampleMemoryIfDue()
    val hudH = hudOffsetPx.toFloat()
    if (hudH <= 0f) return
    val text = String.format(
        java.util.Locale.US,
        "T %.1fms · R %.1fms(%d%%) · P %.1fms · RSS %.1fM(N %.1fM)",
        lastTouchMs,
        lastRenderMs,
        lastDirtyPct,
        peakFrameMs,
        rssMb,
        nativeMb,
    )
    hudRect.set(0f, 0f, width.toFloat(), hudH)
    canvas.drawRect(hudRect, hudBgPaint)
    hudTextPaint.color = if (peakFrameMs > 8.3f) 0xFFFF8A65.toInt() else 0xFFE8F5E9.toInt()
    val textW = hudTextPaint.measureText(text)
    val left = ((width - textW) * 0.5f).coerceAtLeast(6f * density)
    val fm = hudTextPaint.fontMetrics
    val baseline = (hudH - (fm.descent - fm.ascent)) * 0.5f - fm.ascent
    canvas.drawText(text, left, baseline, hudTextPaint)
}
