// 真机自动化验收用的只读钩子（仅 Debug 编译）。

import CoreGraphics
import ImageIO
import QuartzCore
import UIKit

#if DEBUG
extension QingjianKeyboardView {
    // MARK: - 真机自动化对齐验收钩子（仅 Debug 编译）

    var debugHasBanner: Bool {
        guard let h = handle else { return false }
        return qj_mobile_has_notice(h) != 0
    }
    var debugBannerText: String? {
        guard let h = handle else { return nil }
        var len: Int = 0
        guard let ptr = qj_mobile_notice_text(h, &len), len > 0 else { return nil }
        return String(decoding: UnsafeBufferPointer(start: ptr, count: len), as: UTF8.self)
    }
    var debugHasInlineEditor: Bool {
        guard let h = handle else { return false }
        return qj_mobile_has_top_bar(h) != 0
    }
    var debugHasImagePreview: Bool {
        guard let h = handle else { return false }
        return qj_mobile_has_image_preview(h) != 0
    }
    var debugClipThumbCount: Int {
        guard let h = handle else { return 0 }
        return Int(qj_mobile_clip_thumb_cache_count(h))
    }
    var debugClipThumbCacheCount: Int { debugClipThumbCount }
    var debugLastMarkedPreedit: String { lastMarkedPreedit }
    var debugEffectiveScale: CGFloat { effectiveScale }

    var debugSurfaceSizePx: (UInt32, UInt32) {
        guard let h = handle else { return (0, 0) }
        let fv = qj_mobile_frame_view(h)
        return (fv.width, fv.height)
    }

    func debugIsResizing() -> Bool {
        guard let h = handle else { return false }
        return qj_mobile_is_resizing(h) != 0
    }

    func debugHasOpenPanel() -> Bool {
        guard let h = handle else { return false }
        return qj_mobile_has_open_panel(h) != 0
    }

    func debugSendTouch(
        pointerId: UInt64,
        phase: QjTouchPhase,
        xPx: Float,
        yPx: Float,
        timeMs: UInt64
    ) -> QjTouchResult {
        guard let h = handle else { return QjTouchResult() }
        let res = qj_mobile_touch(h, pointerId, phase, xPx, yPx, timeMs)
        let committed = drainCommands(handle: h)
        syncMarkedText(handle: h, committed: committed)
        if res.needs_render != 0 {
            renderIfNeeded(force: false)
        }
        return res
    }

    func debugTick(nowMs: UInt64) -> QjTouchResult {
        guard let h = handle else { return QjTouchResult() }
        let res = qj_mobile_tick(h, nowMs)
        let committed = drainCommands(handle: h)
        syncMarkedText(handle: h, committed: committed)
        if res.needs_render != 0 {
            renderIfNeeded(force: false)
        }
        return res
    }

    func debugNodeRects() -> [(label: String, role: String, x: Float, y: Float, w: Float, h: Float)] {
        guard let h = handle else { return [] }
        var outLen: Int = 0
        guard let ptr = qj_mobile_accessibility_json(h, &outLen), outLen > 0 else { return [] }
        let data = Data(bytes: ptr, count: outLen)
        guard let nodes = try? JSONDecoder().decode([RawAccessibilityNode].self, from: data) else {
            return []
        }
        return nodes.map { ($0.label, $0.role, $0.x, $0.y, $0.width, $0.height) }
    }

    func debugNodeCenter(label: String, role: String? = nil) -> (Float, Float)? {
        guard let n = debugNodeRects().first(where: { $0.label == label && (role == nil || $0.role == role) }) else {
            return nil
        }
        return (n.x + n.w * 0.5, n.y + n.h * 0.5)
    }

    @discardableResult
    func debugTapNode(label: String, role: String? = nil, timeMs: UInt64) -> Bool {
        guard let pt = debugNodeCenter(label: label, role: role) else { return false }
        _ = debugSendTouch(pointerId: 101, phase: QjTouchPhase(QJ_TOUCH_DOWN), xPx: pt.0, yPx: pt.1, timeMs: timeMs)
        _ = debugSendTouch(pointerId: 101, phase: QjTouchPhase(QJ_TOUCH_UP), xPx: pt.0, yPx: pt.1, timeMs: timeMs + 25)
        return true
    }

    func debugOpenClipboardPanel(phrasesFirst: Bool) {
        guard let h = handle else { return }
        qj_mobile_open_clipboard_panel(h, phrasesFirst ? 1 : 0)
        renderIfNeeded(force: true)
    }

    func debugClosePanel() {
        guard let h = handle else { return }
        _ = qj_mobile_close_panel(h)
        renderIfNeeded(force: true)
    }

    func debugResizeDrag(deltaPx: Float, done: Bool) {
        guard let h = handle else { return }
        if qj_mobile_on_resize_drag(h, deltaPx, done ? 1 : 0) > 0 {
            _ = drainCommands(handle: h)
        }
        renderIfNeeded(force: false)
    }

    func debugOpenClipEditor(index: UInt32, text: String) {
        guard let h = handle else { return }
        _ = text.withCString { cStr in
            qj_mobile_open_clip_editor(h, index, cStr)
        }
        _ = drainCommands(handle: h)
        renderIfNeeded(force: true)
    }

    func debugOpenPhraseEditor(indexPlusOne: UInt32, group: String) {
        guard let h = handle else { return }
        _ = group.withCString { cStr in
            qj_mobile_open_phrase_editor(h, indexPlusOne, cStr)
        }
        _ = drainCommands(handle: h)
        renderIfNeeded(force: true)
    }

    func debugOpenTranslateBar(source: String = "zh", target: String = "en") {
        guard let h = handle else { return }
        _ = source.withCString { sStr in
            target.withCString { tStr in
                qj_mobile_open_translate_bar(h, sStr, tStr)
            }
        }
        _ = drainCommands(handle: h)
        renderIfNeeded(force: true)
    }

    func debugCloseTopBar(confirm: Bool = false) {
        guard let h = handle else { return }
        _ = qj_mobile_close_top_bar(h, confirm ? 1 : 0)
        _ = drainCommands(handle: h)
        renderIfNeeded(force: true)
    }

    func debugShowImagePreview(path: String) {
        showImagePreview(path: path)
    }

    func debugDismissImagePreview() {
        dismissImagePreview()
    }

    func debugFirstVisibleClipImagePath() -> String? {
        guard let h = handle else { return nil }
        var outLen: Int = 0
        guard let ptr = qj_mobile_visible_clipboard_images_json(h, &outLen), outLen > 0 else { return nil }
        let data = Data(bytes: ptr, count: outLen)
        guard let slots = try? JSONDecoder().decode([RawClipboardImageSlot].self, from: data) else { return nil }
        return slots.first?.path
    }
}
#endif
