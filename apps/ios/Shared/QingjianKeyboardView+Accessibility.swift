// VoiceOver 无障碍容器。

import CoreGraphics
import ImageIO
import QuartzCore
import UIKit

extension QingjianKeyboardView {
    // MARK: - VoiceOver 无障碍容器

    override var accessibilityElements: [Any]? {
        get {
            guard handle != nil else { return nil }
            if a11yDirty {
                rebuildAccessibilityElements()
            }
            return cachedA11yElements
        }
        set {
            // 由 Rust 渲染帧统一驱动，忽略外部覆写
        }
    }

    func activateAccessibilityPoint(_ centerPx: CGPoint) -> Bool {
        guard let h = handle else { return false }
        let nowMs = UInt64(CACurrentMediaTime() * 1000.0)
        let down = qj_mobile_touch(
            h,
            Self.a11yPointerId,
            QjTouchPhase(QJ_TOUCH_DOWN),
            Float(centerPx.x),
            Float(centerPx.y),
            nowMs
        )
        let up = qj_mobile_touch(
            h,
            Self.a11yPointerId,
            QjTouchPhase(QJ_TOUCH_UP),
            Float(centerPx.x),
            Float(centerPx.y),
            nowMs + 10
        )
        triggerHaptic(flags: down.haptic | up.haptic)
        let committed = drainCommands(handle: h)
        syncMarkedText(handle: h, committed: committed)
        let nextTick = up.next_tick_ms > 0 ? up.next_tick_ms : down.next_tick_ms
        scheduleTick(afterMs: nextTick)
        if down.needs_render != 0 || up.needs_render != 0 {
            renderIfNeeded(force: false)
        }
        return true
    }

    func rebuildAccessibilityElements() {
        a11yDirty = false
        guard let h = handle else {
            cachedA11yElements = []
            return
        }
        var outLen: Int = 0
        guard let ptr = qj_mobile_accessibility_json(h, &outLen), outLen > 0 else {
            cachedA11yElements = []
            return
        }
        let data = Data(bytes: ptr, count: outLen)
        guard let nodes = try? JSONDecoder().decode([RawAccessibilityNode].self, from: data) else {
            return
        }
        let scale = max(1.0, effectiveScale)
        let topOff = surfaceTopOffsetPt
        var elements: [UIAccessibilityElement] = []
        elements.reserveCapacity(nodes.count)
        for node in nodes {
            let elem = KeyboardAccessibilityElement(accessibilityContainer: self)
            elem.keyboardView = self
            let xPt = CGFloat(node.x) / scale
            let yPt = CGFloat(node.y) / scale + topOff
            let wPt = max(1.0, CGFloat(node.width) / scale)
            let hPt = max(1.0, CGFloat(node.height) / scale)
            elem.accessibilityFrameInContainerSpace = CGRect(x: xPt, y: yPt, width: wPt, height: hPt)
            elem.centerPx = CGPoint(
                x: CGFloat(node.x) + CGFloat(node.width) * 0.5,
                y: CGFloat(node.y) + CGFloat(node.height) * 0.5
            )
            elem.accessibilityLabel = node.label
            var traits: UIAccessibilityTraits = (node.role == "key") ? .keyboardKey : .button
            if node.active {
                traits.insert(.selected)
            }
            elem.accessibilityTraits = traits
            elements.append(elem)
        }
        cachedA11yElements = elements
    }
}
