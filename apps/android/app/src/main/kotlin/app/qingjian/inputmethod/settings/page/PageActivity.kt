package app.qingjian.inputmethod.settings.page

import android.app.Activity
import android.os.Bundle
import android.view.View
import android.view.ViewGroup.LayoutParams.MATCH_PARENT
import android.view.ViewGroup.LayoutParams.WRAP_CONTENT
import android.widget.LinearLayout
import app.qingjian.inputmethod.settings.Settings
import app.qingjian.inputmethod.settings.widget.Screen
import app.qingjian.inputmethod.settings.widget.SettingsWidgets
import app.qingjian.inputmethod.theme.AppColors

/**
 * App 二级页的底子：大标题随内容滚走、顶栏左上角返回（见 [Screen]）。
 * 子类给出 [title] 与 [content] 里的各块，[rebuild] 重画整页（滚动位置保留）。
 */
abstract class PageActivity : Activity() {
    protected lateinit var ui: SettingsWidgets
    protected val prefs by lazy { Settings.preferences(this) }
    private var screen: Screen? = null

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        ui = SettingsWidgets(this, AppColors.of(this))
        rebuild()
        if (savedInstanceState == null) intent.getStringExtra(Screen.EXTRA_HIGHLIGHT)?.let { screen?.highlight(it) }
    }

    protected abstract val title: Int

    protected abstract fun content(): List<View>

    protected fun rebuild() {
        val scrolled = screen?.scroll?.scrollY ?: 0
        val screen = Screen(this, ui, getString(title)) { finish() }
        content().forEach(screen.column::addView)
        this.screen = screen
        setContentView(screen.root)
        if (scrolled > 0) screen.restore(scrolled)
    }

    /** 不是分组的一块（预览、图表）下面留的间距，与分组之间的一样。 */
    protected fun spaced(view: View, bottomDp: Int = 24) = view.apply {
        layoutParams = LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT).apply { bottomMargin = ui.dp(bottomDp) }
    }
}
