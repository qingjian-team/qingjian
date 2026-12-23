package app.qingjian.inputmethod.keyboard

import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.RectF
import android.text.TextPaint
import android.view.Gravity
import android.view.View
import android.widget.PopupWindow
import app.qingjian.inputmethod.theme.Palette
import org.json.JSONObject
import kotlin.math.roundToInt

import app.qingjian.inputmethod.keyboard.RustKeyboardView.ChoicePopupItem

/**
 * Android 原生越顶长按选择气泡（`PopupWindow` + `isClippingEnabled = false`），
 * 几何与高亮状态完全由 Rust `ActiveChoicePopup` 唯一驱动，保证顶排键与候选条长按气泡可越出键盘顶边且与触摸命中像素对齐。
 */
internal class RustChoicePopupOverlay(private val view: RustKeyboardView) {
    private var items: List<ChoicePopupItem> = emptyList()
    private var slots: List<Pair<Float, Float>> = emptyList()
    private var highlighted: Int = -1
    private var vertical: Boolean = false
    private var lastWinX: Int = Int.MIN_VALUE
    private var lastWinY: Int = Int.MIN_VALUE
    private var lastW: Int = 0
    private var lastH: Int = 0
    private var lastJson: String? = null
    private var overlayPalette: Palette = view.palette

    private val dp = view.density
    private val fill = Paint(Paint.ANTI_ALIAS_FLAG)
    private val titlePaint = TextPaint(Paint.ANTI_ALIAS_FLAG).apply {
        textSize = 17f * dp
        textAlign = Paint.Align.CENTER
    }
    private val notePaint = TextPaint(Paint.ANTI_ALIAS_FLAG).apply {
        textSize = 11.5f * dp
        textAlign = Paint.Align.CENTER
    }
    private val rect = RectF()
    private val winLoc = IntArray(2)

    private val content = object : View(view.context) {
        override fun onDraw(canvas: Canvas) = drawPopup(canvas, width.toFloat(), height.toFloat())
    }

    private val window = PopupWindow(content).apply {
        isTouchable = false
        isFocusable = false
        isClippingEnabled = false
        elevation = 0f
    }

    fun updatePalette(next: Palette) {
        overlayPalette = next
        if (window.isShowing) content.invalidate()
    }

    fun showOrUpdate(json: String) {
        if (view.windowToken == null) return
        if (window.isShowing && json == lastJson) return
        val obj = try {
            JSONObject(json)
        } catch (_: Throwable) {
            return
        }
        val px = obj.optDouble("x", 0.0).toFloat()
        val py = obj.optDouble("y", 0.0).toFloat()
        val wPx = obj.optDouble("width", 0.0).roundToInt().coerceAtLeast(1)
        val hPx = obj.optDouble("height", 0.0).roundToInt().coerceAtLeast(1)
        vertical = obj.optBoolean("vertical", false)
        highlighted = if (obj.isNull("highlighted")) -1 else obj.optInt("highlighted", -1)

        val slotsArr = obj.optJSONArray("slots") ?: return
        val parsedSlots = ArrayList<Pair<Float, Float>>(slotsArr.length())
        for (i in 0 until slotsArr.length()) {
            val pair = slotsArr.optJSONArray(i) ?: continue
            parsedSlots.add(pair.optDouble(0, 0.0).toFloat() to pair.optDouble(1, 0.0).toFloat())
        }
        val itemsArr = obj.optJSONArray("items") ?: return
        val parsedItems = ArrayList<ChoicePopupItem>(itemsArr.length())
        for (i in 0 until itemsArr.length()) {
            val itObj = itemsArr.optJSONObject(i) ?: continue
            parsedItems.add(
                ChoicePopupItem(
                    title = itObj.optString("title", ""),
                    note = itObj.optString("note", ""),
                    fresh = itObj.optBoolean("fresh", false),
                ),
            )
        }
        if (parsedItems.isEmpty() || parsedSlots.size != parsedItems.size) {
            dismiss()
            return
        }
        slots = parsedSlots
        items = parsedItems
        lastJson = json

        view.getLocationInWindow(winLoc)
        val winX = winLoc[0] + px.roundToInt()
        val winY = winLoc[1] + view.hudOffsetPx + py.roundToInt()
        if (!window.isShowing) {
            window.width = wPx
            window.height = hPx
            try {
                window.showAtLocation(view, Gravity.NO_GRAVITY, winX, winY)
            } catch (_: Throwable) {
                return
            }
            lastWinX = winX
            lastWinY = winY
            lastW = wPx
            lastH = hPx
        } else if (winX != lastWinX || winY != lastWinY || wPx != lastW || hPx != lastH) {
            window.update(winX, winY, wPx, hPx)
            lastWinX = winX
            lastWinY = winY
            lastW = wPx
            lastH = hPx
        }
        content.invalidate()
    }

    fun dismiss() {
        lastJson = null
        if (window.isShowing) {
            try {
                window.dismiss()
            } catch (_: Throwable) {
            }
        }
        lastWinX = Int.MIN_VALUE
        lastWinY = Int.MIN_VALUE
        lastW = 0
        lastH = 0
    }

    private fun drawPopup(canvas: Canvas, width: Float, height: Float) {
        val p = overlayPalette
        val radius = (p.boardRadius ?: 12f) * view.density
        val itemRadius = maxOf(p.keyRadius ?: 8f, 8f) * view.density
        val margin = 5f * view.density
        fill.color = p.keyShadow
        canvas.drawRoundRect(0f, view.density, width, height, radius, radius, fill)
        fill.color = p.surface
        canvas.drawRoundRect(0f, 0f, width, (height - view.density).coerceAtLeast(1f), radius, radius, fill)

        for (i in items.indices) {
            val (start, size) = slots[i]
            val item = items[i]
            val rx: Float
            val ry: Float
            val rw: Float
            val rh: Float
            if (vertical) {
                rx = margin
                ry = start
                rw = (width - margin * 2f).coerceAtLeast(1f)
                rh = size
            } else {
                rx = start
                ry = margin
                rw = size
                rh = (height - margin * 2f - view.density).coerceAtLeast(1f)
            }
            val selected = i == highlighted
            if (selected) {
                rect.set(rx, ry, rx + rw, ry + rh)
                fill.color = p.accent
                canvas.drawRoundRect(rect, itemRadius, itemRadius, fill)
            }
            val cx = rx + rw * 0.5f
            titlePaint.color = when {
                selected -> p.onAccent
                item.fresh -> p.fresh
                else -> p.text
            }
            if (item.note.isEmpty()) {
                val fm = titlePaint.fontMetrics
                val baseline = ry + (rh - (fm.descent - fm.ascent)) * 0.5f - fm.ascent
                canvas.drawText(item.title, cx, baseline, titlePaint)
            } else {
                notePaint.color = if (selected) p.onAccentGloss else p.gloss
                val tfm = titlePaint.fontMetrics
                val nfm = notePaint.fontMetrics
                val th = tfm.descent - tfm.ascent
                val nh = nfm.descent - nfm.ascent
                val gap = 2f * view.density
                val y0 = ry + (rh - (th + gap + nh)) * 0.5f
                canvas.drawText(item.title, cx, y0 - tfm.ascent, titlePaint)
                canvas.drawText(item.note, cx, y0 + th + gap - nfm.ascent, notePaint)
            }
        }
    }
}
