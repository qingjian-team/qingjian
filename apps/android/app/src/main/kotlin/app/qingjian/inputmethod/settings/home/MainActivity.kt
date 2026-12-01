package app.qingjian.inputmethod.settings.home

import android.app.Activity
import android.os.Bundle
import app.qingjian.inputmethod.R
import app.qingjian.inputmethod.settings.Settings
import app.qingjian.inputmethod.settings.widget.Screen
import app.qingjian.inputmethod.settings.widget.SettingsWidgets
import app.qingjian.inputmethod.theme.AppColors

/** App 的启动页：整个 App 只有 [HomePage] 这一页，各项点进二级页。 */
class MainActivity : Activity() {
    private lateinit var ui: SettingsWidgets
    private lateinit var home: HomePage
    private var screen: Screen? = null

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        // 进 App 时按「外观」对一次 App 自己的深浅色：设置可能是别处改的（值没变时系统不做事）
        Settings.load(this).appearance.applyToApp(this)
        ui = SettingsWidgets(this, AppColors.of(this))
        home = HomePage(this, ui, ::show) { screen?.highlight(it) }
        show()
    }

    /** 从系统设置回来、选输入法的弹窗关掉、从二级页回来：数据变了才重建，滚动位置保留。 */
    override fun onWindowFocusChanged(hasFocus: Boolean) {
        super.onWindowFocusChanged(hasFocus)
        if (hasFocus && home.stale()) show()
    }

    private fun show() {
        val scrolled = screen?.scroll?.scrollY ?: 0
        val screen = Screen(this, ui, getString(R.string.app_name), null)
        home.build().forEach(screen.column::addView)
        this.screen = screen
        setContentView(screen.root)
        if (scrolled > 0) screen.restore(scrolled)
    }
}
