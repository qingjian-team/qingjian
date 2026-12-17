package app.qingjian.inputmethod.keyboard

import android.os.SystemClock
import android.view.MotionEvent
import app.qingjian.inputmethod.core.Native
import app.qingjian.inputmethod.keyboard.RustKeyboardView.Companion.PHASE_DOWN
import app.qingjian.inputmethod.keyboard.RustKeyboardView.Companion.PHASE_UP
import kotlin.math.abs

// 键盘高度调节手柄的拖动。

internal fun RustKeyboardView.applyLocalHeightPercent(percent: Int) {
    if (settings.heightPercent == percent) return
    settings = settings.copy(heightPercent = percent)
    requestLayout()
}

internal fun RustKeyboardView.handleResizeDragTouch(h: Long, event: MotionEvent): Boolean {
    if (!Native.mobileIsResizing(h)) {
        resizePointerId = -1
        resizeDragged = false
        return false
    }
    val stripPx = stripHeightPx.toFloat()
    val localY = event.y - hudOffsetPx
    when (event.actionMasked) {
        MotionEvent.ACTION_DOWN -> {
            if (localY in 0f..stripPx) {
                // 全宽可上下拖动；若未拖动即抬手则在 UP 时转交点按「完成」
                resizePointerId = event.getPointerId(0)
                resizeStartRawY = event.rawY
                resizeDownX = event.x
                resizeDownY = localY
                resizeDragged = false
                return true
            }
        }
        MotionEvent.ACTION_MOVE -> if (resizePointerId >= 0) {
            val delta = resizeStartRawY - event.rawY
            if (resizeDragged || abs(delta) > 6f * density) {
                resizeDragged = true
                if (Native.mobileOnResizeDrag(h, delta, false)) {
                    drainCommands()
                }
                renderDirty()
            }
            return true
        }
        MotionEvent.ACTION_UP, MotionEvent.ACTION_CANCEL -> if (resizePointerId >= 0) {
            val delta = resizeStartRawY - event.rawY
            val dragged = resizeDragged
            val downX = resizeDownX
            val downY = resizeDownY
            val pid = resizePointerId
            resizePointerId = -1
            resizeDragged = false
            if (dragged) {
                if (Native.mobileOnResizeDrag(h, delta, true)) {
                    drainCommands()
                }
                renderDirty()
            } else if (event.actionMasked == MotionEvent.ACTION_UP) {
                val now = SystemClock.uptimeMillis()
                handleOutcome(Native.mobileOnTouch(h, pid, PHASE_DOWN, downX, downY, now))
                handleOutcome(Native.mobileOnTouch(h, pid, PHASE_UP, event.x, localY, now + 1L))
            }
            return true
        }
    }
    return false
}
