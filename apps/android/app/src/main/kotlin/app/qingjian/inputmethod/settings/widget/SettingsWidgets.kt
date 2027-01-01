package app.qingjian.inputmethod.settings.widget

import android.app.Activity
import android.content.Context
import android.content.res.ColorStateList
import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.Typeface
import android.graphics.drawable.ColorDrawable
import android.graphics.drawable.Drawable
import android.graphics.drawable.GradientDrawable
import android.graphics.drawable.LayerDrawable
import android.graphics.drawable.RippleDrawable
import android.text.InputType
import android.util.TypedValue
import android.view.Gravity
import android.view.View
import android.view.ViewGroup.LayoutParams.MATCH_PARENT
import android.view.ViewGroup.LayoutParams.WRAP_CONTENT
import android.widget.FrameLayout
import android.widget.LinearLayout
import android.widget.TextView
import app.qingjian.inputmethod.panel.base.PanelIcons
import app.qingjian.inputmethod.panel.base.PanelIcons.Icon
import app.qingjian.inputmethod.theme.AppColors

/**
 * App 页面的积木（「素笺」）：分组卡片（上面一行灰色小标题、下面一行灰色脚注）、设置入口行、开关、分段选择、滑杆、单选。
 * 页面一般由若干 [group] 排成一列；颜色按 [AppColors] 染。
 */
class SettingsWidgets(private val context: Context, val colors: AppColors) {
    private val density = context.resources.displayMetrics.density

    fun dp(value: Int) = (value * density).toInt()

    fun text(value: String, sp: Float, color: Int, bold: Boolean = false) = TextView(context).apply {
        text = value
        setTextSize(TypedValue.COMPLEX_UNIT_SP, sp)
        setTextColor(color)
        if (bold) typeface = Typeface.create(Typeface.DEFAULT, Typeface.BOLD)
        includeFontPadding = false
    }

    fun rounded(color: Int, radiusDp: Float) = GradientDrawable().apply {
        setColor(color)
        cornerRadius = radiusDp * density
    }

    /** 按下时整行变底色（水波纹用 [AppColors.press]），按 [radiusDp] 的圆角裁；[base] 是平时的底色。 */
    fun pressable(radiusDp: Float = 0f, base: Int = colors.surface) = RippleDrawable(
        ColorStateList.valueOf(colors.press),
        null,
        if (radiusDp > 0f) rounded(base, radiusDp) else ColorDrawable(base),
    )

    fun card(vararg children: View) = LinearLayout(context).apply {
        tag = CARD
        orientation = LinearLayout.VERTICAL
        background = rounded(colors.surface, CARD_RADIUS)
        clipToOutline = true
        children.forEach(::addView)
    }

    /**
     * 一组设置：灰色小标题、白色卡片（行与行之间自动加细线）、灰色脚注，标题与脚注都可省。
     * 带图标块的入口行（[entry]）之间的细线从文字那里起，其余从卡片边起。
     */
    fun group(title: String?, rows: List<View>, footer: String? = null) = LinearLayout(context).apply {
        orientation = LinearLayout.VERTICAL
        setPadding(0, 0, 0, dp(GROUP_GAP_DP))
        title?.let { addView(label(it)) }
        val card = card()
        rows.forEachIndexed { index, row ->
            if (index > 0) card.addView(divider(if (row.tag == ICON_ROW) ICON_ROW_INSET_DP else 16))
            card.addView(row)
        }
        addView(card)
        footer?.let { addView(footnote(it)) }
    }

    fun group(title: Int?, vararg rows: View, footer: Int? = null) =
        group(title?.let(context::getString), rows.toList(), footer?.let(context::getString))

    /** 页面开头、大标题下面的一段说明（游戏键盘这类要先讲清是什么的页）。 */
    fun intro(value: Int) = text(context.getString(value), 14f, colors.secondary).apply {
        setLineSpacing(0f, 1.35f)
        setPadding(dp(8), 0, dp(8), dp(20))
    }

