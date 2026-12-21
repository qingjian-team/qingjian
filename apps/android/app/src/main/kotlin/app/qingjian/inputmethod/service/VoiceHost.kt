//! 语音输入的宿主：说话面板开在自绘键盘或旧面板上，识别出的字经服务上屏。

package app.qingjian.inputmethod.service

import app.qingjian.inputmethod.R
import app.qingjian.inputmethod.keyboard.closeVoiceSurface
import app.qingjian.inputmethod.keyboard.commitVoice
import app.qingjian.inputmethod.keyboard.openVoiceSurface
import app.qingjian.inputmethod.keyboard.settleSession
import app.qingjian.inputmethod.panel.VoicePanel
import app.qingjian.inputmethod.panel.VoiceSurface
import app.qingjian.inputmethod.service.input.resolveEnterAction
import app.qingjian.inputmethod.settings.page.VoiceSettingsActivity
import app.qingjian.inputmethod.voice.VoiceInput

internal class VoiceHost(private val service: QingjianInputMethodService) : VoiceInput.Host {
    // 语音面板右侧是独立动作键（非回车键）：即使多行聊天框带 IME_FLAG_NO_ENTER_ACTION，也显示并执行「发送」等动作
    override fun openVoicePanel(actions: VoicePanel.Actions, holding: Boolean): VoiceSurface? {
        val actionLabel = service.editor?.enterLabel
            ?: service.currentInputEditorInfo?.resolveEnterAction(
                enterSendsMessage = service.enterSendsMessage,
                forDedicatedAction = true,
            )?.label
            ?: service.enterLabel
        val label = actionLabel ?: service.getString(R.string.voice_done)
        service.rustKeyboard?.let { return it.openVoiceSurface(actions, holding, label) }
        return service.panel?.openVoice(label, actions)
    }

    override fun closeVoicePanel() {
        service.rustKeyboard?.closeVoiceSurface()
        service.panel?.close()
    }

    override fun prepareVoice() {
        val rust = service.rustKeyboard
        if (rust != null) {
            rust.settleSession()
        } else {
            service.composer.prepareVoice()
        }
    }

    // 走 [connection]：快捷翻译、常用语编辑条开着时字进编辑条
    override fun composeVoice(text: String) {
        val connection = service.connection ?: return
        connection.setComposingText(text, 1)
        if (text.isEmpty()) connection.finishComposingText()
    }

    override fun commitVoice(text: String) {
        val rust = service.rustKeyboard
        if (rust != null) {
            val committed = rust.commitVoice(text)
            if (committed.isNotEmpty()) {
                service.connection?.commitText(committed, 1)
            }
        } else {
            service.composer.commitVoice(text)
        }
    }

    override fun performVoiceAction() {
        if (service.editor == null) service.performEditorAction(forDedicatedAction = true)
    }

    override fun hideKeyboard() = service.hideKeyboard()

    override fun toast(message: String) = service.toast(message)

    override fun voiceNeedsSetup() =
        service.needsSetup(service.getString(R.string.voice_needs_setup), VoiceSettingsActivity::class.java)
}
