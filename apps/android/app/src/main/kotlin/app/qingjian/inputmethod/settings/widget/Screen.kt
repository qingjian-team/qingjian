package app.qingjian.inputmethod.settings.widget

import android.animation.Animator
import android.animation.AnimatorListenerAdapter
import android.animation.ValueAnimator
import android.app.Activity
import android.content.res.ColorStateList
import android.graphics.Typeface
import android.graphics.drawable.ColorDrawable
import android.graphics.drawable.RippleDrawable
import android.os.Build
import android.view.Gravity
import android.view.View
import android.view.ViewGroup
import android.view.ViewGroup.LayoutParams.MATCH_PARENT
import android.view.ViewGroup.LayoutParams.WRAP_CONTENT
import android.view.WindowInsets
import android.widget.FrameLayout
import android.widget.LinearLayout
import android.widget.ScrollView
import android.widget.TextView
import app.qingjian.inputmethod.panel.base.PanelIcons.Icon

/**
 * App 的一屏：大标题跟着内容滚走，滚过之后顶栏铺上底色与底边细线、淡入一行小标题（View 做不了背后模糊，底色不透明，免得字透上来）；[onBack] 不为空时左上角有返回。
 * 内容画到系统栏下面（targetSdk 35 起强制），顶上让出状态栏，底下让出导航栏与输入法。
 * 页面往 [column] 里放分组；[root] 交给 setContentView。
 */
class Screen(activity: Activity, private val ui: SettingsWidgets, title: String, onBack: (() -> Unit)?) {
    private val colors get() = ui.colors

    val column = LinearLayout(activity).apply { orientation = LinearLayout.VERTICAL }

    val scroll = ScrollView(activity).apply {
        isVerticalScrollBarEnabled = false
        isFillViewport = true
    }

    private val bigTitle = ui.text(title, 32f, colors.text, bold = true).apply {
        semibold()
        setPadding(ui.dp(8), 0, ui.dp(8), ui.dp(16))
    }

    private val barFill = View(activity).apply {
        background = ui.barBackground(bottomLine = true, fill = colors.background)
        alpha = 0f
    }

    private val barTitle = ui.text(title, 18f, colors.text, bold = true).apply {
        semibold()
        alpha = 0f
    }

    private val bar = FrameLayout(activity)
    private val barRow = LinearLayout(activity)
    private val page = LinearLayout(activity)
    private var collapsed = false
    private var topInset = 0
    private var bottomInset = 0

    val root = FrameLayout(activity).apply {
        setBackgroundColor(colors.background)
        page.orientation = LinearLayout.VERTICAL
        page.addView(bigTitle)
        page.addView(column)
        scroll.addView(page, FrameLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT))
        addView(scroll, FrameLayout.LayoutParams(MATCH_PARENT, MATCH_PARENT))
        barRow.apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            setPadding(ui.dp(8), 0, ui.dp(8), 0)
            if (onBack != null) {
                addView(ui.icon(Icon.BACK, colors.text, 24f).apply {
                    contentDescription = activity.getString(android.R.string.cancel)
                    background = RippleDrawable(ColorStateList.valueOf(colors.press), null, null)
                    setOnClickListener { onBack() }
                }, LinearLayout.LayoutParams(ui.dp(44), ui.dp(44)))
                barTitle.setPadding(ui.dp(4), 0, 0, 0)
            } else {
                barTitle.setPadding(ui.dp(8), 0, 0, 0)
            }
            addView(barTitle)
        }
        bar.addView(barFill, FrameLayout.LayoutParams(MATCH_PARENT, MATCH_PARENT))
        bar.addView(barRow, FrameLayout.LayoutParams(MATCH_PARENT, ui.dp(BAR_DP), Gravity.BOTTOM))
        addView(bar, FrameLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT, Gravity.TOP))
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
            setOnApplyWindowInsetsListener { _, insets ->
                val bars = insets.getInsets(WindowInsets.Type.systemBars())
                val ime = insets.getInsets(WindowInsets.Type.ime())
                topInset = bars.top
                bottomInset = maxOf(bars.bottom, ime.bottom)
                pad()
                insets
            }
        } else {
            fitsSystemWindows = true
        }
        pad()
    }

    init {
        scroll.setOnScrollChangeListener { _, _, y, _, _ -> follow(y) }
    }

    private fun pad() {
        bar.layoutParams = (bar.layoutParams as FrameLayout.LayoutParams).apply { height = topInset + ui.dp(BAR_DP) }
        page.setPadding(ui.dp(16), topInset + ui.dp(BAR_DP), ui.dp(16), bottomInset + ui.dp(32))
    }

    /** 大标题滚出去一大半就把顶栏浮起来。 */
    private fun follow(y: Int) {
        val now = y > ui.dp(COLLAPSE_DP)
        if (now == collapsed) return
        collapsed = now
        val target = if (now) 1f else 0f
        barFill.animate().alpha(target).setDuration(FADE_MS).start()
        barTitle.animate().alpha(target).setDuration(FADE_MS).start()
    }

    /** 搜索跳过来：找到写着 [title] 的那一行，滚到屏幕上三分之一处，底色闪一下竹青。找不到（比如那一行眼下不显示）就不动。 */
    fun highlight(title: String) {
        scroll.post {
            val text = find(column, title) ?: return@post
            var row: View = text
            while (true) {
                val parent = row.parent as? View ?: break
                if (parent.tag == SettingsWidgets.CARD || parent === column) break
                row = parent
            }
            var y = 0
            var view: View? = row
            while (view != null && view !== page) {
                y += view.top
                view = view.parent as? View
            }
            scroll.smoothScrollTo(0, (y - scroll.height / 3).coerceAtLeast(0))
            flash(row)
        }
    }

    private fun find(view: View, title: String): TextView? = when (view) {
        is TextView -> view.takeIf { it.text.toString() == title }
        is ViewGroup -> (0 until view.childCount).firstNotNullOfOrNull { find(view.getChildAt(it), title) }
        else -> null
    }

    private fun flash(row: View) {
        val fill = ColorDrawable(colors.brand and 0x00FFFFFF or FLASH_ALPHA)
        row.foreground = fill
        ValueAnimator.ofInt(0, 255, 255, 0).apply {
            duration = FLASH_MS
            startDelay = FLASH_DELAY_MS
            addUpdateListener { fill.alpha = it.animatedValue as Int }
            doOnEnd { row.foreground = null }
            start()
        }
        fill.alpha = 0
    }

    private fun ValueAnimator.doOnEnd(action: () -> Unit) = addListener(object : AnimatorListenerAdapter() {
        override fun onAnimationEnd(animation: Animator) = action()
    })

    /** 记下的滚动位置（返回到这一屏、重建这一屏时用）。 */
    fun restore(y: Int) {
        scroll.post {
            scroll.scrollTo(0, y)
            follow(y)
        }
    }

    private fun TextView.semibold() {
        typeface = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) Typeface.create(Typeface.DEFAULT, 600, false) else Typeface.DEFAULT_BOLD
    }

    companion object {
        private const val BAR_DP = 52
        private const val COLLAPSE_DP = 44
        private const val FADE_MS = 160L
        private const val FLASH_ALPHA = 0x33000000
        private const val FLASH_MS = 1400L
        private const val FLASH_DELAY_MS = 250L

        /** 搜索跳到二级页时带上要闪的那一行的标题。 */
        const val EXTRA_HIGHLIGHT = "app.qingjian.inputmethod.HIGHLIGHT"
    }
}
