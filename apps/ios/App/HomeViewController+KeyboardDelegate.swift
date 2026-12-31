#if DEBUG
// 试打区里内嵌键盘的回调：上屏、组句、删除、光标、语音与面板跳转。

import AVFoundation
import Photos
import Speech
import UIKit
import UniformTypeIdentifiers

extension HomeViewController {
    // MARK: - QingjianKeyboardDelegate

    func keyboard(_ view: QingjianKeyboardView, commitText text: String) {
        beforeBackspaceSnapshot = nil
        clearEditSelectionTracking()
        textView.insertText(text)
    }

    func keyboard(_ view: QingjianKeyboardView, commitMarkedText text: String) {
        beforeBackspaceSnapshot = nil
        clearEditSelectionTracking()
        let utf16Len = text.utf16.count
        textView.setMarkedText(text, selectedRange: NSRange(location: utf16Len, length: 0))
        textView.unmarkText()
    }

    func keyboard(_ view: QingjianKeyboardView, setMarkedText text: String) {
        let utf16Len = text.utf16.count
        textView.setMarkedText(text, selectedRange: NSRange(location: utf16Len, length: 0))
    }

    func keyboardClearMarkedText(_ view: QingjianKeyboardView) {
        textView.setMarkedText("", selectedRange: NSRange(location: 0, length: 0))
        textView.unmarkText()
    }

    func keyboard(_ view: QingjianKeyboardView, skipCloser closer: String) {
        beforeBackspaceSnapshot = nil
        clearEditSelectionTracking()
        let after = textAfterCursorInTextView()
        if after.hasPrefix(closer) {
            moveCursorByUtf16Offset(closer.utf16.count)
        } else {
            textView.insertText(closer)
        }
    }

    func keyboard(_ view: QingjianKeyboardView, deletePairOpen open: String, close: String) {
        clearEditSelectionTracking()
        if textView.selectedRange.length > 0 {
            textView.deleteBackward()
            return
        }
        let before = textBeforeCursorInTextView()
        let after = textAfterCursorInTextView()
        if before.hasSuffix(open) && after.hasPrefix(close) {
            moveCursorByUtf16Offset(close.utf16.count)
            for _ in 0..<(open.count + close.count) {
                textView.deleteBackward()
            }
        } else {
            textView.deleteBackward()
        }
    }

    func keyboardPrepareBackspace(_ view: QingjianKeyboardView) {
        let snapshot = textBeforeCursorInTextView()
        beforeBackspaceSnapshot = snapshot
        view.setBeforeBackspace(snapshot)
    }

    func keyboardDeleteLine(_ view: QingjianKeyboardView) {
        let remaining = textBeforeCursorInTextView()
        beforeBackspaceSnapshot = nil
        let toDelete = view.applyDeleteLine(remaining: remaining)
        if !toDelete.isEmpty {
            clearEditSelectionTracking()
            suppressingCompletions = true
            defer { suppressingCompletions = false }
            for _ in 0..<toDelete.count {
                textView.deleteBackward()
            }
        }
    }

    func keyboardDeleteWord(_ view: QingjianKeyboardView) {
        let remaining = textBeforeCursorInTextView()
        beforeBackspaceSnapshot = nil
        let toDelete = view.applyDeleteWord(remaining: remaining)
        if !toDelete.isEmpty {
            clearEditSelectionTracking()
            suppressingCompletions = true
            defer { suppressingCompletions = false }
            for _ in 0..<toDelete.count {
                textView.deleteBackward()
            }
        }
    }

    func keyboard(_ view: QingjianKeyboardView, deleteDragSteps steps: Int) {
        clearEditSelectionTracking()
        suppressingCompletions = true
        defer { suppressingCompletions = false }
        for _ in 0..<max(1, steps) {
            let remaining = textBeforeCursorInTextView()
            guard let toDelete = view.applyDeleteDragStep(remaining: remaining) else { break }
            if !toDelete.isEmpty {
                for _ in 0..<toDelete.count {
                    textView.deleteBackward()
                }
            }
        }
    }

    func keyboardEndDeleteDrag(_ view: QingjianKeyboardView) {
        let now = textBeforeCursorInTextView()
        beforeBackspaceSnapshot = nil
        view.finishDeleteDrag(nowBeforeCursor: now)
    }