    /** 卡片上方的灰色小标题。 */
    fun label(value: String) = text(value, 14f, colors.secondary).apply {
        setPadding(dp(16), 0, dp(16), dp(8))
    }

    /** 不带卡片的小标题（外观页主题列表上方）。 */
    fun sectionTitle(title: Int) = label(context.getString(title))

    /** 卡片下方的灰色脚注。 */
    fun footnote(value: String) = text(value, 13f, colors.secondary).apply {
        setPadding(dp(16), dp(7), dp(16), 0)
        setLineSpacing(0f, 1.25f)
    }

    fun divider(insetDp: Int = 16) = View(context).apply {
        setBackgroundColor(colors.divider)
        layoutParams = LinearLayout.LayoutParams(MATCH_PARENT, maxOf(1, dp(1) / 2)).apply {
            marginStart = dp(insetDp)
            marginEnd = dp(insetDp.coerceAtMost(16))
        }
    }

    /** 线条图标（与键盘工具栏同一套）。 */
    fun icon(icon: Icon, color: Int, sizeDp: Float) = object : View(context) {
        private val paint = Paint(Paint.ANTI_ALIAS_FLAG).apply { this.color = color }

        override fun onDraw(canvas: Canvas) = PanelIcons.draw(canvas, icon, width / 2f, height / 2f, sizeDp * density, paint)
    }.apply { layoutParams = LinearLayout.LayoutParams(dp(sizeDp.toInt()), dp(sizeDp.toInt())) }

    /** 圆角色块里一个白色线条图标，块的颜色是 [tint]。 */
    fun tile(icon: Icon, sizeDp: Int, tint: Int = colors.tile) = FrameLayout(context).apply {
        background = rounded(tint, sizeDp * 0.3f)
        val inner = (sizeDp * 0.6f).toInt()
        addView(icon(icon, 0xFFFFFFFF.toInt(), inner.toFloat()), FrameLayout.LayoutParams(dp(inner), dp(inner), Gravity.CENTER))
        layoutParams = LinearLayout.LayoutParams(dp(sizeDp), dp(sizeDp))
    }

    /** 设置入口行：彩色小图标块、标题、右边灰字（当前值，可空）、›。 */
    fun entry(icon: Icon, title: String, value: String?, tint: Int = colors.tile, onClick: () -> Unit) = LinearLayout(context).apply {
        tag = ICON_ROW
        orientation = LinearLayout.HORIZONTAL
        gravity = Gravity.CENTER_VERTICAL
        minimumHeight = dp(ENTRY_HEIGHT_DP)
        setPadding(dp(16), dp(8), dp(12), dp(8))
        background = pressable()
        setOnClickListener { onClick() }
        addView(tile(icon, 30, tint))
        addView(text(title, 16f, colors.text).apply { setPadding(dp(14), 0, dp(8), 0) }, LinearLayout.LayoutParams(0, WRAP_CONTENT, 1f))
        value?.let {
            addView(valueText(it).apply {
                maxLines = 1
                ellipsize = android.text.TextUtils.TruncateAt.END
                maxWidth = context.resources.displayMetrics.widthPixels * 2 / 5
            })
        }
        addView(chevron())
    }

    fun entry(icon: Icon, title: Int, value: String?, tint: Int = colors.tile, onClick: () -> Unit) =
        entry(icon, context.getString(title), value, tint, onClick)

    /** 不带图标块的跳转行：标题（[note] 写在下面一行）、右边灰字、›；[enabled] 为 false 时置灰不能点。 */
    fun link(title: Int, value: String?, note: Int? = null, enabled: Boolean = true, onClick: () -> Unit) = LinearLayout(context).apply {
        orientation = LinearLayout.HORIZONTAL
        gravity = Gravity.CENTER_VERTICAL
        minimumHeight = dp(ROW_HEIGHT_DP)
        setPadding(0, 0, dp(12), 0)
        alpha = if (enabled) 1f else DISABLED_ALPHA
        if (enabled) {
            background = pressable()
            setOnClickListener { onClick() }
        }
        addView(row(title, note).apply { setPadding(dp(16), dp(12), dp(8), dp(12)) }, LinearLayout.LayoutParams(0, WRAP_CONTENT, 1f))
        value?.let { addView(valueText(it)) }
        addView(chevron())
    }

