// 键盘视图的回调落到系统输入框：上屏、组句、删除、光标、语音与跳转宿主。

import os.log
import Photos
import UIKit
import UniformTypeIdentifiers

extension KeyboardViewController {
    // MARK: - QingjianKeyboardDelegate

    func keyboard(_ view: QingjianKeyboardView, commitText text: String) {
        beforeBackspaceSnapshot = nil
        textDocumentProxy.insertText(text)
    }

    func keyboard(_ view: QingjianKeyboardView, commitMarkedText text: String) {
        beforeBackspaceSnapshot = nil
        let utf16Len = text.utf16.count
        textDocumentProxy.setMarkedText(text, selectedRange: NSRange(location: utf16Len, length: 0))
        textDocumentProxy.unmarkText()
    }

    func keyboard(_ view: QingjianKeyboardView, setMarkedText text: String) {
        let utf16Len = text.utf16.count
        textDocumentProxy.setMarkedText(text, selectedRange: NSRange(location: utf16Len, length: 0))
    }

    func keyboardClearMarkedText(_ view: QingjianKeyboardView) {
        textDocumentProxy.setMarkedText("", selectedRange: NSRange(location: 0, length: 0))
        textDocumentProxy.unmarkText()
    }

    func keyboard(_ view: QingjianKeyboardView, skipCloser closer: String) {
        beforeBackspaceSnapshot = nil
        if let after = textDocumentProxy.documentContextAfterInput, after.hasPrefix(closer) {
            textDocumentProxy.adjustTextPosition(byCharacterOffset: closer.utf16.count)
        } else {
            textDocumentProxy.insertText(closer)
        }
    }

    func keyboard(_ view: QingjianKeyboardView, deletePairOpen open: String, close: String) {
        if let selected = textDocumentProxy.selectedText, !selected.isEmpty {
            textDocumentProxy.deleteBackward()
            return
        }
        let before = textDocumentProxy.documentContextBeforeInput ?? ""
        let after = textDocumentProxy.documentContextAfterInput ?? ""
        if before.hasSuffix(open) && after.hasPrefix(close) {
            textDocumentProxy.adjustTextPosition(byCharacterOffset: close.utf16.count)
            for _ in 0..<(open.count + close.count) {
                textDocumentProxy.deleteBackward()
            }
        } else {
            textDocumentProxy.deleteBackward()
        }
    }

    func keyboardPrepareBackspace(_ view: QingjianKeyboardView) {
        let snapshot = textDocumentProxy.documentContextBeforeInput
        beforeBackspaceSnapshot = snapshot
        keyboardView.setBeforeBackspace(snapshot)
    }

    func keyboardDeleteLine(_ view: QingjianKeyboardView) {
        let remaining = textDocumentProxy.documentContextBeforeInput ?? ""
        beforeBackspaceSnapshot = nil
        let toDelete = keyboardView.applyDeleteLine(remaining: remaining)
        if !toDelete.isEmpty {
            suppressingCompletions = true
            defer { suppressingCompletions = false }
            for _ in 0..<toDelete.count {
                textDocumentProxy.deleteBackward()
            }
        }
    }

    func keyboardDeleteWord(_ view: QingjianKeyboardView) {
        let remaining = textDocumentProxy.documentContextBeforeInput ?? ""
        beforeBackspaceSnapshot = nil
        let toDelete = keyboardView.applyDeleteWord(remaining: remaining)
        if !toDelete.isEmpty {
            suppressingCompletions = true
            defer { suppressingCompletions = false }
            for _ in 0..<toDelete.count {
                textDocumentProxy.deleteBackward()
            }
        }
    }

    func keyboard(_ view: QingjianKeyboardView, deleteDragSteps steps: Int) {
        suppressingCompletions = true
        defer { suppressingCompletions = false }
        for _ in 0..<max(1, steps) {
            let remaining = textDocumentProxy.documentContextBeforeInput ?? ""
            guard let toDelete = keyboardView.applyDeleteDragStep(remaining: remaining) else { break }
            if !toDelete.isEmpty {
                for _ in 0..<toDelete.count {
                    textDocumentProxy.deleteBackward()
                }
            }
        }
    }