    func keyboard(_ view: QingjianKeyboardView, deleteBackward count: Int) {
        clearEditSelectionTracking()
        for _ in 0..<max(1, count) {
            textView.deleteBackward()
        }
    }

    private func moveCursorByUtf16Offset(_ utf16Offset: Int) {
        guard utf16Offset != 0,
              let selected = textView.selectedTextRange,
              let next = textView.position(from: selected.end, offset: utf16Offset) else {
            return
        }
        textView.selectedTextRange = textView.textRange(from: next, to: next)
    }

    func keyboard(_ view: QingjianKeyboardView, moveCursor delta: Int) {
        beforeBackspaceSnapshot = nil
        clearEditSelectionTracking()
        guard let selected = textView.selectedTextRange else { return }
        let utf16Off = utf16Delta(from: selected.end, byCharacters: delta)
        moveCursorByUtf16Offset(utf16Off)
    }

    func keyboard(_ view: QingjianKeyboardView, editAction op: UInt8, selecting: Bool) {
        let applyMove: ((UITextPosition) -> Int) -> Void = { [weak self] computeUtf16 in
            guard let self, let cur = self.textView.selectedTextRange else { return }
            let anchor: UITextPosition
            let focus: UITextPosition
            if selecting {
                anchor = self.editSelectionAnchor ?? cur.start
                focus = self.editSelectionFocus ?? cur.end
            } else {
                self.clearEditSelectionTracking()
                anchor = cur.end
                focus = cur.end
            }
            let utf16Off = computeUtf16(focus)
            let nextFocus: UITextPosition
            if utf16Off == 0 {
                nextFocus = focus
            } else if let pos = self.textView.position(from: focus, offset: utf16Off) {
                nextFocus = pos
            } else {
                nextFocus = utf16Off < 0 ? self.textView.beginningOfDocument : self.textView.endOfDocument
            }
            self.updatingSelectionProgrammatically = true
            defer { self.updatingSelectionProgrammatically = false }
            if selecting {
                self.editSelectionAnchor = anchor
                self.editSelectionFocus = nextFocus
                if self.textView.compare(anchor, to: nextFocus) == .orderedDescending {
                    self.textView.selectedTextRange = self.textView.textRange(from: nextFocus, to: anchor)
                } else {
                    self.textView.selectedTextRange = self.textView.textRange(from: anchor, to: nextFocus)
                }
            } else {
                self.textView.selectedTextRange = self.textView.textRange(from: nextFocus, to: nextFocus)
            }
        }

        switch op {
        case 0: // Up
            applyMove { focus in
                let before = self.textBefore(position: focus)
                let chars = Array(before)
                guard let br = chars.lastIndex(of: "\n") else { return -before.utf16.count }
                let col = chars.count - 1 - br
                let prevStart = chars[..<br].lastIndex(of: "\n").map { $0 + 1 } ?? 0
                let targetIdx = prevStart + min(col, br - prevStart)
                return -String(chars[targetIdx..<chars.count]).utf16.count
            }
        case 1: // Down
            applyMove { focus in
                let beforeChars = Array(self.textBefore(position: focus))
                let col = beforeChars.lastIndex(of: "\n").map { beforeChars.count - 1 - $0 } ?? beforeChars.count
                let after = self.textAfter(position: focus)
                let afterChars = Array(after)
                guard let br = afterChars.firstIndex(of: "\n") else { return after.utf16.count }
                let nextStart = br + 1
                let nextEnd = afterChars[nextStart...].firstIndex(of: "\n") ?? afterChars.count
                let targetCount = nextStart + min(col, nextEnd - nextStart)
                return String(afterChars[0..<targetCount]).utf16.count
            }
        case 2: // Left
            applyMove { focus in self.utf16Delta(from: focus, byCharacters: -1) }
        case 3: // Right
            applyMove { focus in self.utf16Delta(from: focus, byCharacters: 1) }
        case 4: // Line start
            applyMove { focus in
                let chars = Array(self.textBefore(position: focus))
                let startIdx = chars.lastIndex(of: "\n").map { $0 + 1 } ?? 0
                return -String(chars[startIdx..<chars.count]).utf16.count
            }
        case 5: // Line end
            applyMove { focus in
                let chars = Array(self.textAfter(position: focus))
                let endIdx = chars.firstIndex(of: "\n") ?? chars.count
                return String(chars[0..<endIdx]).utf16.count
            }
        case 6:
            clearEditSelectionTracking()
            textView.selectAll(nil)
        case 7:
            textView.copy(nil)
            if let copied = UIPasteboard.general.string, !copied.isEmpty {
                embeddedKeyboard.recordClipboardText(copied)
            }
        case 8:
            clearEditSelectionTracking()
            textView.cut(nil)
            if let copied = UIPasteboard.general.string, !copied.isEmpty {
                embeddedKeyboard.recordClipboardText(copied)
            }
        case 9:
            clearEditSelectionTracking()
            if let text = UIPasteboard.general.string, !text.isEmpty {
                textView.insertText(text)
                embeddedKeyboard.recordClipboardText(text)
            } else if let png = UIPasteboard.general.data(forPasteboardType: UTType.png.identifier), !png.isEmpty {
                embeddedKeyboard.recordClipboardImage(png, ext: "png")
                embeddedKeyboard.showBanner("剪贴板图片已收录")
            } else if let jpg = UIPasteboard.general.data(forPasteboardType: UTType.jpeg.identifier), !jpg.isEmpty {
                embeddedKeyboard.recordClipboardImage(jpg, ext: "jpg")
                embeddedKeyboard.showBanner("剪贴板图片已收录")
            }
        default:
            break
        }
    }

