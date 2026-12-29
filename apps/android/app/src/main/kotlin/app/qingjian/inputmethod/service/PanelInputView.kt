//! 旧的 View 键盘的输入视图：候选条、键盘与面板都在 [InputPanel] 里。

package app.qingjian.inputmethod.service

import android.view.View
import app.qingjian.inputmethod.clipboard.sync.NeonEdgeView
import app.qingjian.inputmethod.core.InputOptions
import app.qingjian.inputmethod.settings.GameKeyboard
import app.qingjian.inputmethod.service.input.Composer
import app.qingjian.inputmethod.settings.Settings

/** 旧的 View 键盘（设置里没开自绘键盘时）：把设置灌进 [Composer] 再建面板。 */
internal fun QingjianInputMethodService.createPanelInputView(
    settings: Settings,
    target: String?,
    gameSettings: GameKeyboard?,
): View {
    composer.layout = settings.layout
    composer.traditional = settings.traditional
    composer.keepChinese = settings.keepChinese
    composer.shuangpinScheme = settings.shuangpinScheme
    composer.shuangpinRawPreedit = settings.shuangpinRawPreedit
    composer.codeScheme = settings.codeScheme
    composer.wubiMixed = settings.wubiMixed
    composer.wubiClearOnEmpty = settings.wubiClearOnEmpty
    composer.options = settings.inputOptions.let { options ->
        if (gameSettings?.glosses == false) options.copy(learningLanguage = InputOptions.LEARNING_OFF) else options
    }
    composer.englishCandidates = settings.englishCandidates
    // 删除键手势的两个「逐字」开关：拖删、左划删词都按它决定一步删多少（见 ComposerDrag）
    composer.deleteByCharChinese = settings.flickDeleteByCharChinese
    composer.deleteByCharEnglish = settings.flickDeleteByCharEnglish
    engine.setAppearance(settings.theme, settings.textSize.scale)
    cloud.sync(settings)
    // 布局没变时 layout 的 setter 不会重设方案，双拼方案、混输这些改了也得补上
    composer.applyScheme()
    val panel = InputPanel(
        this, settings, this,
        stripSource = { highlighted, dark, visibleWidth -> engine.renderStrip(highlighted, dark, visibleWidth) },
        keyboardListener = gestures,
        actions = this,
        onBottomAction = this::onBottomAction,
        floating = target != null,
    )
    this.panel = panel
    panel.view.post { if (this.panel === panel) verification.refresh() }
    showKeyboard()
    showSideItems(emptyList())
    reopenPanel?.let(panel::open)
    reopenPanel = null
    game.wrap(target, settings, gameSettings, panel.view)?.let { frame ->
        neon = null
        return frame
    }
    val glow = NeonEdgeView(this)
    neon = glow
    panel.addOverlay(glow)
    return panel.view
}
