// 多点触控直传给 Rust：120Hz 历史采样与负 y 上滑透传。

import CoreGraphics
import ImageIO
import QuartzCore
import UIKit

extension QingjianKeyboardView {
    // MARK: - 多点触控直传（零 JSON + 120Hz 历史采样 + 负 y 上滑透传）

    override func touchesBegan(_ touches: Set<UITouch>, with event: UIEvent?) {
        hideOtpSuggestion()
        if handleResizeDragTouches(touches, phase: .began) {
            return
        }
        dispatchTouches(touches, phase: QjTouchPhase(QJ_TOUCH_DOWN), event: event)
    }

    override func touchesMoved(_ touches: Set<UITouch>, with event: UIEvent?) {
        if handleResizeDragTouches(touches, phase: .moved) {
            return
        }
        dispatchTouches(touches, phase: QjTouchPhase(QJ_TOUCH_MOVE), event: event)
    }

    override func touchesEnded(_ touches: Set<UITouch>, with event: UIEvent?) {
        if handleResizeDragTouches(touches, phase: .ended) {
            return
        }
        dispatchTouches(touches, phase: QjTouchPhase(QJ_TOUCH_UP), event: event)
    }

    override func touchesCancelled(_ touches: Set<UITouch>, with event: UIEvent?) {
        if handleResizeDragTouches(touches, phase: .cancelled) {
            return
        }
        dispatchTouches(touches, phase: QjTouchPhase(QJ_TOUCH_CANCEL), event: event)
    }

    private func handleResizeDragTouches(_ touches: Set<UITouch>, phase: UITouch.Phase) -> Bool {
        guard let h = handle else { return false }
        if qj_mobile_is_resizing(h) == 0 {
            resizeTouch = nil
            resizeDragged = false
            return false
        }
        let scale = max(1.0, effectiveScale)
        let topOff = surfaceTopOffsetPt
        let kbHeight = max(1.0, bounds.height - topOff)
        // 与 Rust 布局 `strip_height_px = min(62pt * max(1, textScale), kbHeight * 0.38)` 保持一致
        let stripH = min(
            SharedStore.stripHeightPt * CGFloat(max(1.0, SharedStore.textScale)),
            kbHeight * 0.38
        )
        switch phase {
        case .began:
            guard resizeTouch == nil, let touch = touches.first else { return false }
            let pt = touch.location(in: self)
            let localY = pt.y - topOff
            if localY >= 0, localY <= stripH {
                // 全宽可上下拖动；未拖动抬手转交点按「完成」
                resizeTouch = touch
                resizeStartWindowY = touch.location(in: nil).y
                resizeDownPt = CGPoint(x: pt.x, y: localY)
                resizeDragged = false
                return true
            }
            return false
        case .moved:
            guard let active = resizeTouch, touches.contains(active) else { return false }
            let deltaPt = resizeStartWindowY - active.location(in: nil).y
            if resizeDragged || abs(deltaPt) > 6.0 {
                resizeDragged = true
                if qj_mobile_on_resize_drag(h, Float(deltaPt * scale), 0) > 0 {
                    _ = drainCommands(handle: h)
                }
                renderIfNeeded(force: false)
            }
            return true
        case .ended, .cancelled:
            guard let active = resizeTouch, touches.contains(active) else { return false }
            let deltaPt = resizeStartWindowY - active.location(in: nil).y
            let dragged = resizeDragged
            let downPt = resizeDownPt
            let upPt = active.location(in: self)
            let pointerId = UInt64(UInt(bitPattern: ObjectIdentifier(active)))
            resizeTouch = nil
            resizeDragged = false
            if dragged {
                if qj_mobile_on_resize_drag(h, Float(deltaPt * scale), 1) > 0 {
                    _ = drainCommands(handle: h)
                }
                renderIfNeeded(force: false)
            } else if phase == .ended {
                let nowMs = UInt64(CACurrentMediaTime() * 1000.0)
                let downRes = qj_mobile_touch(
                    h,
                    pointerId,
                    QjTouchPhase(QJ_TOUCH_DOWN),
                    Float(downPt.x * scale),
                    Float(downPt.y * scale),
                    nowMs
                )
                let upRes = qj_mobile_touch(
                    h,
                    pointerId,
                    QjTouchPhase(QJ_TOUCH_UP),
                    Float(upPt.x * scale),
                    Float((upPt.y - topOff) * scale),
                    nowMs + 1
                )
                triggerHaptic(flags: downRes.haptic | upRes.haptic)
                let committed = drainCommands(handle: h)
                syncMarkedText(handle: h, committed: committed)
                if downRes.needs_render != 0 || upRes.needs_render != 0 {
                    renderIfNeeded(force: false)
                }
            }
            return true
        default:
            return false
        }
    }

