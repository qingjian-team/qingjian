// 顶部自绘浮条（常用语编辑条、快捷翻译条）的薄壳桥接与图片预览。

import CoreGraphics
import ImageIO
import QuartzCore
import UIKit

extension QingjianKeyboardView {
    // MARK: - Rust 自绘顶部浮条桥接

    func applyExtraTopHeight(_ heightPt: CGFloat) {
        let next = max(0.0, heightPt)
        guard abs(cachedExtraTopHeightPt - next) > 0.5 else { return }
        cachedExtraTopHeightPt = next
        delegate?.keyboard(self, didChangeExtraTopHeight: next)
        setNeedsLayout()
        layoutIfNeeded()
    }

    func openTranslateBarInRust(handle: OpaquePointer) {
        dismissImagePreview()
        let src = SharedStore.translateSourceLang
        let tgt = SharedStore.translateTargetLang
        let count = src.withCString { sStr in
            tgt.withCString { tStr in
                qj_mobile_open_translate_bar(handle, sStr, tStr)
            }
        }
        if count > 0 {
            let committed = drainCommands(handle: handle)
            syncMarkedText(handle: handle, committed: committed)
        }
        renderIfNeeded(force: true)
    }

    func handleTranslateRequest(payload: String) {
        let parts = payload.split(separator: "\t", maxSplits: 3, omittingEmptySubsequences: false)
        guard parts.count == 4, let seq = UInt64(parts[0]) else { return }
        let source = String(parts[1])
        let target = String(parts[2])
        let text = String(parts[3])
        guard !text.isEmpty else { return }
        CloudService.shared.translate(text: text, sourceLanguage: source, targetLanguage: target) { [weak self] result in
            guard let self, let h = self.handle else { return }
            let changed: UInt8
            switch result {
            case .success(let translated):
                changed = translated.withCString { cStr in
                    qj_mobile_set_translate_result(h, seq, cStr)
                }
            case .failure(let error):
                let msg = error.localizedDescription
                changed = msg.withCString { cStr in
                    qj_mobile_set_translate_error(h, seq, cStr)
                }
            }
            if changed != 0 {
                self.syncMarkedText(handle: h, committed: false)
                self.renderIfNeeded(force: false)
            }
        }
    }

    // MARK: - 剪贴板图片预览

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
