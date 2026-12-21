// 内联剪贴板 / 常用语编辑浮条与图片预览。

import CoreGraphics
import ImageIO
import QuartzCore
import UIKit

extension QingjianKeyboardView {
    // MARK: - 内联剪贴板 / 常用语编辑浮条 & 图片预览

    private func resetInlineComposing() {
        guard let h = handle else { return }
        qj_mobile_reset(h)
        lastMarkedPreedit = ""
        renderIfNeeded(force: false)
    }

    func openClipEditor(handle: OpaquePointer, index: UInt32, initialText: String) {
        closeInlineEditor(reopenPanel: nil)
        dismissImagePreview()
        _ = qj_mobile_close_panel(handle)
        qj_mobile_reset(handle)
        if !lastMarkedPreedit.isEmpty {
            lastMarkedPreedit = ""
            delegate?.keyboardClearMarkedText(self)
        }
        let editor = InlineEditorOverlay(clipIndex: index, initialText: initialText)
        editor.onBeforeFieldChange = { [weak self] in
            self?.resetInlineComposing()
        }
        editor.onBeforeSave = { [weak self] in
            self?.settleSession()
        }
        editor.onCancel = { [weak self] in
            self?.closeInlineEditor(reopenPanel: false)
        }
        editor.onSaveClip = { [weak self] idx, editedText in
            guard let self, let h = self.handle else { return }
            _ = editedText.withCString { cStr in
                qj_mobile_update_clip(h, idx, cStr)
            }
            self.delegate?.keyboardClipboardChanged(self)
            self.closeInlineEditor(reopenPanel: false)
        }
        mountInlineEditor(editor)
    }

    func openPhraseEditor(handle: OpaquePointer, indexPlusOne: UInt32, fallbackGroup: String) {
        closeInlineEditor(reopenPanel: nil)
        dismissImagePreview()
        _ = qj_mobile_close_panel(handle)
        qj_mobile_reset(handle)
        if !lastMarkedPreedit.isEmpty {
            lastMarkedPreedit = ""
            delegate?.keyboardClearMarkedText(self)
        }

        var seedText = ""
        var seedGroup = fallbackGroup
        var seedCode = ""
        var groups: [String] = []
        var outLen: Int = 0
        if let ptr = qj_mobile_phrase_editor_json(handle, indexPlusOne, &outLen), outLen > 0 {
            let data = Data(bytes: ptr, count: outLen)
            if let decoded = try? JSONDecoder().decode(RawPhraseEditorSeed.self, from: data) {
                seedText = decoded.text
                if indexPlusOne > 0 && !decoded.group.isEmpty {
                    seedGroup = decoded.group
                } else if seedGroup.isEmpty {
                    seedGroup = decoded.group
                }
                seedCode = decoded.code
                groups = decoded.groups
            }
        }

        let editor = InlineEditorOverlay(
            phraseIndexPlusOne: indexPlusOne,
            initialText: seedText,
            initialGroup: seedGroup,
            initialCode: seedCode,
            groups: groups
        )
        editor.onBeforeFieldChange = { [weak self] in
            self?.resetInlineComposing()
        }
        editor.onBeforeSave = { [weak self] in
            self?.settleSession()
        }
        editor.onCodeModeChanged = { [weak self] enabled in
            guard let self, let h = self.handle else { return }
            qj_mobile_set_code_input_mode(h, enabled ? 1 : 0)
            self.renderIfNeeded(force: false)
        }
        editor.onCancel = { [weak self] in
            self?.closeInlineEditor(reopenPanel: true)
        }
        editor.onSavePhrase = { [weak self] idxPlusOne, text, group, code in
            guard let self, let h = self.handle else { return }
            let trimmed = text.trimmingCharacters(in: .whitespacesAndNewlines)
            if !trimmed.isEmpty {
                _ = trimmed.withCString { textCStr in
                    group.withCString { groupCStr in
                        code.withCString { codeCStr in
                            qj_mobile_save_phrase(h, idxPlusOne, textCStr, groupCStr, codeCStr)
                        }
                    }
                }
            }
            self.closeInlineEditor(reopenPanel: true)
        }
        mountInlineEditor(editor)
    }

