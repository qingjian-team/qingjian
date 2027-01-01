package app.qingjian.inputmethod.settings.widget

import android.annotation.SuppressLint
import android.content.Context
import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.RectF
import android.view.MotionEvent
import android.view.View
import android.view.accessibility.AccessibilityNodeInfo

/**
 * 粗轨道滑杆：已选那段 [on] 色、其余 [off] 色，白色圆钮带一点阴影；按住拖或点轨道任一处跳过去，按 [step] 取整。
 * 拖动中每变一档调 [onChange]，松手时调 [onCommit]。系统 SeekBar 的样子与页面不搭，所以自己画。
 */
@SuppressLint("ViewConstructor")
class Slider(
    context: Context,
    private val min: Int,
    private val max: Int,
    private val step: Int,
    initial: Int,
    private val on: Int,
    private val off: Int,
) : View(context) {
    private val density = resources.displayMetrics.density
    private val paint = Paint(Paint.ANTI_ALIAS_FLAG)
    private val rect = RectF()

    /** 代码设置滑块位置只更新显示，不触发松手提交。 */
    var value = snap(initial)
        set(raw) {
            val next = snap(raw)
            if (next == field) return
            field = next
            invalidate()
            onChange?.invoke(next)
        }

    var onChange: ((Int) -> Unit)? = null

    var onCommit: ((Int) -> Unit)? = null

    init {
        isFocusable = true
    }

    override fun onMeasure(widthMeasureSpec: Int, heightMeasureSpec: Int) =
        setMeasuredDimension(MeasureSpec.getSize(widthMeasureSpec), (HEIGHT_DP * density).toInt())

    private fun snap(raw: Int) = (min + Math.round((raw - min).toFloat() / step) * step).coerceIn(min, max)

    private val radius get() = KNOB_DP / 2 * density

    private fun fraction() = if (max == min) 0f else (value - min).toFloat() / (max - min)

    override fun onDraw(canvas: Canvas) {
        val cy = height / 2f
        val half = TRACK_DP / 2 * density
        val left = radius
        val right = width - radius
        val x = left + (right - left) * fraction()
        paint.color = off
        rect.set(left - half, cy - half, right + half, cy + half)
        canvas.drawRoundRect(rect, half, half, paint)
        paint.color = on
        rect.set(left - half, cy - half, x, cy + half)
        canvas.drawRoundRect(rect, half, half, paint)
        paint.color = SHADOW
        canvas.drawCircle(x, cy + density, radius, paint)
        paint.color = KNOB
        canvas.drawCircle(x, cy, radius - density * 0.5f, paint)
    }

    @SuppressLint("ClickableViewAccessibility")
    override fun onTouchEvent(event: MotionEvent): Boolean {
        if (!isEnabled) return false
        when (event.actionMasked) {
            MotionEvent.ACTION_DOWN -> {
                parent?.requestDisallowInterceptTouchEvent(true)
                follow(event.x)
            }
            MotionEvent.ACTION_MOVE -> follow(event.x)
            MotionEvent.ACTION_UP, MotionEvent.ACTION_CANCEL -> {
                follow(event.x)
                onCommit?.invoke(value)
            }
        }
        return true
    }

    private fun follow(x: Float) {
        val left = radius
        val right = width - radius
        val raw = min + ((x - left) / (right - left)).coerceIn(0f, 1f) * (max - min)
        value = Math.round(raw)
    }

    @Suppress("DEPRECATION")
    override fun onInitializeAccessibilityNodeInfo(info: AccessibilityNodeInfo) {
        super.onInitializeAccessibilityNodeInfo(info)
        info.className = "android.widget.SeekBar"
        info.rangeInfo = AccessibilityNodeInfo.RangeInfo.obtain(AccessibilityNodeInfo.RangeInfo.RANGE_TYPE_INT, min.toFloat(), max.toFloat(), value.toFloat())
    }

    private companion object {
        const val HEIGHT_DP = 32f
        const val TRACK_DP = 6f
        const val KNOB_DP = 24f
        const val KNOB = 0xFFFFFFFF.toInt()
        const val SHADOW = 0x40000000
    }
}
