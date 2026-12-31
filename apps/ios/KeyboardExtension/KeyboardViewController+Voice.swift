import AVFoundation
import Speech
import UIKit

/// 在键盘里说话：点工具栏话筒或长按空格开始，边说边在光标处显示，说完经引擎上屏。
extension KeyboardViewController {
    private static let useAppHint = "键盘里现在录不了音，请到「青简」App 的「语音识别」里说"

    func keyboardOpenVoice(_ view: QingjianKeyboardView) {
        guard hasFullAccess else {
            keyboardView.showBanner("语音输入要先在系统设置里开启「允许完全访问」")
            return
        }
        guard Self.voiceAuthorized else {
            // 键盘弹不出系统的授权框，第一次要在宿主里授权
            keyboardView.showBanner("请先在「青简」App 的「语音识别」里说一次，允许使用麦克风")
            return
        }
        startVoice(holding: false)
    }

    func keyboardVoiceHoldStart(_ view: QingjianKeyboardView) -> Bool {
        guard hasFullAccess, Self.voiceAuthorized else { return false }
        startVoice(holding: true)
        return true
    }

    func keyboardVoiceCancel(_ view: QingjianKeyboardView) {
        stopVoice()
    }

    func keyboard(_ view: QingjianKeyboardView, voiceFinishAct act: Bool, hide: Bool) {
        voiceFinish = (act, hide)
        keyboardView.setVoiceRecognizing(true)
        voiceRecorder?.finish()
    }

    /// 丢掉正在说的这段，关麦收面板。
    func stopVoice() {
        guard let recorder = voiceRecorder else { return }
        voiceRecorder = nil
        recorder.cancel()
        keyboardView.closeVoicePanel()
        if voiceMarked {
            voiceMarked = false
            textDocumentProxy.setMarkedText("", selectedRange: NSRange(location: 0, length: 0))
            textDocumentProxy.unmarkText()
        }
    }

    private static var voiceAuthorized: Bool {
        AVAudioSession.sharedInstance().recordPermission == .granted
            && SFSpeechRecognizer.authorizationStatus() == .authorized
    }

    private func startVoice(holding: Bool) {
        stopVoice()
        keyboardView.settleSession()
        voiceFinish = (false, false)
        let recorder = KeyboardVoiceRecorder(container: view)
        recorder.onLevel = { [weak self] in self?.keyboardView.pushVoiceLevel($0) }
        recorder.onPartial = { [weak self] text in
            guard let self, !text.isEmpty else { return }
            self.voiceMarked = true
            self.textDocumentProxy.setMarkedText(text, selectedRange: NSRange(location: text.utf16.count, length: 0))
        }
        recorder.onFinal = { [weak self] in self?.commitVoice($0) }
        recorder.onFailure = { [weak self] in
            self?.stopVoice()
            self?.keyboardView.showBanner(Self.useAppHint)
        }
        voiceRecorder = recorder
        keyboardView.openVoicePanel(holding: holding, actionLabel: voiceActionLabel)
        keyboardView.setVoicePreparing()
        recorder.start()
    }

    private func commitVoice(_ text: String) {
        let (act, hide) = voiceFinish
        stopVoice()
        let trimmed = text.trimmingCharacters(in: .whitespacesAndNewlines)
        if trimmed.isEmpty {
            keyboardView.showBanner("没有听到清晰语音")
        } else {
            textDocumentProxy.insertText(keyboardView.commitVoiceText(trimmed))
            if act { textDocumentProxy.insertText("\n") }
        }
        if hide { dismissKeyboard() }
    }

    private var voiceActionLabel: String {
        switch textDocumentProxy.returnKeyType {
        case .send: return "发送"
        case .search: return "搜索"
        case .go: return "前往"
        case .next: return "下一项"
        default: return "完成"
        }
    }
}