    private func mountInlineEditor(_ editor: InlineEditorOverlay) {
        closeTranslateBar(clearMarked: true)
        inlineEditor = editor
        addSubview(editor)
        if let h = handle {
            qj_mobile_set_metered(h, 0)
        }
        delegate?.keyboard(self, didChangeExtraTopHeight: editor.preferredHeightPt)
        setNeedsLayout()
        layoutIfNeeded()
        renderIfNeeded(force: true)
    }

    /// 关闭内联编辑浮条；`reopenPanel`: `nil` 仅关闭，`false` 重开剪贴板页签，`true` 重开常用语页签。
    func closeInlineEditor(reopenPanel: Bool?) {
        guard let editor = inlineEditor else { return }
        editor.removeFromSuperview()
        inlineEditor = nil
        if let h = handle {
            qj_mobile_set_code_input_mode(h, 0)
            qj_mobile_set_metered(h, 1)
            qj_mobile_reset(h)
            if let phrasesFirst = reopenPanel {
                qj_mobile_open_clipboard_panel(h, phrasesFirst ? 1 : 0)
            }
        }
        lastMarkedPreedit = ""
        delegate?.keyboard(self, didChangeExtraTopHeight: extraTopHeightPt)
        setNeedsLayout()
        if reopenPanel != nil {
            renderIfNeeded(force: true)
        }
    }

    func openTranslateBar() {
        if translateBar != nil {
            closeTranslateBar(clearMarked: true)
            return
        }
        closeInlineEditor(reopenPanel: nil)
        dismissImagePreview()
        if let h = handle {
            qj_mobile_close_panel(h)
            qj_mobile_set_metered(h, 0)
        }
        let bar = TranslateBarOverlay(isDark: isDarkAppearance)
        bar.onLiveTranslation = { [weak self] translated in
            guard let self else { return }
            if translated.isEmpty {
                self.delegate?.keyboardClearMarkedText(self)
            } else {
                self.delegate?.keyboard(self, setMarkedText: translated)
            }
        }
        bar.onCommit = { [weak self] text in
            guard let self else { return }
            self.closeTranslateBar(clearMarked: false)
            self.delegate?.keyboard(self, commitText: text)
        }
        bar.onCancel = { [weak self] in
            self?.closeTranslateBar(clearMarked: true)
        }
        bar.onNotice = { [weak self] msg in
            self?.showBanner(msg)
        }
        translateBar = bar
        addSubview(bar)
        delegate?.keyboard(self, didChangeExtraTopHeight: TranslateBarOverlay.barHeight)
        setNeedsLayout()
        layoutIfNeeded()
        renderIfNeeded(force: true)
    }

    func closeTranslateBar(clearMarked: Bool) {
        guard let bar = translateBar else { return }
        CloudService.shared.cancelTranslate()
        bar.removeFromSuperview()
        translateBar = nil
        if clearMarked {
            delegate?.keyboardClearMarkedText(self)
        }
        if let h = handle {
            qj_mobile_set_metered(h, 1)
            qj_mobile_reset(h)
        }
        lastMarkedPreedit = ""
        delegate?.keyboard(self, didChangeExtraTopHeight: extraTopHeightPt)
        setNeedsLayout()
        renderIfNeeded(force: false)
    }

    func showImagePreview(path: String) {
        dismissImagePreview()
        let scale = max(1.0, effectiveScale)
        let maxPx = Int(max(bounds.width, bounds.height) * scale)
        let overlay = ImagePreviewOverlay(path: path, maxPixelSize: min(960, max(320, maxPx)))
        overlay.frame = CGRect(
            x: 0,
            y: surfaceTopOffsetPt,
            width: bounds.width,
            height: max(1.0, bounds.height - surfaceTopOffsetPt)
        )
        overlay.onClose = { [weak self] in
            self?.dismissImagePreview()
        }
        overlay.onSave = { [weak self] imgPath in
            guard let self else { return }
            self.delegate?.keyboard(self, saveImagePath: imgPath)
        }
        overlay.onCopy = { [weak self] imgPath in
            guard let self else { return }
            self.delegate?.keyboard(self, commitImagePath: imgPath)
            self.dismissImagePreview()
            if let handle = self.handle, qj_mobile_close_panel(handle) != 0 {
                self.renderIfNeeded(force: false)
            }
        }
        addSubview(overlay)
        imagePreviewOverlay = overlay
    }

    func dismissImagePreview() {
        imagePreviewOverlay?.removeFromSuperview()
        imagePreviewOverlay = nil
    }
}