    private func dispatchTouches(_ touches: Set<UITouch>, phase: QjTouchPhase, event: UIEvent?) {
        guard let h = handle else { return }
        activeTouchEvent = event
        defer { activeTouchEvent = nil }
        let scale = max(1.0, effectiveScale)
        let topOff = surfaceTopOffsetPt
        let nowSec = CACurrentMediaTime()
        let nowMs = UInt64(nowSec * 1000.0)
        let t0 = Self.hasDebugHud ? nowSec : 0.0
        var hapticFlags: UInt8 = 0
        var shouldRender = false
        var nextTickMs: UInt64 = 0

        for touch in touches {
            let pointerId = UInt64(UInt(bitPattern: ObjectIdentifier(touch)))
            if phase == QjTouchPhase(QJ_TOUCH_MOVE),
               let coalesced = event?.coalescedTouches(for: touch),
               coalesced.count > 1 {
                for sample in coalesced {
                    let pt = sample.location(in: self)
                    let localY = pt.y - topOff
                    let sampleMs = sample.timestamp > 0 ? UInt64(sample.timestamp * 1000.0) : nowMs
                    let res = qj_mobile_touch(
                        h,
                        pointerId,
                        phase,
                        Float(pt.x * scale),
                        Float(localY * scale),
                        sampleMs
                    )
                    hapticFlags |= res.haptic
                    if res.needs_render != 0 { shouldRender = true }
                    if res.next_tick_ms > 0 {
                        nextTickMs = nextTickMs == 0 ? res.next_tick_ms : min(nextTickMs, res.next_tick_ms)
                    }
                }
                continue
            }

            let pt = touch.location(in: self)
            if phase == QjTouchPhase(QJ_TOUCH_DOWN) && pt.y < topOff {
                continue
            }
            // 仅 DOWN 跳过顶栏以上区域；MOVE/UP/CANCEL 保留负 y 透传
            let localY = phase == QjTouchPhase(QJ_TOUCH_DOWN) ? max(0.0, pt.y - topOff) : (pt.y - topOff)
            let touchMs = touch.timestamp > 0 ? UInt64(touch.timestamp * 1000.0) : nowMs
            let trackVerbose = DiagnosticsLog.isVerbose && !currentInputContext.privateInput
            if trackVerbose {
                if phase == QjTouchPhase(QJ_TOUCH_DOWN) {
                    verboseTouchStarts[pointerId] = (pt.x, localY, touchMs)
                } else if phase == QjTouchPhase(QJ_TOUCH_UP) || phase == QjTouchPhase(QJ_TOUCH_CANCEL) {
                    if let st = verboseTouchStarts.removeValue(forKey: pointerId) {
                        let dx = pt.x - st.xPt
                        let dy = pt.y - topOff - st.yPt
                        let dt = touchMs >= st.ms ? (touchMs - st.ms) : 0
                        DiagnosticsLog.verbose(
                            String(format: "touch %@ id=%llu (%.0f,%.0f)->(%.0f,%.0f) d=(%+.0f,%+.0f)pt dt=%llums active=%d",
                                   phase == QjTouchPhase(QJ_TOUCH_UP) ? "UP" : "CANCEL",
                                   pointerId & 0xFFFF, st.xPt, st.yPt, pt.x, localY, dx, dy, dt, verboseTouchStarts.count),
                            isPrivate: false
                        )
                    }
                }
            }
            let res = qj_mobile_touch(
                h,
                pointerId,
                phase,
                Float(pt.x * scale),
                Float(localY * scale),
                touchMs
            )
            hapticFlags |= res.haptic
            if res.needs_render != 0 { shouldRender = true }
            if res.next_tick_ms > 0 {
                nextTickMs = nextTickMs == 0 ? res.next_tick_ms : min(nextTickMs, res.next_tick_ms)
            }
        }

        if Self.hasDebugHud && (phase == QjTouchPhase(QJ_TOUCH_DOWN) || phase == QjTouchPhase(QJ_TOUCH_UP)) {
            lastTouchMs = (CACurrentMediaTime() - t0) * 1000.0
            updatePeak(frameMs: lastTouchMs + lastRenderMs)
        }

        // 零延迟触觉反馈：区分轻敲与长按触发，在渲染位图前立即触发
        triggerHaptic(flags: hapticFlags)

        let committed = drainCommands(handle: h)
        syncMarkedText(handle: h, committed: committed)
        pumpCloudBridge(handle: h)
        scheduleTick(afterMs: nextTickMs)

        if shouldRender {
            renderIfNeeded(force: false)
        }
    }

    func triggerHaptic(flags: UInt8) {
        let level = SharedStore.hapticLevel
        guard hapticEnabled, level > 0, flags != 0 else { return }
        if (flags & UInt8(QJ_HAPTIC_HOLD)) != 0 {
            let holdIntensity: CGFloat = level == 1 ? 0.65 : (level == 3 ? 1.0 : 0.85)
            holdImpactGenerator.impactOccurred(intensity: holdIntensity)
            holdImpactGenerator.prepare()
        } else if (flags & UInt8(QJ_HAPTIC_TAP)) != 0 {
            switch level {
            case 1:
                lightTapImpactGenerator.impactOccurred(intensity: 0.60)
                lightTapImpactGenerator.prepare()
            case 3:
                heavyTapImpactGenerator.impactOccurred(intensity: 1.0)
                heavyTapImpactGenerator.prepare()
            default:
                mediumTapImpactGenerator.impactOccurred(intensity: 0.78)
                mediumTapImpactGenerator.prepare()
            }
        }
    }
}