    func keyboardEndDeleteDrag(_ view: QingjianKeyboardView) {
        let now = textDocumentProxy.documentContextBeforeInput ?? ""
        beforeBackspaceSnapshot = nil
        keyboardView.finishDeleteDrag(nowBeforeCursor: now)
    }

    func keyboard(_ view: QingjianKeyboardView, deleteBackward count: Int) {
        for _ in 0..<max(1, count) {
            textDocumentProxy.deleteBackward()
        }
    }

    func keyboard(_ view: QingjianKeyboardView, moveCursor delta: Int) {
        beforeBackspaceSnapshot = nil
        moveByCharacters(delta)
    }

    func keyboard(_ view: QingjianKeyboardView, editAction op: UInt8, selecting: Bool) {
        switch op {
        case 0: // Up
            moveCursorUpLine()
        case 1: // Down
            moveCursorDownLine()
        case 2: // Left
            moveByCharacters(-1)
        case 3: // Right
            moveByCharacters(1)
        case 4: // Line start
            moveCursorLineStart()
        case 5: // Line end
            moveCursorLineEnd()
        case 6: // SelectAll（iOS UITextDocumentProxy 不开放程序化全选 API）
            keyboardView.showBanner("iOS 暂不支持键盘直接全选，请长按输入框选择")
        case 7: // Copy
            guard let selected = textDocumentProxy.selectedText, !selected.isEmpty else {
                keyboardView.showBanner("请先在输入框选中文字")
                return
            }
            if hasFullAccess {
                UIPasteboard.general.string = selected
            }
            keyboardView.recordClipboardText(selected)
            keyboardView.showBanner(hasFullAccess ? "已复制到剪贴板" : "已存入键盘历史（开完全访问可写入系统剪贴板）")
        case 8: // Cut
            guard let selected = textDocumentProxy.selectedText, !selected.isEmpty else {
                keyboardView.showBanner("请先在输入框选中文字")
                return
            }
            if hasFullAccess {
                UIPasteboard.general.string = selected
            }
            keyboardView.recordClipboardText(selected)
            textDocumentProxy.deleteBackward()
            keyboardView.showBanner("已剪切")
        case 9: // Paste（仅开启完全访问权限且用户显式点击粘贴时读取系统剪贴板，零解码取原始图片字节）
            guard hasFullAccess else {
                keyboardView.showBanner("请先开启「允许完全访问」以读取系统剪贴板")
                return
            }
            if let text = UIPasteboard.general.string, !text.isEmpty {
                textDocumentProxy.insertText(text)
                keyboardView.recordClipboardText(text)
            } else if let png = UIPasteboard.general.data(forPasteboardType: UTType.png.identifier), !png.isEmpty {
                keyboardView.recordClipboardImage(png, ext: "png")
                keyboardView.showBanner("剪贴板图片已收录，请在输入框长按粘贴")
            } else if let jpg = UIPasteboard.general.data(forPasteboardType: UTType.jpeg.identifier), !jpg.isEmpty {
                keyboardView.recordClipboardImage(jpg, ext: "jpg")
                keyboardView.showBanner("剪贴板图片已收录，请在输入框长按粘贴")
            }
        default:
            break
        }
    }

    func keyboardClearBeforeCursor(_ view: QingjianKeyboardView) {
        let remaining = textDocumentProxy.documentContextBeforeInput ?? ""
        let removed: String
        if let snap = beforeBackspaceSnapshot, !snap.isEmpty, snap.hasPrefix(remaining) {
            removed = snap
        } else {
            removed = remaining
        }
        beforeBackspaceSnapshot = nil
        if !remaining.isEmpty {
            for _ in 0..<remaining.count {
                textDocumentProxy.deleteBackward()
            }
        }
        if !removed.isEmpty {
            keyboardView.offerUndoClear(removed)
        }
    }

