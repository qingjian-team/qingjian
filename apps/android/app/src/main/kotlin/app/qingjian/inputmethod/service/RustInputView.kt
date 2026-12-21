//! 自绘键盘的输入视图：键盘本体叠上验证码胶囊、提示条、图片预览与同步灯，外面包全面屏底栏。

package app.qingjian.inputmethod.service

import android.view.View
import android.view.ViewGroup
import android.widget.FrameLayout
import android.widget.LinearLayout
import app.qingjian.inputmethod.clipboard.sync.NeonEdgeView
import app.qingjian.inputmethod.core.InputOptions
import app.qingjian.inputmethod.keyboard.BottomActionsView
import app.qingjian.inputmethod.keyboard.RustKeyboardView
import app.qingjian.inputmethod.keyboard.acceptsInlineSuggestions
import app.qingjian.inputmethod.keyboard.closePanel
import app.qingjian.inputmethod.keyboard.openFunctionsPanel
import app.qingjian.inputmethod.keyboard.setContacts
import app.qingjian.inputmethod.keyboard.setGameKeyboard
import app.qingjian.inputmethod.keyboard.setHasSelection
import app.qingjian.inputmethod.keyboard.setInputContext
import app.qingjian.inputmethod.keyboard.setToolsReplaced
import app.qingjian.inputmethod.keyboard.syncCloud
import app.qingjian.inputmethod.panel.PanelKind
import app.qingjian.inputmethod.service.input.wantsDirectInput
import app.qingjian.inputmethod.service.input.wantsNumbers
import app.qingjian.inputmethod.service.input.wantsPlainPunctuation
import app.qingjian.inputmethod.service.input.wantsPrivacy
import app.qingjian.inputmethod.settings.BottomAction
import app.qingjian.inputmethod.settings.GameKeyboard
import app.qingjian.inputmethod.settings.Settings
import app.qingjian.inputmethod.theme.Palette