    /** 固定顶栏的底：栏底色加一道细线，[bottomLine] 时线在下边，否则在上边。 */
    fun barBackground(bottomLine: Boolean, fill: Int = colors.bar): Drawable {
        val line = maxOf(1, dp(1) / 2)
        return LayerDrawable(arrayOf(ColorDrawable(fill), ColorDrawable(colors.divider))).apply {
            setLayerHeight(1, line)
            setLayerGravity(1, if (bottomLine) Gravity.BOTTOM else Gravity.TOP)
        }
    }

    /** 二级页的顶栏：左边返回，标题居中。 */
    fun topBar(title: String, onBack: () -> Unit) = FrameLayout(context).apply {
        minimumHeight = dp(BAR_HEIGHT_DP)
        addView(icon(Icon.BACK, colors.brand, 24f).apply {
            contentDescription = context.getString(android.R.string.cancel)
            background = RippleDrawable(ColorStateList.valueOf(colors.divider), null, null)
            setOnClickListener { onBack() }
        }, FrameLayout.LayoutParams(dp(48), dp(48), Gravity.START or Gravity.CENTER_VERTICAL))
        addView(barTitle(title), FrameLayout.LayoutParams(WRAP_CONTENT, WRAP_CONTENT, Gravity.CENTER))
    }

    private fun barTitle(title: String) = text(title, 17f, colors.text, bold = true)

    fun row(title: Int, note: Int?) = row(context.getString(title), note?.let(context::getString))

    fun row(title: String, note: String?) = LinearLayout(context).apply {
        orientation = LinearLayout.VERTICAL
        gravity = Gravity.CENTER_VERTICAL
        minimumHeight = dp(ROW_HEIGHT_DP)
        setPadding(dp(16), dp(12), dp(16), dp(12))
        addView(text(title, 16f, colors.text))
        note?.let { addView(text(it, 13f, colors.secondary).apply { setPadding(0, dp(4), 0, 0); setLineSpacing(0f, 1.2f) }) }
    }

    fun toggle(title: Int, note: Int?, checked: Boolean, enabled: Boolean = true, onChange: (Boolean) -> Unit) =
        toggle(context.getString(title), note?.let(context::getString), checked, null, enabled, onChange)

