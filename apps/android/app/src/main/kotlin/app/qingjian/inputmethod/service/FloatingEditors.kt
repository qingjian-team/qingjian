package app.qingjian.inputmethod.service

import android.content.Context
import android.view.View
import app.qingjian.inputmethod.R
import app.qingjian.inputmethod.clipboard.sync.ClipboardSync
import app.qingjian.inputmethod.core.Engine
import app.qingjian.inputmethod.core.store.ClipboardStore
import app.qingjian.inputmethod.core.store.PhraseItem
import app.qingjian.inputmethod.core.store.PhraseRules
import app.qingjian.inputmethod.panel.PanelKind
import app.qingjian.inputmethod.panel.clipboard.ClipboardPanel
import app.qingjian.inputmethod.panel.editor.FloatingEditor
import app.qingjian.inputmethod.panel.editor.PhraseEditor
import app.qingjian.inputmethod.service.input.Composer
import app.qingjian.inputmethod.settings.Settings
import app.qingjian.inputmethod.settings.page.CloudSettingsActivity
import app.qingjian.inputmethod.theme.Palette
import app.qingjian.inputmethod.translate.QuickTranslate
import app.qingjian.inputmethod.translate.TranslateBar
import app.qingjian.inputmethod.translate.TranslateLanguage

/**
 * 浮在键盘上方接管打字的编辑条生命周期：常用语编辑、剪贴板条编辑与快捷翻译条。
 * 打开期间关闭统计计数（`Engine.setMetered(false)`），收起时恢复并还回原输入框直通态。
 */
class FloatingEditors(
    private val context: Context,
    private val engine: Engine,
    private val composer: Composer,
    private val cloud: CloudServices,
    private val quickTranslate: QuickTranslate,
    private val host: Host,
) {
    interface Host {
        val clipboardLimit: Int
        val wantsDirectInput: Boolean
        fun writeSettings(block: () -> Unit)
        fun openPanel(kind: PanelKind)
        fun closePanel()
        fun showEditor(editor: View?)
        fun showKeyboard()
        fun phrasesChanged()
        fun needsSetup(message: String, page: Class<*>)
        fun abandonSession()
        fun setMetered(metered: Boolean)
        fun setCodeInputMode(code: Boolean)
    }

    /** 当前打开的浮层编辑条；null 表示未开。 */
    var current: FloatingEditor? = null
        private set

    /** 加 / 改常用语：收起面板，键盘上方摆编辑框，打的字进编辑框；完成或收起回常用语页。 */
    fun editPhrase(phrase: PhraseItem?, group: String) {
        close()
        host.closePanel()
        host.abandonSession()
        val groups = ClipboardStore.phrases(context).groups.let { if (group in it) it else it + group }
        val editor = PhraseEditor(
            context, Palette.of(context), groups, phrase, group,
            onDone = { text, chosenGroup, code ->
                if (phrase == null) {
                    ClipboardStore.addPhrase(context, text, chosenGroup, code)
                } else {
                    ClipboardStore.updatePhrase(context, phrase.index, text, chosenGroup, code)
                }
                if (text.isNotBlank()) ClipboardPanel.lastGroup = chosenGroup.trim().ifEmpty { PhraseRules.defaultGroup }
                host.phrasesChanged()
                close()
                host.openPanel(PanelKind.PHRASES)
            },
            onCancel = {
                close()
                host.openPanel(PanelKind.PHRASES)
            },
            onFocusCode = { code ->
                host.abandonSession()
                composer.directInput = code || host.wantsDirectInput
                host.setCodeInputMode(code)
                host.showKeyboard()
            },
            onCursorMoved = host::abandonSession,
        )
        host.setMetered(false)
        current = editor
        host.showEditor(editor)
        host.showKeyboard()
    }

    fun editClip(index: Int, text: String) {
        close()
        host.closePanel()
        host.abandonSession()
        val editor = PhraseEditor(
            context, Palette.of(context), emptyList(), null, "",
            onDone = { edited, _, _ ->
                ClipboardStore.edit(context, index, text, edited, host.clipboardLimit)
                ClipboardSync.changed()
                close()
                host.openPanel(PanelKind.CLIPBOARD)
            },
            onCancel = {
                close()
                host.openPanel(PanelKind.CLIPBOARD)
            },
            onFocusCode = {},
            clip = text,
            onCursorMoved = host::abandonSession,
        )
        host.setMetered(false)
        current = editor
        host.showEditor(editor)
        host.showKeyboard()
    }

    /**
     * 工具栏的翻译：开快捷翻译条（再点一下收起，译文留着）。没配云端就提示去设置。
     * 语言对记住上次选择，没选过时默认「中文 ⇄ 学习语言（缺省英语）」。
     */
    fun toggleTranslate() {
        if (current is TranslateBar) {
            close()
            return
        }
        if (!cloud.sync(translate = true)) {
            host.needsSetup(context.getString(R.string.translate_needs_setup), CloudSettingsActivity::class.java)
            return
        }
        close()
        host.closePanel()
        host.abandonSession()
        val settings = Settings.load(context)
        val initialSource = TranslateLanguage.of(settings.translateSource, TranslateLanguage.CHINESE)
        val defaultTarget = TranslateLanguage.of(settings.inputOptions.learningLanguage, TranslateLanguage.ENGLISH)
            .takeIf { it != initialSource }
            ?: if (initialSource == TranslateLanguage.CHINESE) TranslateLanguage.ENGLISH else TranslateLanguage.CHINESE
        val initialTarget = TranslateLanguage.of(settings.translateTarget, defaultTarget)
        val bar = TranslateBar(
            context, Palette.of(context),
            initialSource = initialSource,
            initialTarget = initialTarget,
            onLanguagesChanged = { source, target ->
                host.writeSettings {
                    Settings.preferences(context).edit()
                        .putString(Settings.KEY_TRANSLATE_SOURCE, source.code)
                        .putString(Settings.KEY_TRANSLATE_TARGET, target.code)
                        .commit()
                }
                quickTranslate.setLanguages(source.code, target.code)
            },
            onSource = quickTranslate::onSource,
            onConfirm = { close() },
            onCancel = {
                quickTranslate.discard()
                close()
            },
            onCursorMoved = host::abandonSession,
        )
        quickTranslate.setLanguages(bar.sourceLanguage.code, bar.targetLanguage.code)
        quickTranslate.bar = bar
        host.setMetered(false)
        current = bar
        host.showEditor(bar)
        host.showKeyboard()
    }

    fun close() {
        if (current == null) return
        // 快捷翻译收起（确定、再点图标、换输入框）都把已有的译文落定；取消在这之前已经撤掉了
        if (current is TranslateBar) quickTranslate.finish()
        host.abandonSession()
        // 编辑条里打的字不进应用，不算「打了多少字」；收起后照常记
        host.setMetered(true)
        host.setCodeInputMode(false)
        current = null
        composer.directInput = host.wantsDirectInput
        host.showEditor(null)
        host.showKeyboard()
    }
}