internal fun QingjianInputMethodService.createRustInputView(
    settings: Settings,
    gameTarget: String?,
    gameSettings: GameKeyboard?,
): View {
    val floating = gameTarget != null
    val effectiveSettings = if (gameSettings?.glosses == false) {
        settings.copy(inputOptions = settings.inputOptions.copy(learningLanguage = InputOptions.LEARNING_OFF))
    } else {
        settings
    }
    val dark = floating || effectiveSettings.appearance.dark(this)
    val palette = Palette.of(effectiveSettings.theme, dark)
    val view = RustKeyboardView(
        this,
        effectiveSettings,
        dark,
        RustKeyboardHost(this),
    )
    view.setWindowVisible(isInputViewShown)
    view.setReturnLabel(enterLabel)
    view.setGameKeyboard(game.enabledHere)
    currentInputEditorInfo?.let { info ->
        view.setInputContext(
            directInput = info.wantsDirectInput(),
            plainPunctuation = info.wantsPlainPunctuation(),
            privateInput = info.wantsPrivacy(),
            numbers = info.wantsNumbers(),
        )
    }
    view.setHasSelection(cursor.hasSelection)
    if (contacts.latestJson != "[]") {
        view.setContacts(contacts.latestJson, effectiveSettings.contactDetails)
    }
    view.syncCloud(cloud.latestCloudJson, cloud.latestGlossFillJson)
    if (reopenPanel == PanelKind.FUNCTIONS) {
        reopenPanel = null
        view.openFunctionsPanel(tab = 1)
    }
    rustKeyboard = view

    val inset = currentNavBarInset()
    rustBottomInset = inset
    val inlineHost = InlineSuggestionsHost(this, palette)
    rustInlineSuggestions = inlineHost
    val noticeBar = RustNoticeStrip(
        this,
        palette,
        onShown = { rustInlineSuggestions?.visibility = View.GONE },
        onHidden = { rustKeyboard?.onStripStateChanged?.invoke() },
    )
    rustNotice = noticeBar
    val preview = RustImagePreview(
        this,
        palette,
        onSave = ::saveImage,
        onSend = { path ->
            commitImage(path)
            view.closePanel()
        },
    )
    rustPreview = preview
    val refreshRustSuggestions = {
        val noticeVisible = noticeBar.view.visibility == View.VISIBLE
        val shown = !noticeVisible && view.acceptsInlineSuggestions() && inlineHost.hasSuggestions
        view.setToolsReplaced(shown)
        inlineHost.visibility = if (shown) View.VISIBLE else View.GONE
    }
    inlineHost.onChanged = refreshRustSuggestions
    view.onStripStateChanged = {
        if (!view.acceptsInlineSuggestions()) hideRustNotice()
        refreshRustSuggestions()
    }

    // 先量键盘本身，叠层（NeonEdgeView、InlineSuggestionsHost）均基于键盘实测高度测量；
    // 普通 FrameLayout 下 MATCH_PARENT 子视图在输入法窗口里会撑满整屏导致键盘贴顶起飞。
    val stack = object : FrameLayout(this) {
        override fun onMeasure(widthMeasureSpec: Int, heightMeasureSpec: Int) {
            measureChild(view, widthMeasureSpec, heightMeasureSpec)
            val exactH = MeasureSpec.makeMeasureSpec(view.measuredHeight, MeasureSpec.EXACTLY)
            for (i in 0 until childCount) {
                val child = getChildAt(i)
                if (child !== view) {
                    measureChildWithMargins(child, widthMeasureSpec, 0, exactH, 0)
                }
            }
            setMeasuredDimension(MeasureSpec.getSize(widthMeasureSpec), view.measuredHeight)
        }
    }.apply {
        addView(
            view,
            FrameLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT,
                ViewGroup.LayoutParams.WRAP_CONTENT,
            ),
        )
        addView(
            inlineHost,
            FrameLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT,
                view.stripHeightPx,
            ).apply {
                topMargin = view.hudOffsetPx
                leftMargin = view.toolbarEdgeWidthPx
                rightMargin = view.toolbarEdgeWidthPx
            },
        )
        addView(
            noticeBar.view,
            FrameLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT,
                view.stripHeightPx,
            ).apply {
                topMargin = view.hudOffsetPx
            },
        )
        addView(
            preview.view,
            FrameLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT,
                ViewGroup.LayoutParams.MATCH_PARENT,
            ).apply {
                topMargin = view.hudOffsetPx
            },
        )
    }
    view.post { if (rustKeyboard === view) verification.refresh() }
    val root = LinearLayout(this).apply {
        orientation = LinearLayout.VERTICAL
        setBackgroundColor(palette.board)
        addView(
            stack,
            LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT,
                ViewGroup.LayoutParams.WRAP_CONTENT,
            ),
        )
        if (!floating) {
            val corners = effectiveSettings.bottomLeft != BottomAction.NONE ||
                effectiveSettings.bottomRight != BottomAction.NONE
            if (effectiveSettings.fullscreenAdapt && corners) {
                addView(
                    BottomActionsView(
                        this@createRustInputView,
                        palette,
                        inset,
                        effectiveSettings.bottomLeft,
                        effectiveSettings.bottomRight,
                        this@createRustInputView::onBottomAction,
                    ),
                )
            } else {
                setPadding(0, 0, 0, inset)
            }
        }
    }
    rustRoot = root
    game.wrap(gameTarget, effectiveSettings, gameSettings, root)?.let { frame ->
        neon = null
        return frame
    }
    val glow = NeonEdgeView(this)
    neon = glow
    stack.addView(
        glow,
        FrameLayout.LayoutParams(
            ViewGroup.LayoutParams.MATCH_PARENT,
            ViewGroup.LayoutParams.MATCH_PARENT,
        ),
    )
    return root
}

/** 键盘隐藏或结束输入时立即门控自绘渲染并收起全部瞬态浮层（#1199）。 */
internal fun QingjianInputMethodService.hideRustTransientOverlays() {
    rustKeyboard?.setWindowVisible(false)
    hideRustImagePreview()
    hideRustNotice()
    rustInlineSuggestions?.clear()
}

internal fun QingjianInputMethodService.hideRustNotice() {
    rustNotice?.hide()
}

internal fun QingjianInputMethodService.showRustImagePreview(path: String) {
    rustPreview?.show(path)
}

internal fun QingjianInputMethodService.hideRustImagePreview(): Boolean = rustPreview?.hide() == true