    /** 带开关的一行；[trailing] 放在开关左边（词库的「删除」）。[enabled] 为 false 时置灰且不响应点击。 */
    fun toggle(
        title: String,
        note: String?,
        checked: Boolean,
        trailing: View?,
        enabled: Boolean = true,
        onChange: (Boolean) -> Unit,
    ) =
        LinearLayout(context).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            alpha = if (enabled) 1f else DISABLED_ALPHA
            isEnabled = enabled
            if (enabled) background = pressable()
            val switch = switch(checked, onChange).apply {
                isEnabled = enabled
                isClickable = enabled
            }
            addView(row(title, note).apply { setPadding(dp(16), dp(12), dp(8), dp(12)) }, LinearLayout.LayoutParams(0, WRAP_CONTENT, 1f))
            trailing?.let(::addView)
            addView(switch, LinearLayout.LayoutParams(WRAP_CONTENT, WRAP_CONTENT).apply { marginEnd = dp(16) })
            if (enabled) setOnClickListener { switch.toggle() }
        }

    /** 带 − / 数值 / + 步进器的一行；[enabled] 为 false 时整行置灰、不能点。 */
    fun stepper(
        title: Int,
        note: Int?,
        value: Int,
        min: Int,
        max: Int,
        enabled: Boolean = true,
        onChange: (Int) -> Unit,
    ) = LinearLayout(context).apply {
        orientation = LinearLayout.HORIZONTAL
        gravity = Gravity.CENTER_VERTICAL
        alpha = if (enabled) 1f else DISABLED_ALPHA
        isEnabled = enabled
        addView(row(title, note).apply { setPadding(dp(16), dp(12), dp(8), dp(12)) }, LinearLayout.LayoutParams(0, WRAP_CONTENT, 1f))
        val canMinus = enabled && value > min
        val canPlus = enabled && value < max
        val stepButton = { symbol: String, active: Boolean, next: Int ->
            text(symbol, 16f, if (active) colors.text else colors.faint, bold = true).apply {
                gravity = Gravity.CENTER
                contentDescription = symbol
                isEnabled = active
                if (active) {
                    background = pressable(7f)
                    setOnClickListener { onChange(next) }
                }
            }
        }
        val control = LinearLayout(context).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            background = rounded(colors.fill, 9f)
            setPadding(dp(2), dp(2), dp(2), dp(2))
            addView(stepButton("−", canMinus, value - 1), LinearLayout.LayoutParams(dp(34), dp(28)))
            addView(
                text(value.toString(), 14f, colors.text, bold = true).apply { gravity = Gravity.CENTER },
                LinearLayout.LayoutParams(dp(28), dp(28)),
            )
            addView(stepButton("+", canPlus, value + 1), LinearLayout.LayoutParams(dp(34), dp(28)))
        }
        addView(control, LinearLayout.LayoutParams(WRAP_CONTENT, WRAP_CONTENT).apply { marginEnd = dp(16) })
    }

    private fun switch(checked: Boolean, onChange: (Boolean) -> Unit) = PillSwitch(context, colors.brand, colors.faint).apply {
        isChecked = checked
        this.onChange = onChange
    }

    /** 分段选择：胶囊形的槽里几个选项并排，选中的浮起一块（浅色白、深色亮一档的灰），没选的字淡一些。 */
    fun segmented(options: List<String>, selected: Int, onPick: (Int) -> Unit) = LinearLayout(context).apply {
        orientation = LinearLayout.HORIZONTAL
        background = rounded(colors.field, SEGMENT_HEIGHT_DP / 2f + 3)
        setPadding(dp(3), dp(3), dp(3), dp(3))
        options.forEachIndexed { index, option ->
            val on = index == selected
            addView(text(option, 13.5f, if (on) colors.text else colors.secondary, bold = on).apply {
                gravity = Gravity.CENTER
                if (on) {
                    background = rounded(if (colors.dark) 0xFF3A3D3A.toInt() else colors.surface, SEGMENT_HEIGHT_DP / 2f)
                    elevation = dp(1).toFloat()
                }
                isSelected = on
                setOnClickListener { if (!on) onPick(index) }
            }, LinearLayout.LayoutParams(0, dp(SEGMENT_HEIGHT_DP), 1f))
        }
    }

    /** 左边标题、右边分段选择的一行；选项多或字长时分段选择单独占满一行。 */
    fun segmentedRow(title: Int, options: List<String>, selected: Int, onPick: (Int) -> Unit): View {
        val wide = options.size > 4 || options.any { it.length > 3 }
        return if (wide) {
            LinearLayout(context).apply {
                orientation = LinearLayout.VERTICAL
                setPadding(dp(16), dp(12), dp(16), dp(12))
                addView(text(context.getString(title), 16f, colors.text))
                addView(segmented(options, selected, onPick), LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT).apply { topMargin = dp(10) })
            }
        } else {
            LinearLayout(context).apply {
                orientation = LinearLayout.HORIZONTAL
                gravity = Gravity.CENTER_VERTICAL
                minimumHeight = dp(ROW_HEIGHT_DP)
                setPadding(dp(16), dp(8), dp(16), dp(8))
                addView(text(context.getString(title), 16f, colors.text), LinearLayout.LayoutParams(0, WRAP_CONTENT, 1f))
                addView(segmented(options, selected, onPick), LinearLayout.LayoutParams(dp(SEGMENT_WIDTH_DP * options.size), WRAP_CONTENT))
            }
        }
    }

    /** 点开弹单选选项单的一行：左边标题，右边当前选的与一个 ›；[note] 写在选项单标题下面。 */
    fun picker(title: Int, value: String, options: List<String>, selected: Int, note: Int? = null, enabled: Boolean = true, onPick: (Int) -> Unit) =
        link(title, value, note, enabled) {
            Sheet.pick(context as Activity, this, context.getString(title), note?.let(context::getString), options, selected, onPick)
        }

    /** 点开弹多选选项单的一行：右边是 [value]（选了几项这类概括），点「完成」交出勾选结果。 */
    fun multiPicker(
        title: Int, value: String, options: List<String>, checked: BooleanArray, note: Int? = null, onDone: (BooleanArray) -> Unit,
    ) = link(title, value, note) {
        Sheet.checks(context as Activity, this, context.getString(title), note?.let(context::getString), options, checked, onDone = onDone)
    }

    /**
     * 点开填一行字的选项单的一行：左边标题，右边 [value]（密钥这类只给提示）。输入框里预填 [current]；
     * [secret] 时按密码显示、不预填。点「保存」交出去（去掉首尾空白）。
     */
    fun input(title: Int, value: String, current: String, secret: Boolean, onSave: (String) -> Unit) = LinearLayout(context).apply {
        orientation = LinearLayout.HORIZONTAL
        gravity = Gravity.CENTER_VERTICAL
        minimumHeight = dp(ROW_HEIGHT_DP)
        background = pressable()
        setPadding(dp(16), dp(8), dp(12), dp(8))
        addView(text(context.getString(title), 16f, colors.text), LinearLayout.LayoutParams(WRAP_CONTENT, WRAP_CONTENT))
        addView(valueText(value).apply {
            gravity = Gravity.END
            maxLines = 1
            ellipsize = android.text.TextUtils.TruncateAt.MIDDLE
            setPadding(dp(12), 0, 0, 0)
        }, LinearLayout.LayoutParams(0, WRAP_CONTENT, 1f))
        addView(chevron())
        setOnClickListener {
            val type = InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_VARIATION_URI
            Sheet.text(context as Activity, this@SettingsWidgets, context.getString(title), null, current, null, type, secret, onSave = onSave)
        }
    }

    /** 点了做一件事的一行（测试连接、清除密钥）：左边标题（默认品牌色），右边 [value]（结果或说明，可空）。 */
    fun action(title: Int, value: String?, color: Int = colors.brand, onClick: () -> Unit) = LinearLayout(context).apply {
        orientation = LinearLayout.HORIZONTAL
        gravity = Gravity.CENTER_VERTICAL
        minimumHeight = dp(ROW_HEIGHT_DP)
        background = pressable()
        setPadding(dp(16), dp(8), dp(16), dp(8))
        addView(text(context.getString(title), 16f, color), LinearLayout.LayoutParams(WRAP_CONTENT, WRAP_CONTENT))
        addView(valueText(value.orEmpty()).apply {
            gravity = Gravity.END
            setPadding(dp(12), 0, 0, 0)
        }, LinearLayout.LayoutParams(0, WRAP_CONTENT, 1f))
        setOnClickListener { onClick() }
    }

    /** 滑杆一行：标题与右边的当前值、[note] 在下面一行、再下面是滑杆；拖着时数字跟着变，松手才交出 [onChange]。 */
    fun slider(
        title: Int, note: Int?, min: Int, max: Int, value: Int, step: Int,
        format: (Int) -> String, onChange: (Int) -> Unit,
    ): View {
        val label = valueText(format(value))
        val slider = Slider(context, min, max, step, value, colors.brand, colors.fill).apply {
            this.onChange = { label.text = format(it) }
            onCommit = onChange
        }
        return sliderRow(title, note, label, slider)
    }

    /** 滑杆共用的标题行，右侧可放当前值或恢复默认按钮。 */
    fun sliderRow(title: Int, note: Int?, trailing: View, control: View, enabled: Boolean = true) = LinearLayout(context).apply {
        orientation = LinearLayout.VERTICAL
        alpha = if (enabled) 1f else DISABLED_ALPHA
        setPadding(dp(16), dp(12), dp(16), dp(8))
        addView(LinearLayout(context).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            addView(text(context.getString(title), 16f, colors.text), LinearLayout.LayoutParams(0, WRAP_CONTENT, 1f))
            addView(trailing)
        })
        note?.let { addView(noteText(context.getString(it))) }
        addView(control, LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT).apply { topMargin = dp(6) })
    }

    /** 点了做一件事的一行（导出、清空、打包日志）：标题（[danger] 时红字）、[note] 在下面，右边 ›，[busy] 不为空时换成这行灰字且不响应。 */
    fun button(title: Int, note: Int?, danger: Boolean = false, busy: String? = null, onClick: () -> Unit) = LinearLayout(context).apply {
        orientation = LinearLayout.HORIZONTAL
        gravity = Gravity.CENTER_VERTICAL
        minimumHeight = dp(ROW_HEIGHT_DP)
        background = pressable()
        setPadding(0, 0, dp(12), 0)
        addView(LinearLayout(context).apply {
            orientation = LinearLayout.VERTICAL
            setPadding(dp(16), dp(12), dp(8), dp(12))
            addView(text(context.getString(title), 16f, if (danger) colors.danger else colors.text))
            note?.let { addView(noteText(context.getString(it))) }
        }, LinearLayout.LayoutParams(0, WRAP_CONTENT, 1f))
        if (busy != null) addView(valueText(busy)) else addView(chevron())
        setOnClickListener { if (busy == null) onClick() }
    }

    /** 一排竹青浅底的药丸按钮（测试连接、清除密钥），按 [labels] 的顺序，点了交出下标。 */
    fun pills(labels: List<String>, enabled: List<Boolean> = labels.map { true }, onClick: (Int) -> Unit) = LinearLayout(context).apply {
        orientation = LinearLayout.HORIZONTAL
        setPadding(dp(16), dp(12), dp(16), dp(12))
        labels.forEachIndexed { index, label ->
            addView(text(label, 14f, colors.brand, bold = true).apply {
                gravity = Gravity.CENTER
                background = rounded(colors.brandSoft, 18f)
                setPadding(dp(16), 0, dp(16), 0)
                alpha = if (enabled[index]) 1f else DISABLED_ALPHA
                setOnClickListener { if (enabled[index]) onClick(index) }
            }, LinearLayout.LayoutParams(WRAP_CONTENT, dp(36)).apply { if (index > 0) marginStart = dp(8) })
        }
    }

    private fun noteText(value: String) = text(value, 13f, colors.secondary).apply {
        setPadding(0, dp(4), 0, 0)
        setLineSpacing(0f, 1.2f)
    }

    private fun valueText(value: String) = text(value, 15f, colors.secondary)

    private fun chevron() = icon(Icon.CHEVRON, colors.faint, 18f).apply {
        layoutParams = LinearLayout.LayoutParams(dp(20), dp(20)).apply { marginStart = dp(4) }
    }

    companion object {
        const val CARD_RADIUS = 22f
        private const val GROUP_GAP_DP = 24
        private const val ROW_HEIGHT_DP = 52
        private const val ENTRY_HEIGHT_DP = 60
        private const val BAR_HEIGHT_DP = 52
        private const val ICON_ROW_INSET_DP = 60
        private const val SEGMENT_WIDTH_DP = 52
        private const val SEGMENT_HEIGHT_DP = 30
        private const val ICON_ROW = "icon-row"

        /** 分组卡片的 tag：搜索跳过来时按它找到要闪的那一行（卡片的直接子项）。 */
        const val CARD = "card"
        private const val DISABLED_ALPHA = 0.42f
    }
}
