package app.qingjian.inputmethod.settings.widget

import android.annotation.SuppressLint
import android.content.Context
import android.view.Gravity
import android.view.View
import android.view.ViewGroup.LayoutParams.MATCH_PARENT
import android.view.ViewGroup.LayoutParams.WRAP_CONTENT
import android.widget.FrameLayout
import android.widget.LinearLayout
import app.qingjian.inputmethod.panel.base.PanelIcons.Icon

/**
 * 「可下载的」一行：名字、说明、「作者 · 大小 · 许可」三行字，下着时下面一条细进度条；右边是药丸按钮、一段灰字（百分比、排队中）或「✓ 已装好」。
 * 下载进度隔一会儿就变，用 [bind] 原地改，不重建整页（重建会打断滚动）。
 */
@SuppressLint("ViewConstructor")
class DownloadRow(context: Context, private val ui: SettingsWidgets) : LinearLayout(context) {
    /** 右边那一块现在是什么。 */
    sealed interface Trailing {
        class Pill(val label: String) : Trailing

        class Value(val text: String) : Trailing

        class Done(val label: String) : Trailing
    }

    private val name = ui.text("", 16f, ui.colors.text)
    private val note = ui.text("", 13f, ui.colors.secondary).apply { setLineSpacing(0f, 1.2f) }
    private val meta = ui.text("", 12f, ui.colors.faint)
    private val track = FrameLayout(context).apply { background = ui.rounded(ui.colors.fill, 2f) }
    private val bar = View(context).apply { background = ui.rounded(ui.colors.brand, 2f) }
    private val pill = ui.text("", 14f, ui.colors.brand, bold = true).apply {
        gravity = Gravity.CENTER
        background = ui.rounded(ui.colors.brandSoft, 18f)
        setPadding(ui.dp(16), 0, ui.dp(16), 0)
    }
    private val value = ui.text("", 14f, ui.colors.secondary).apply { gravity = Gravity.END }
    private val check = ui.icon(Icon.CHECK, ui.colors.brand, 16f)
    private val done = LinearLayout(context).apply {
        orientation = HORIZONTAL
        gravity = Gravity.CENTER_VERTICAL
        addView(check, LayoutParams(ui.dp(18), ui.dp(18)).apply { marginEnd = ui.dp(4) })
    }
    private val doneLabel = ui.text("", 14f, ui.colors.secondary).also(done::addView)

    /** 点右边的药丸。 */
    var onAction: (() -> Unit)? = null

    /** 点这一行别处（装好的删掉、下着的取消）；为 `null` 时这一行不响应。 */
    var onRow: (() -> Unit)? = null
        set(value) {
            field = value
            isClickable = value != null
            background = if (value != null) ui.pressable() else null
        }

    init {
        orientation = HORIZONTAL
        gravity = Gravity.CENTER_VERTICAL
        setPadding(ui.dp(16), ui.dp(12), ui.dp(16), ui.dp(12))
        track.addView(bar, FrameLayout.LayoutParams(0, MATCH_PARENT))
        val texts = LinearLayout(context).apply {
            orientation = VERTICAL
            addView(name)
            addView(note, LayoutParams(MATCH_PARENT, WRAP_CONTENT).apply { topMargin = ui.dp(3) })
            addView(meta, LayoutParams(MATCH_PARENT, WRAP_CONTENT).apply { topMargin = ui.dp(3) })
            addView(track, LayoutParams(MATCH_PARENT, ui.dp(4)).apply { topMargin = ui.dp(8) })
        }
        addView(texts, LayoutParams(0, WRAP_CONTENT, 1f).apply { marginEnd = ui.dp(12) })
        addView(pill, LayoutParams(WRAP_CONTENT, ui.dp(36)))
        addView(value, LayoutParams(ui.dp(64), WRAP_CONTENT))
        addView(done, LayoutParams(WRAP_CONTENT, WRAP_CONTENT))
        pill.setOnClickListener { onAction?.invoke() }
        setOnClickListener { onRow?.invoke() }
    }

    /** [progress] 是 0～1，为 `null` 时不显示进度条；[failed] 时说明那行用危险色（写的是失败原因）。 */
    fun bind(title: String, description: String, details: String, progress: Float?, trailing: Trailing, failed: Boolean = false) {
        name.text = title
        note.text = description
        note.visibility = if (description.isEmpty()) GONE else VISIBLE
        note.setTextColor(if (failed) ui.colors.danger else ui.colors.secondary)
        meta.text = details
        track.visibility = if (progress == null) GONE else VISIBLE
        if (progress != null) {
            track.post {
                bar.layoutParams = bar.layoutParams.apply { width = (track.width * progress.coerceIn(0f, 1f)).toInt() }
            }
        }
        pill.visibility = GONE
        value.visibility = GONE
        done.visibility = GONE
        when (trailing) {
            is Trailing.Pill -> {
                pill.text = trailing.label
                pill.visibility = VISIBLE
            }
            is Trailing.Value -> {
                value.text = trailing.text
                value.visibility = VISIBLE
            }
            is Trailing.Done -> {
                doneLabel.text = trailing.label
                done.visibility = VISIBLE
            }
        }
    }
}