    func keyboardClearBeforeCursor(_ view: QingjianKeyboardView) {
        clearEditSelectionTracking()
        let remaining = textBeforeCursorInTextView()
        let removed: String
        if let snap = beforeBackspaceSnapshot, !snap.isEmpty, snap.hasPrefix(remaining) {
            removed = snap
        } else {
            removed = remaining
        }
        beforeBackspaceSnapshot = nil
        if let selected = textView.selectedTextRange,
           let range = textView.textRange(from: textView.beginningOfDocument, to: selected.start) {
            textView.replace(range, withText: "")
        } else {
            textView.text = ""
        }
        if !removed.isEmpty {
            embeddedKeyboard.offerUndoClear(removed)
        }
    }

    func keyboardInsertNewline(_ view: QingjianKeyboardView) {
        beforeBackspaceSnapshot = nil
        clearEditSelectionTracking()
        textView.insertText("\n")
    }

    func keyboardAdvanceInputMode(_ view: QingjianKeyboardView) {
        textView.becomeFirstResponder()
    }

    func keyboardOpenSettings(_ view: QingjianKeyboardView) {
        openFullSettings()
    }

    func keyboardOpenVoice(_ view: QingjianKeyboardView) {
        startInlineRustVoice(holding: false)
    }

    func keyboardVoiceHoldStart(_ view: QingjianKeyboardView) -> Bool {
        startInlineRustVoice(holding: true)
    }

    func keyboardVoiceCancel(_ view: QingjianKeyboardView) {
        cancelInlineRustVoice()
    }

    func keyboard(_ view: QingjianKeyboardView, voiceFinishAct act: Bool, hide: Bool) {
        guard inlineVoiceActive else { return }
        inlineVoiceAfterAct = act
        inlineVoiceAfterHide = hide
        embeddedKeyboard.setVoiceRecognizing(true)
        inlineVoiceManager.finish()
    }

    @discardableResult
    private func startInlineRustVoice(holding: Bool) -> Bool {
        embeddedKeyboard.settleSession()
        inlineVoiceManager.cancel()
        inlineVoiceActive = true
        inlineVoiceAfterAct = false
        inlineVoiceAfterHide = false

        inlineVoiceManager.onLevel = { [weak self] level in
            guard let self, self.inlineVoiceActive else { return }
            self.embeddedKeyboard.pushVoiceLevel(level)
        }
        inlineVoiceManager.onPartial = { [weak self] text in
            guard let self, self.inlineVoiceActive else { return }
            if text.isEmpty {
                self.keyboardClearMarkedText(self.embeddedKeyboard)
            } else {
                self.keyboard(self.embeddedKeyboard, setMarkedText: text)
            }
        }
        inlineVoiceManager.onFinal = { [weak self] text in
            guard let self, self.inlineVoiceActive else { return }
            let act = self.inlineVoiceAfterAct
            self.inlineVoiceActive = false
            self.embeddedKeyboard.closeVoicePanel()
            let trimmed = text.trimmingCharacters(in: .whitespacesAndNewlines)
            if !trimmed.isEmpty {
                let committed = self.embeddedKeyboard.commitVoiceText(trimmed)
                self.keyboard(self.embeddedKeyboard, commitMarkedText: committed)
                if act {
                    self.keyboardInsertNewline(self.embeddedKeyboard)
                }
            } else {
                self.keyboardClearMarkedText(self.embeddedKeyboard)
                self.embeddedKeyboard.showBanner("没有听到清晰语音")
            }
        }
        inlineVoiceManager.onError = { [weak self] msg in
            guard let self else { return }
            self.inlineVoiceActive = false
            self.embeddedKeyboard.closeVoicePanel()
            self.keyboardClearMarkedText(self.embeddedKeyboard)
            self.embeddedKeyboard.showBanner(msg)
        }

        embeddedKeyboard.openVoicePanel(holding: holding, actionLabel: "发送")
        inlineVoiceManager.start()
        return true
    }

