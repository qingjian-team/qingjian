package app.qingjian.inputmethod.panel

import android.annotation.SuppressLint
import android.content.Context
import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.RectF
import android.os.Handler
import android.os.Looper
import android.view.MotionEvent
import app.qingjian.inputmethod.panel.base.PanelIcons.Icon
import app.qingjian.inputmethod.panel.base.PanelView
import app.qingjian.inputmethod.panel.base.Tabs
import app.qingjian.inputmethod.theme.Palette
import kotlin.math.abs

/**
 * 编辑板（工具栏的光标图标进）：不打字，只挪光标、选字、复制粘贴。四列四行的格子：左上三列三行是一整块方向盘，
 * 中间「开始选择」，点开后方向键与开头 / 结尾都带着选区走；右边一列删除、复制、剪切，最下一排到开头、全选、到结尾、粘贴。
 * 方向键与删除按住连发；没选中字时复制、剪切是灰的。
 */
@SuppressLint("ViewConstructor")
class EditPanel(
    context: Context,
    palette: Palette,
    actions: PanelActions,
    headerHeight: Float,
) : PanelView(context, palette, actions, headerHeight) {
    private enum class Tile(val icon: Icon?, val label: String, val repeats: Boolean = false) {
        UP(Icon.UP, "", repeats = true),
        DOWN(Icon.DOWN, "", repeats = true),
        LEFT(Icon.LEFT, "", repeats = true),
        RIGHT(Icon.RIGHT, "", repeats = true),
        SELECT(null, ""),
        DELETE(Icon.BACKSPACE, "删除", repeats = true),
        COPY(Icon.COPY, "复制"),
        CUT(Icon.CUT, "剪切"),
        START(Icon.TO_START, ""),
        SELECT_ALL(Icon.SELECT_ALL, "全选"),
        END(Icon.TO_END, ""),
        PASTE(Icon.PASTE, "粘贴"),
    }

    private val tabs = Tabs(ink, scrollable(true) { _, _ -> false }, Tabs.Style.UNDERLINE)
        .apply { labels = listOf("文字编辑") }

    private val body = RectF()
    private val pad = RectF()
    private val select = RectF()
    private val cell = RectF()
    private val border = Paint(Paint.ANTI_ALIAS_FLAG).apply { style = Paint.Style.STROKE }

    /** 「开始选择」点开了：移光标时选区跟着变。 */
    private var selecting = false

    /** 手指按着的那一格，画成按下的颜色。 */
    private var pressed: Tile? = null

    private val repeater = Handler(Looper.getMainLooper())
    private var repeating: Tile? = null
    private val repeat = object : Runnable {
        override fun run() {
            val tile = repeating ?: return
            perform(tile)
            invalidate()
            repeater.postDelayed(this, REPEAT_INTERVAL_MS)
        }
    }

    private val gap get() = ink.dp(6f)

    override fun onSizeChanged(w: Int, h: Int, oldw: Int, oldh: Int) {
        super.onSizeChanged(w, h, oldw, oldh)
        layout()
    }

    private fun layout() {
        body.set(ink.dp(10f), headerHeight, width - ink.dp(10f), height - ink.dp(8f))
        val columnWidth = (body.width() + gap) / 4
        val rowHeight = (body.height() + gap) / 4
        pad.set(body.left, body.top, body.left + columnWidth * 3 - gap, body.top + rowHeight * 3 - gap)
        val halfWidth = pad.width() * 0.19f
        val halfHeight = minOf(pad.height() * 0.15f, ink.dp(26f))
        select.set(pad.centerX() - halfWidth, pad.centerY() - halfHeight, pad.centerX() + halfWidth, pad.centerY() + halfHeight)
    }

    /** 方向盘以外的格子在哪：右边一列是 0～2 行，最下一排是 0～3 列。 */
    private fun cellOf(tile: Tile, out: RectF): Boolean {
        val columnWidth = (body.width() + gap) / 4
        val rowHeight = (body.height() + gap) / 4
        val (column, row) = when (tile) {
            Tile.DELETE -> 3 to 0
            Tile.COPY -> 3 to 1
            Tile.CUT -> 3 to 2
            Tile.START -> 0 to 3
            Tile.SELECT_ALL -> 1 to 3
            Tile.END -> 2 to 3
            Tile.PASTE -> 3 to 3
            else -> return false
        }
        val left = body.left + columnWidth * column
        val top = body.top + rowHeight * row
        out.set(left, top, left + columnWidth - gap, top + rowHeight - gap)
        return true
    }

    private fun tileAt(x: Float, y: Float): Tile? {
        if (y < headerHeight) return null
        if (select.contains(x, y)) return Tile.SELECT
        if (pad.contains(x, y)) {
            // 按离中心的方向分四块，横竖按方向盘的宽高折算，长方形的盘四块一样好按
            val dx = (x - pad.centerX()) / pad.width()
            val dy = (y - pad.centerY()) / pad.height()
            return when {
                abs(dx) > abs(dy) -> if (dx < 0) Tile.LEFT else Tile.RIGHT
                else -> if (dy < 0) Tile.UP else Tile.DOWN
            }
        }
        return Tile.entries.firstOrNull { cellOf(it, cell) && cell.contains(x, y) }
    }

    private fun enabled(tile: Tile) = when (tile) {
        Tile.COPY, Tile.CUT -> actions.hasSelection
        else -> true
    }

    override fun onDraw(canvas: Canvas) {
        drawHeader(canvas, tabs)
        drawTile(canvas, pad, palette.surface)
        val arrowX = pad.width() * 0.33f
        val arrowY = pad.height() * 0.32f
        drawArrow(canvas, Tile.UP, pad.centerX(), pad.centerY() - arrowY)
        drawArrow(canvas, Tile.DOWN, pad.centerX(), pad.centerY() + arrowY)
        drawArrow(canvas, Tile.LEFT, pad.centerX() - arrowX, pad.centerY())
        drawArrow(canvas, Tile.RIGHT, pad.centerX() + arrowX, pad.centerY())
        drawSelect(canvas)
        Tile.entries.forEach { tile ->
            if (!cellOf(tile, cell)) return@forEach
            drawTile(canvas, cell, if (pressed == tile && enabled(tile)) palette.accent else palette.functionalKey)
            val content = if (enabled(tile)) palette.text else palette.faint
            val icon = tile.icon ?: return@forEach
            if (tile.label.isEmpty()) {
                ink.icon(canvas, icon, cell.centerX(), cell.centerY(), 26f, content)
                return@forEach
            }
            val labelWidth = ink.measure(tile.label, 14f)
            val iconSize = ink.dp(22f)
            val spacing = ink.dp(6f)
            val total = iconSize + spacing + labelWidth
            if (total > cell.width() - ink.dp(8f)) {
                ink.icon(canvas, icon, cell.centerX(), cell.centerY() - ink.dp(10f), 22f, content)
                ink.text(canvas, tile.label, 12f, content, cell.centerX(), cell.centerY() + ink.dp(14f), maxWidth = cell.width() - ink.dp(4f))
            } else {
                val left = cell.centerX() - total / 2
                ink.icon(canvas, icon, left + iconSize / 2, cell.centerY(), 22f, content)
                ink.text(canvas, tile.label, 14f, content, left + iconSize + spacing + labelWidth / 2, cell.centerY())
            }
        }
    }

    /** 一格键：与按键同样的底影、同样的圆角。 */
    private fun drawTile(canvas: Canvas, rect: RectF, color: Int) {
        val radius = palette.keyRadius ?: 8f
        rect.offset(0f, ink.density)
        ink.round(canvas, rect, radius, palette.keyShadow)
        rect.offset(0f, -ink.density)
        ink.round(canvas, rect, radius, color)
    }

    private fun drawArrow(canvas: Canvas, tile: Tile, cx: Float, cy: Float) {
        if (pressed == tile) {
            ink.fill.color = palette.accent
            canvas.drawCircle(cx, cy, minOf(ink.dp(26f), pad.height() * 0.14f), ink.fill)
        }
        ink.icon(canvas, tile.icon ?: return, cx, cy, 30f, if (selecting) palette.brand else palette.text)
    }

    /** 中间的「开始选择」：选着时填品牌色、字换成「取消选择」。 */
    private fun drawSelect(canvas: Canvas) {
        val radius = ink.dp(8f)
        when {
            selecting -> ink.round(canvas, select, 8f, palette.brand)
            pressed == Tile.SELECT -> ink.round(canvas, select, 8f, palette.accent)
        }
        if (!selecting) {
            border.color = palette.gloss
            border.strokeWidth = ink.dp(1f)
            canvas.drawRoundRect(select, radius, radius, border)
        }
        val label = if (selecting) "取消选择" else "开始选择"
        ink.text(canvas, label, 15f, if (selecting) palette.onBrand else palette.text, select.centerX(), select.centerY(), maxWidth = select.width() - ink.dp(8f))
    }

    override fun onTap(x: Float, y: Float) {
        tileAt(x, y)?.let(::perform)
    }

    private fun perform(tile: Tile) {
        if (!enabled(tile)) return
        when (tile) {
            Tile.UP -> actions.moveCursor(CursorMove.UP, selecting)
            Tile.DOWN -> actions.moveCursor(CursorMove.DOWN, selecting)
            Tile.LEFT -> actions.moveCursor(CursorMove.LEFT, selecting)
            Tile.RIGHT -> actions.moveCursor(CursorMove.RIGHT, selecting)
            Tile.START -> actions.moveCursor(CursorMove.START, selecting)
            Tile.END -> actions.moveCursor(CursorMove.END, selecting)
            Tile.SELECT -> selecting = !selecting
            Tile.SELECT_ALL -> actions.editText(android.R.id.selectAll)
            Tile.DELETE -> {
                selecting = false
                actions.deleteBackward()
            }
            Tile.COPY -> {
                selecting = false
                actions.editText(android.R.id.copy)
            }
            Tile.CUT -> {
                selecting = false
                actions.editText(android.R.id.cut)
            }
            Tile.PASTE -> {
                selecting = false
                actions.editText(android.R.id.paste)
            }
        }
    }

    /** 按住方向键或删除：先做一下，之后隔一会儿接着做，松手停。 */
    override fun onHold(x: Float, y: Float, rawX: Float) {
        val tile = tileAt(x, y)?.takeIf { it.repeats && it == pressed } ?: return
        repeating = tile
        repeat.run()
    }

    @SuppressLint("ClickableViewAccessibility")
    override fun onTouchEvent(event: MotionEvent): Boolean {
        when (event.actionMasked) {
            MotionEvent.ACTION_DOWN -> pressed = tileAt(event.x, event.y)
            MotionEvent.ACTION_MOVE -> if (tileAt(event.x, event.y) != pressed) {
                pressed = null
                stopRepeat()
            }
        }
        val handled = super.onTouchEvent(event)
        if (event.actionMasked == MotionEvent.ACTION_UP || event.actionMasked == MotionEvent.ACTION_CANCEL) {
            pressed = null
            stopRepeat()
        }
        invalidate()
        return handled
    }

    override fun onDetachedFromWindow() {
        super.onDetachedFromWindow()
        stopRepeat()
    }

    private fun stopRepeat() {
        repeating = null
        repeater.removeCallbacks(repeat)
    }

    private companion object {
        /** 连发的间隔，与键盘上按住删除一样。 */
        const val REPEAT_INTERVAL_MS = 50L
    }
}