    func keyboardInsertNewline(_ view: QingjianKeyboardView) {
        beforeBackspaceSnapshot = nil
        textDocumentProxy.insertText("\n")
    }

    func keyboardAdvanceInputMode(_ view: QingjianKeyboardView) {
        advanceToNextInputMode()
    }

    func keyboard(_ view: QingjianKeyboardView, advanceInputModeWith event: UIEvent?) {
        if let event {
            // 系统原生地球键交互：短按切换下一个输入法，长按弹出输入法选择气泡列表。
            handleInputModeList(from: view, with: event)
        } else {
            advanceToNextInputMode()
        }
    }

    func keyboardHide(_ view: QingjianKeyboardView) {
        dismissKeyboard()
    }

    func keyboardOpenSettings(_ view: QingjianKeyboardView) {
        openHostApp(path: "settings", featureName: "键盘设置")
    }

    func keyboardOpenVoice(_ view: QingjianKeyboardView) {
        if !startInKeyboardVoice(holding: false) {
            keyboardView.settleSession()
            openHostApp(path: "voice", featureName: "语音输入")
        }
    }

    func keyboardVoiceHoldStart(_ view: QingjianKeyboardView) -> Bool {
        // 后台音频待命已开启时直接在键盘内拉起 Rust 语音面板；否则返回 false 让 Rust 无缝回落为空格移光标
        startInKeyboardVoice(holding: true)
    }

    func keyboardVoiceCancel(_ view: QingjianKeyboardView) {
        stopInKeyboardVoice(sendCancel: true, clearMarked: true)
    }

    func keyboard(_ view: QingjianKeyboardView, voiceFinishAct act: Bool, hide: Bool) {
        guard let sid = voiceSessionId else { return }
        voiceAfterAct = act
        voiceAfterHide = hide
        keyboardView.setVoiceRecognizing(true)
        VoiceRelayIPC.sendFinish(sessionId: sid)
    }

    private func currentVoiceActionLabel() -> String {
        switch textDocumentProxy.returnKeyType {
        case .send: return "发送"
        case .search: return "搜索"
        case .go: return "前往"
        case .next: return "下一项"
        default: return "完成"
        }
    }

    private func startInKeyboardVoice(holding: Bool) -> Bool {
        guard hasFullAccess, VoiceRelayIPC.isRelayAlive() else { return false }
        stopInKeyboardVoice(sendCancel: false, clearMarked: false)
        keyboardView.settleSession()
        let sid = UUID().uuidString
        voiceSessionId = sid
        voiceAfterAct = false
        voiceAfterHide = false
        voiceLastSeq = 0
        voiceLastPartial = ""
        keyboardView.openVoicePanel(holding: holding, actionLabel: currentVoiceActionLabel())
        VoiceRelayIPC.sendStart(sessionId: sid)

        voicePollTimer?.invalidate()
        voicePollTimer = Timer.scheduledTimer(withTimeInterval: 0.06, repeats: true) { [weak self] _ in
            self?.pollVoiceRelayState()
        }
        return true
    }

