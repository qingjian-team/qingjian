package app.qingjian.inputmethod.settings.page

import android.content.Intent
import android.view.View
import app.qingjian.inputmethod.R
import app.qingjian.inputmethod.clipboard.sync.ClipboardSync
import app.qingjian.inputmethod.core.store.SettingChoices
import app.qingjian.inputmethod.settings.Settings
import app.qingjian.inputmethod.verification.Inbox
import app.qingjian.inputmethod.verification.Sources

/** 剪贴板二级页：记不记录、最多存多少条、代码高亮，底下是局域网同步的入口。 */
class ClipboardSettingsActivity : PageActivity() {
    override val title = R.string.section_clipboard

    override fun content(): List<View> {
        val settings = Settings.load(this)
        val on = settings.recordClipboard
        val rows = listOf(
            ui.toggle(R.string.record_clipboard_title, R.string.record_clipboard_note, on) {
                prefs.edit().putBoolean(Settings.KEY_RECORD_CLIPBOARD, it).apply()
                rebuild()
            },
            limitPicker(settings),
            ui.toggle(R.string.code_highlight_title, R.string.code_highlight_note, settings.codeHighlight, enabled = on) {
                prefs.edit().putBoolean(Settings.KEY_CODE_HIGHLIGHT, it).apply()
            },
        )
        val sync = getString(if (ClipboardSync.enabled(this)) R.string.value_on else R.string.value_off)
        return listOf(
            ui.group(null, rows),
            ui.group(
                R.string.verification_section,
                ui.toggle(R.string.verification_clipboard_title, R.string.verification_clipboard_note, Sources.clipboard(this)) {
                    prefs.edit().putBoolean(Sources.CLIPBOARD, it).apply()
                    if (!it) Inbox.clear()
                },
            ),
            ui.group(
                null,
                ui.link(R.string.page_clipboard_sync, sync) { startActivity(Intent(this, ClipboardSyncActivity::class.java)) },
            ),
        )
    }

    /** 最多存多少条；改小了下次记的时候丢最旧的。 */
    private fun limitPicker(settings: Settings): View {
        val limits = SettingChoices.clipboardLimits
        val selected = limits.indexOf(settings.clipboardLimit).coerceAtLeast(0)
        return ui.picker(
            R.string.clipboard_limit, getString(R.string.clipboard_limit_value, limits[selected]),
            limits.map { getString(R.string.clipboard_limit_value, it) }, selected, enabled = settings.recordClipboard,
        ) {
            prefs.edit().putInt(Settings.KEY_CLIPBOARD_LIMIT, limits[it]).apply()
            rebuild()
        }
    }
}
