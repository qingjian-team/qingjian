package app.qingjian.inputmethod.settings.widget

import android.app.Activity
import android.os.Build
import android.view.Gravity
import android.view.KeyEvent
import android.view.View
import android.view.ViewGroup
import android.view.ViewGroup.LayoutParams.MATCH_PARENT
import android.view.ViewGroup.LayoutParams.WRAP_CONTENT
import android.view.WindowInsets
import android.view.animation.PathInterpolator
import android.widget.FrameLayout
import android.widget.LinearLayout
import android.widget.ScrollView
import android.window.OnBackInvokedCallback
import android.window.OnBackInvokedDispatcher
import app.qingjian.inputmethod.R
import app.qingjian.inputmethod.panel.base.PanelIcons.Icon

/**
 * 底部浮起的选项单：盖在整个窗口上（压暗的底点了就收起），卡片离屏幕边留一圈、大圆角。
 * 单选点一项就收起；多选点「完成」才交出结果。返回键 / 返回手势先收起选项单。
 */
class Sheet private constructor(private val activity: Activity, private val ui: SettingsWidgets) {
    private val colors get() = ui.colors
    private val root = FrameLayout(activity)
    private val card = LinearLayout(activity)
    private var backCallback: Any? = null
    private var closing = false

    private fun show(title: String, note: String?, body: View, buttons: View) {
        root.apply {
            setBackgroundColor(colors.scrim)
            isFocusableInTouchMode = true
            setOnClickListener { close() }
            setOnKeyListener { _, code, event ->
                if (code == KeyEvent.KEYCODE_BACK && event.action == KeyEvent.ACTION_UP) close()
                code == KeyEvent.KEYCODE_BACK
            }
        }
        card.apply {
            orientation = LinearLayout.VERTICAL
            background = ui.rounded(colors.sheet, RADIUS)
            elevation = ui.dp(12).toFloat()
            isClickable = true
            setPadding(ui.dp(12), ui.dp(20), ui.dp(12), ui.dp(12))
            addView(ui.text(title, 18f, colors.text, bold = true).apply { gravity = Gravity.CENTER })
            note?.let {
                addView(ui.text(it, 13f, colors.secondary).apply {
                    gravity = Gravity.CENTER
                    setLineSpacing(0f, 1.2f)
                    setPadding(ui.dp(16), ui.dp(6), ui.dp(16), 0)
                })
            }
            addView(body, LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT).apply { topMargin = ui.dp(12) })
            addView(buttons, LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT).apply { topMargin = ui.dp(8) })
        }
        val margin = ui.dp(10)
        root.addView(card, FrameLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT, Gravity.BOTTOM).apply {
            setMargins(margin, 0, margin, ui.dp(BOTTOM_GAP_DP))
        })
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
            root.setOnApplyWindowInsetsListener { _, insets ->
                val bars = insets.getInsets(WindowInsets.Type.systemBars())
                (card.layoutParams as FrameLayout.LayoutParams).bottomMargin = bars.bottom + ui.dp(BOTTOM_GAP_DP)
                card.requestLayout()
                insets
            }
        }
        (activity.window.decorView as ViewGroup).addView(root, MATCH_PARENT, MATCH_PARENT)
        root.requestApplyInsets()
        root.requestFocus()
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            val callback = OnBackInvokedCallback { close() }
            activity.onBackInvokedDispatcher.registerOnBackInvokedCallback(OnBackInvokedDispatcher.PRIORITY_OVERLAY, callback)
            backCallback = callback
        }
        root.alpha = 0f
        root.animate().alpha(1f).setDuration(FADE_MS).start()
        card.post {
            card.translationY = card.height.toFloat() / 2
            card.animate().translationY(0f).setDuration(SLIDE_MS).setInterpolator(EASE).start()
        }
    }

    fun close() {
        if (closing) return
        closing = true
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            (backCallback as? OnBackInvokedCallback)?.let(activity.onBackInvokedDispatcher::unregisterOnBackInvokedCallback)
        }
        card.animate().translationY(card.height.toFloat() / 3).setDuration(FADE_MS).start()
        root.animate().alpha(0f).setDuration(FADE_MS).withEndAction {
            (root.parent as? ViewGroup)?.removeView(root)
        }.start()
    }

    /** 选项单里的一行：整行可按，按下变底色，右边放 [trailing]。 */
    private fun item(label: String, color: Int, bold: Boolean, trailing: View?, onClick: () -> Unit) = LinearLayout(activity).apply {
        orientation = LinearLayout.HORIZONTAL
        gravity = Gravity.CENTER_VERTICAL
        minimumHeight = ui.dp(54)
        setPadding(ui.dp(16), 0, ui.dp(16), 0)
        background = ui.pressable(16f, colors.sheet)
        setOnClickListener { onClick() }
        addView(ui.text(label, 16f, color, bold), LinearLayout.LayoutParams(0, WRAP_CONTENT, 1f))
        trailing?.let(::addView)
    }

    /** 选项多时只占屏幕一半多一点，里面滚。 */
    private fun list(rows: List<View>): View {
        val column = LinearLayout(activity).apply {
            orientation = LinearLayout.VERTICAL
            rows.forEach(::addView)
        }
        val limit = (activity.resources.displayMetrics.heightPixels * 0.55f).toInt()
        return object : ScrollView(activity) {
            override fun onMeasure(widthMeasureSpec: Int, heightMeasureSpec: Int) =
                super.onMeasure(widthMeasureSpec, MeasureSpec.makeMeasureSpec(limit, MeasureSpec.AT_MOST))
        }.apply {
            isVerticalScrollBarEnabled = false
            overScrollMode = View.OVER_SCROLL_NEVER
            addView(column)
        }
    }

    private fun pill(label: String, background: Int, color: Int, onClick: () -> Unit) = ui.text(label, 16f, color, bold = true).apply {
        gravity = Gravity.CENTER
        this.background = ui.rounded(background, 25f)
        foreground = ui.pressable(25f, android.graphics.Color.TRANSPARENT)
        setOnClickListener { onClick() }
    }

    private fun buttons(vararg pills: View) = LinearLayout(activity).apply {
        orientation = LinearLayout.HORIZONTAL
        pills.forEachIndexed { index, pill ->
            addView(pill, LinearLayout.LayoutParams(0, ui.dp(50), 1f).apply { if (index > 0) marginStart = ui.dp(8) })
        }
    }

    private fun cancel() = pill(activity.getString(android.R.string.cancel), colors.field, colors.text) { close() }

    /** 多选的圆圈：选中实心竹青带勾，没选是一圈灰线。 */
    private fun checkCircle(on: Boolean) = (if (on) ui.icon(Icon.CHECK, colors.onBrand, 14f) else View(activity)).apply {
        background = ui.rounded(if (on) colors.brand else android.graphics.Color.TRANSPARENT, 11f).apply {
            if (!on) setStroke(ui.dp(1) * 3 / 2, ui.colors.faint)
        }
        layoutParams = LinearLayout.LayoutParams(ui.dp(22), ui.dp(22))
    }

    companion object {
        private const val RADIUS = 30f
        private const val BOTTOM_GAP_DP = 12
        private const val FADE_MS = 180L
        private const val SLIDE_MS = 250L
        private val EASE = PathInterpolator(0.2f, 0.9f, 0.3f, 1f)

        /** 单选：当前项竹青字带勾，点一项交出下标并收起。 */
        fun pick(activity: Activity, ui: SettingsWidgets, title: String, note: String?, options: List<String>, selected: Int, onPick: (Int) -> Unit) {
            val sheet = Sheet(activity, ui)
            val rows = options.mapIndexed { index, label ->
                val on = index == selected
                sheet.item(label, if (on) ui.colors.brand else ui.colors.text, on, if (on) ui.icon(Icon.CHECK, ui.colors.brand, 20f) else null) {
                    sheet.close()
                    if (!on) onPick(index)
                }
            }
            sheet.show(title, note, sheet.list(rows), sheet.buttons(sheet.cancel()))
        }

        /** 多选：点行切换勾选，「完成」交出结果。 */
        fun checks(activity: Activity, ui: SettingsWidgets, title: String, note: String?, options: List<String>, checked: BooleanArray, onDone: (BooleanArray) -> Unit) {
            val sheet = Sheet(activity, ui)
            val picked = checked.copyOf()
            val rows = options.mapIndexed { index, label ->
                val holder = FrameLayout(activity).apply { addView(sheet.checkCircle(picked[index])) }
                sheet.item(label, ui.colors.text, false, holder) {
                    picked[index] = !picked[index]
                    holder.removeAllViews()
                    holder.addView(sheet.checkCircle(picked[index]))
                }
            }
            val done = sheet.pill(activity.getString(R.string.sheet_done), ui.colors.brand, ui.colors.onBrand) {
                sheet.close()
                onDone(picked)
            }
            sheet.show(title, note, sheet.list(rows), sheet.buttons(sheet.cancel(), done))
        }
    }
}
