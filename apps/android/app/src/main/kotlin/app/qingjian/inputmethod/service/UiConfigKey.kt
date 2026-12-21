//! 系统配置变化时只在影响键盘的字段变了才重建输入视图。

package app.qingjian.inputmethod.service

import android.content.res.Configuration

/** 影响键盘文字、布局或绘制的系统配置；手势回桌面等只改别的字段的配置广播不重建键盘（#1199）。 */
internal data class UiConfigKey(
    val uiMode: Int,
    val orientation: Int,
    val densityDpi: Int,
    val screenWidthDp: Int,
    val screenHeightDp: Int,
    val smallestScreenWidthDp: Int,
    val screenLayout: Int,
    val fontScale: Float,
    val locales: String,
    val keyboard: Int,
    val hardKeyboardHidden: Int,
) {
    companion object {
        fun from(config: Configuration) = UiConfigKey(
            uiMode = config.uiMode,
            orientation = config.orientation,
            densityDpi = config.densityDpi,
            screenWidthDp = config.screenWidthDp,
            screenHeightDp = config.screenHeightDp,
            smallestScreenWidthDp = config.smallestScreenWidthDp,
            screenLayout = config.screenLayout,
            fontScale = config.fontScale,
            locales = config.locales.toLanguageTags(),
            keyboard = config.keyboard,
            hardKeyboardHidden = config.hardKeyboardHidden,
        )
    }
}

internal fun QingjianInputMethodService.handleConfigurationChanged(newConfig: Configuration) {
    val nextKey = UiConfigKey.from(newConfig)
    if (nextKey == lastConfigKey) return
    lastConfigKey = nextKey
    if (rustKeyboard == null && panel == null) return
    setInputView(onCreateInputView())
}
