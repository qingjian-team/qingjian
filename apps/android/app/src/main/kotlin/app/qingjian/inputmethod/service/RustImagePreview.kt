//! 自绘键盘上的图片预览叠层：大图加「返回 / 保存相册 / 发送」一排按钮。

package app.qingjian.inputmethod.service

import android.content.Context
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.view.Gravity
import android.view.View
import android.view.ViewGroup
import android.widget.ImageView
import android.widget.LinearLayout
import android.widget.TextView
import app.qingjian.inputmethod.theme.Palette

internal class RustImagePreview(
    context: Context,
    palette: Palette,
    onSave: (String) -> Unit,
    onSend: (String) -> Unit,
) {
    private val image: ImageView
    val view: LinearLayout
    private var bitmap: Bitmap? = null
    private var path: String? = null

    val visible: Boolean get() = view.visibility == View.VISIBLE

    init {
        val density = context.resources.displayMetrics.density
        image = ImageView(context).apply {
            scaleType = ImageView.ScaleType.FIT_CENTER
            val pad = (12f * density).toInt()
            setPadding(pad, pad, pad, pad)
            setOnClickListener { hide() }
        }
        fun button(label: String, textColor: Int, onClick: () -> Unit): TextView =
            TextView(context).apply {
                text = label
                textSize = 15f
                setTextColor(textColor)
                gravity = Gravity.CENTER
                setOnClickListener { onClick() }
            }
        fun weight() = LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.MATCH_PARENT, 1f)
        val bar = LinearLayout(context).apply {
            orientation = LinearLayout.HORIZONTAL
            setBackgroundColor(palette.surface)
            addView(button("返回", palette.text) { hide() }, weight())
            addView(button("保存相册", palette.text) { path?.let(onSave) }, weight())
            addView(
                button("发送", palette.brand) {
                    val shown = path
                    hide()
                    if (shown != null) onSend(shown)
                },
                weight(),
            )
        }
        view = LinearLayout(context).apply {
            orientation = LinearLayout.VERTICAL
            setBackgroundColor(palette.board)
            isClickable = true
            isFocusable = false
            visibility = View.GONE
            addView(image, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, 0, 1f))
            addView(bar, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, (48f * density).toInt()))
        }
    }

    /** 按长边不超过 1080 降采样解码后显示；解不出来就不开。 */
    fun show(path: String) {
        val bounds = BitmapFactory.Options().apply { inJustDecodeBounds = true }
        BitmapFactory.decodeFile(path, bounds)
        if (bounds.outWidth <= 0 || bounds.outHeight <= 0) return
        var sample = 1
        while (maxOf(bounds.outWidth, bounds.outHeight) / (sample * 2) >= 1080) sample *= 2
        val decoded = BitmapFactory.decodeFile(path, BitmapFactory.Options().apply { inSampleSize = sample }) ?: return
        bitmap?.recycle()
        bitmap = decoded
        this.path = path
        image.setImageBitmap(decoded)
        view.visibility = View.VISIBLE
    }

    /** 收起并释放位图；返回收起前是否开着。 */
    fun hide(): Boolean {
        val wasVisible = visible
        view.visibility = View.GONE
        image.setImageDrawable(null)
        bitmap?.recycle()
        bitmap = null
        path = null
        return wasVisible
    }
}
