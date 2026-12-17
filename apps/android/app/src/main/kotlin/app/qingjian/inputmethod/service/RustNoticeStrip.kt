//! 自绘键盘工具栏位置上的一句提示：点一下或五秒后收起，显示时盖住验证码胶囊。

package app.qingjian.inputmethod.service

import android.content.Context
import android.os.Handler
import android.os.Looper
import android.view.Gravity
import android.view.View
import android.widget.TextView
import app.qingjian.inputmethod.theme.Palette

internal class RustNoticeStrip(
    context: Context,
    palette: Palette,
    private val onShown: () -> Unit,
    private val onHidden: () -> Unit,
) {
    val view: TextView = TextView(context).apply {
        setBackgroundColor(palette.surface)
        setTextColor(palette.brand)
        textSize = 14f
        gravity = Gravity.CENTER
        val pad = (12f * resources.displayMetrics.density).toInt()
        setPadding(pad, 0, pad, 0)
        visibility = View.GONE
    }

    private val handler = Handler(Looper.getMainLooper())
    private val clear = Runnable { hide() }

    /** 显示 [message]；点它先收起，再跑 [onClick]。 */
    fun show(message: String, onClick: (() -> Unit)? = null) {
        handler.removeCallbacks(clear)
        view.text = message
        view.setOnClickListener {
            hide()
            onClick?.invoke()
        }
        view.visibility = View.VISIBLE
        onShown()
        handler.postDelayed(clear, SHOW_MS)
    }

    fun hide() {
        handler.removeCallbacks(clear)
        if (view.visibility != View.GONE) {
            view.visibility = View.GONE
            view.setOnClickListener(null)
            onHidden()
        }
    }

    /** 键盘重建或销毁时停掉还没到点的自动收起。 */
    fun release() = handler.removeCallbacks(clear)

    private companion object {
        const val SHOW_MS = 5000L
    }
}
