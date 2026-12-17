//! 语音输入的宿主：说话面板开在自绘键盘或旧面板上，识别出的字经服务上屏。

package app.qingjian.inputmethod.service

import app.qingjian.inputmethod.R
import app.qingjian.inputmethod.keyboard.closeVoiceSurface
import app.qingjian.inputmethod.keyboard.commitVoice
import app.qingjian.inputmethod.keyboard.openVoiceSurface
import app.qingjian.inputmethod.keyboard.settleSession
import app.qingjian.inputmethod.panel.VoicePanel
import app.qingjian.inputmethod.panel.VoiceSurface
import app.qingjian.inputmethod.settings.page.VoiceSettingsActivity
import app.qingjian.inputmethod.voice.VoiceInput

internal class VoiceHost(private val service: QingjianInputMethodService) : VoiceInput.Host {
    // 回车键写的字（发送、搜索…）照搬到面板右边的键上；多行框没有动作，写「完成」
    override fun openVoicePanel(actions: VoicePanel.Actions, holding: Boolean): VoiceSurface? {
        val label = (service.editor?.enterLabel ?: service.enterLabel) ?: service.getString(R.string.voice_done)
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
        if (service.editor == null && service.enterLabel != null) service.performEditorAction()
    }

    override fun hideKeyboard() = service.hideKeyboard()

    override fun toast(message: String) = service.toast(message)

    override fun voiceNeedsSetup() =
        service.needsSetup(service.getString(R.string.voice_needs_setup), VoiceSettingsActivity::class.java)
}
