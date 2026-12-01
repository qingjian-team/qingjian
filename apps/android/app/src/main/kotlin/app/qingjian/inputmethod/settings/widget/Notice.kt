package app.qingjian.inputmethod.settings.widget

import android.app.Activity
import android.view.Gravity
import android.view.ViewGroup
import android.view.ViewGroup.LayoutParams.WRAP_CONTENT
import android.widget.FrameLayout
import android.widget.LinearLayout
import app.qingjian.inputmethod.panel.base.PanelIcons.Icon

/**
 * 提示条：放在屏幕中间（底部会被键盘挡住，也不和选项单抢位置），与卡片同一种材质。
 * 成功是竹青勾、失败是红叉，画在文字上方；普通提示只有一行字。失败停得久些。不接触摸，不挡操作。
 */
object Notice {
    enum class Kind { PLAIN, OK, FAIL }

    fun show(activity: Activity, ui: SettingsWidgets, message: String, kind: Kind = Kind.PLAIN) {
        if (activity.isDestroyed) return
        val colors = ui.colors
        val decor = activity.findViewById<ViewGroup>(android.R.id.content)
        decor.findViewWithTag<FrameLayout>(TAG)?.let(decor::removeView)
        val card = LinearLayout(activity).apply {
            orientation = LinearLayout.VERTICAL
            gravity = Gravity.CENTER_HORIZONTAL
            background = ui.rounded(colors.sheet, 22f)
            elevation = ui.dp(10).toFloat()
            val vertical = if (kind == Kind.PLAIN) 14 else 18
            setPadding(ui.dp(22), ui.dp(vertical), ui.dp(22), ui.dp(vertical))
            if (kind != Kind.PLAIN) {
                val color = if (kind == Kind.OK) colors.brand else colors.danger
                addView(ui.icon(if (kind == Kind.OK) Icon.CHECK else Icon.CLEAR, color, 30f).apply {
                    (layoutParams as LinearLayout.LayoutParams).bottomMargin = ui.dp(8)
                })
            }
            // 卡片宽度跟着内容走，文字要给定最大宽度，不然会只按图标量宽、挤成一个字
            val side = ui.dp(SIDE_DP) + ui.dp(22) * 2
            addView(ui.text(message, 15f, colors.text).apply {
                gravity = Gravity.CENTER
                setLineSpacing(0f, 1.25f)
                maxWidth = activity.resources.displayMetrics.widthPixels - side
            }, LinearLayout.LayoutParams(WRAP_CONTENT, WRAP_CONTENT))
        }
        val layer = FrameLayout(activity).apply {
            tag = TAG
            isClickable = false
            isFocusable = false
            val side = ui.dp(SIDE_DP / 2)
            addView(card, FrameLayout.LayoutParams(WRAP_CONTENT, WRAP_CONTENT, Gravity.CENTER).apply { setMargins(side, 0, side, 0) })
        }
        decor.addView(layer, ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT)
        card.alpha = 0f
        card.scaleX = 0.92f
        card.scaleY = 0.92f
        card.animate().alpha(1f).scaleX(1f).scaleY(1f).setDuration(FADE_MS).start()
        card.postDelayed({
            card.animate().alpha(0f).setDuration(FADE_MS).withEndAction { decor.removeView(layer) }.start()
        }, if (kind == Kind.FAIL) FAIL_MS else SHOW_MS)
    }

    private const val TAG = "qingjian-notice"
    private const val SIDE_DP = 96
    private const val FADE_MS = 160L
    private const val SHOW_MS = 1800L
    private const val FAIL_MS = 3200L
}
