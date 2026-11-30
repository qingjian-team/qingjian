package app.qingjian.inputmethod.settings.page

import android.app.Activity
import android.os.Build
import android.os.Bundle
import android.view.ViewGroup.LayoutParams.MATCH_PARENT
import android.view.ViewGroup.LayoutParams.WRAP_CONTENT
import android.view.WindowInsets
import android.widget.LinearLayout
import android.widget.ScrollView
import app.qingjian.inputmethod.settings.home.VocabularyPage
import app.qingjian.inputmethod.settings.widget.SettingsWidgets
import app.qingjian.inputmethod.settings.widget.Wash
import app.qingjian.inputmethod.theme.AppColors

/** 生词本：顶上固定返回、搜索与筛选（[VocabularyPage.header]），下面词表单独滚。 */
class VocabularyActivity : Activity() {
    private lateinit var page: VocabularyPage

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        val ui = SettingsWidgets(this, AppColors.of(this))
        page = VocabularyPage(this, ui)
        val header = page.header().apply { background = ui.barBackground(bottomLine = true) }
        val column = page.build().apply { setPadding(ui.dp(16), 0, ui.dp(16), ui.dp(28)) }
        val root = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            addView(header, LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT))
            addView(ScrollView(this@VocabularyActivity).apply {
                isVerticalScrollBarEnabled = false
                addView(column)
            }, LinearLayout.LayoutParams(MATCH_PARENT, 0, 1f))
        }
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
            root.setOnApplyWindowInsetsListener { view, insets ->
                val bars = insets.getInsets(WindowInsets.Type.systemBars() or WindowInsets.Type.ime())
                view.setPadding(bars.left, 0, bars.right, bars.bottom)
                header.setPadding(ui.dp(4), bars.top, ui.dp(4), 0)
                insets
            }
        } else {
            root.fitsSystemWindows = true
        }
        setContentView(Wash.behind(this, ui.colors, root))
    }

    /** 打完字回来、换了学习语言：词变了才重建。 */
    override fun onWindowFocusChanged(hasFocus: Boolean) {
        super.onWindowFocusChanged(hasFocus)
        if (hasFocus && page.stale()) recreate()
    }
}