    private func cancelInlineRustVoice() {
        guard inlineVoiceActive else { return }
        inlineVoiceActive = false
        inlineVoiceManager.cancel()
        embeddedKeyboard.closeVoicePanel()
        keyboardClearMarkedText(embeddedKeyboard)
    }

    func keyboardOpenTranslate(_ view: QingjianKeyboardView) {
        openCloudSettings()
    }

    func keyboardClipboardChanged(_ view: QingjianKeyboardView) {
        ClipboardSyncManager.shared.notifyLocalChanged()
    }

    func keyboard(_ view: QingjianKeyboardView, didSetSetting key: String, value: String) {
        if key == "traditional" {
            traditionalSwitch.isOn = (value == "true" || value == "1")
        } else if key == "theme" {
            themeControl.selectedSegmentIndex = quickThemeIds.firstIndex(of: value) ?? UISegmentedControl.noSegment
        }
    }

    func keyboard(_ view: QingjianKeyboardView, didChangeHeightPercent percent: Int, commit: Bool) {
        updateEmbeddedHeight(percent: percent)
    }

    func keyboard(_ view: QingjianKeyboardView, didChangeExtraTopHeight extraPt: CGFloat) {
        guard abs(extraTopHeightPt - extraPt) > 0.5 else { return }
        extraTopHeightPt = extraPt
        updateEmbeddedHeight(percent: currentHeightPercent)
    }

    func keyboard(_ view: QingjianKeyboardView, copyToClipboard text: String) {
        UIPasteboard.general.string = text
        embeddedKeyboard.recordClipboardText(text)
        embeddedKeyboard.showBanner("已复制")
    }

    func keyboard(_ view: QingjianKeyboardView, commitImagePath path: String) {
        let url = URL(fileURLWithPath: path)
        guard let data = try? Data(contentsOf: url, options: .mappedIfSafe), !data.isEmpty else { return }
        let utType = UTType(filenameExtension: url.pathExtension)?.identifier ?? UTType.png.identifier
        UIPasteboard.general.setData(data, forPasteboardType: utType)
        embeddedKeyboard.showBanner("图片已复制，请长按输入框粘贴")
    }

    func keyboard(_ view: QingjianKeyboardView, saveImagePath path: String) {
        let url = URL(fileURLWithPath: path)
        guard FileManager.default.fileExists(atPath: path) else { return }
        PHPhotoLibrary.requestAuthorization(for: .addOnly) { [weak self] status in
            guard status == .authorized || status == .limited else {
                DispatchQueue.main.async {
                    self?.embeddedKeyboard.showBanner("请在系统设置中允许「青简」添加照片")
                }
                return
            }
            PHPhotoLibrary.shared().performChanges({
                let req = PHAssetCreationRequest.forAsset()
                req.addResource(with: .photo, fileURL: url, options: nil)
            }) { success, _ in
                DispatchQueue.main.async {
                    self?.embeddedKeyboard.showBanner(success ? "已保存到相册" : "保存相册失败")
                }
            }
        }
    }

    func keyboard(_ view: QingjianKeyboardView, didUpdateTelemetry telemetry: KeyboardTelemetry) {
        statusLabel.text = String(
            format: "帧 %.2fms (脏 %.0f%%) · 内存 %.1f/%.1f MB",
            telemetry.lastRenderMs,
            telemetry.dirtyRatioPct,
            telemetry.currentFootprintMB,
            telemetry.peakFootprintMB
        )
    }
}
#endif