    private func pollVoiceRelayState() {
        guard let sid = voiceSessionId else {
            stopInKeyboardVoice(sendCancel: false, clearMarked: false)
            return
        }
        if !VoiceRelayIPC.isRelayAlive() {
            stopInKeyboardVoice(sendCancel: false, clearMarked: true)
            keyboardView.showBanner("后台语音待命已过期，请再点麦克风重新开启")
            return
        }
        let snap = VoiceRelayIPC.readSnapshot()
        guard snap.sessionId == sid else { return }

        if snap.state == "recording" {
            keyboardView.pushVoiceLevel(snap.level)
            if snap.partialText != voiceLastPartial {
                voiceLastPartial = snap.partialText
                if snap.partialText.isEmpty {
                    textDocumentProxy.setMarkedText("", selectedRange: NSRange(location: 0, length: 0))
                    textDocumentProxy.unmarkText()
                } else {
                    textDocumentProxy.setMarkedText(
                        snap.partialText,
                        selectedRange: NSRange(location: (snap.partialText as NSString).length, length: 0)
                    )
                }
            }
            return
        }

        guard snap.seq != voiceLastSeq else { return }
        voiceLastSeq = snap.seq

        switch snap.state {
        case "recognizing":
            keyboardView.setVoiceRecognizing(true)
        case "final":
            let act = voiceAfterAct
            let hide = voiceAfterHide
            let hadPartial = !voiceLastPartial.isEmpty
            stopInKeyboardVoice(sendCancel: false, clearMarked: false)
            let trimmed = snap.finalText.trimmingCharacters(in: .whitespacesAndNewlines)
            if !trimmed.isEmpty {
                let committed = keyboardView.commitVoiceText(trimmed)
                if hadPartial {
                    let utf16Len = committed.utf16.count
                    textDocumentProxy.setMarkedText(committed, selectedRange: NSRange(location: utf16Len, length: 0))
                    textDocumentProxy.unmarkText()
                    if act || hide {
                        DispatchQueue.main.async { [weak self] in
                            guard let self else { return }
                            if act {
                                self.textDocumentProxy.insertText("\n")
                            }
                            if hide {
                                self.dismissKeyboard()
                            }
                        }
                    }
                } else {
                    textDocumentProxy.insertText(committed)
                    if act {
                        textDocumentProxy.insertText("\n")
                    }
                    if hide {
                        dismissKeyboard()
                    }
                }
            } else {
                textDocumentProxy.setMarkedText("", selectedRange: NSRange(location: 0, length: 0))
                textDocumentProxy.unmarkText()
                keyboardView.showBanner("没有听到清晰语音")
            }
        case "error":
            stopInKeyboardVoice(sendCancel: false, clearMarked: true)
            if !snap.errorText.isEmpty {
                keyboardView.showBanner(snap.errorText)
            }
        case "cancelled":
            stopInKeyboardVoice(sendCancel: false, clearMarked: true)
        default:
            break
        }
    }

    func stopInKeyboardVoice(sendCancel: Bool, clearMarked: Bool) {
        voicePollTimer?.invalidate()
        voicePollTimer = nil
        if let sid = voiceSessionId {
            if sendCancel {
                VoiceRelayIPC.sendCancel(sessionId: sid)
            }
            voiceSessionId = nil
            keyboardView.closeVoicePanel()
        }
        if clearMarked && !voiceLastPartial.isEmpty {
            textDocumentProxy.setMarkedText("", selectedRange: NSRange(location: 0, length: 0))
            textDocumentProxy.unmarkText()
        }
        voiceLastPartial = ""
        voiceAfterAct = false
        voiceAfterHide = false
    }

    func keyboardOpenTranslate(_ view: QingjianKeyboardView) {
        openHostApp(path: "cloud", featureName: "云端大模型配置")
    }

    func keyboard(_ view: QingjianKeyboardView, openClipboardPhrasesFirst: Bool) {
        keyboardView.refreshClipboard()
    }

    func keyboardClipboardChanged(_ view: QingjianKeyboardView) {
        SharedStore.postDarwinNotification(SharedStore.darwinClipboardChangedName)
    }

    func keyboard(_ view: QingjianKeyboardView, didChangeHeightPercent percent: Int, commit: Bool) {
        updateKeyboardHeight(percent: percent)
    }

    func keyboard(_ view: QingjianKeyboardView, didChangeExtraTopHeight extraPt: CGFloat) {
        guard abs(extraTopHeightPt - extraPt) > 0.5 else { return }
        extraTopHeightPt = extraPt
        updateKeyboardHeight(percent: currentHeightPercent)
    }

    func keyboard(_ view: QingjianKeyboardView, copyToClipboard text: String) {
        if hasFullAccess {
            UIPasteboard.general.string = text
        }
        let skipHistory = SharedStore.verificationClipboard
            && (SharedStore.detectOtp(in: text)?.contextual == true)
        if SharedStore.recordClipboard && !skipHistory {
            keyboardView.recordClipboardText(text)
        }
        keyboardView.showBanner(hasFullAccess ? "已复制" : "已存入键盘剪贴板")
    }
}
