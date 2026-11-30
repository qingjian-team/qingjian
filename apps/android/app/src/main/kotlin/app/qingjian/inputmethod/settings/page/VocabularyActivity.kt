package app.qingjian.inputmethod.settings.page

import android.app.Activity
import android.os.Bundle
import app.qingjian.inputmethod.R
import app.qingjian.inputmethod.settings.home.VocabularyPage
import app.qingjian.inputmethod.settings.widget.Screen
import app.qingjian.inputmethod.settings.widget.SettingsWidgets
import app.qingjian.inputmethod.theme.AppColors

/** 生词本：大标题与返回（[Screen]），下面是 [VocabularyPage] 的一列。 */
class VocabularyActivity : Activity() {
    private lateinit var page: VocabularyPage

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        val ui = SettingsWidgets(this, AppColors.of(this))
        page = VocabularyPage(this, ui)
        val screen = Screen(this, ui, getString(R.string.tab_vocabulary)) { finish() }
        screen.column.addView(page.build())
        setContentView(screen.root)
    }

    /** 打完字回来、换了学习语言：词变了才重建。 */
    override fun onWindowFocusChanged(hasFocus: Boolean) {
        super.onWindowFocusChanged(hasFocus)
        if (hasFocus && page.stale()) recreate()
    }
}
