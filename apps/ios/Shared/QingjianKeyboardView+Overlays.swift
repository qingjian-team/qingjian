// 共享 Rust 自绘浮层的薄壳转发：顶部轻提示条、验证码胶囊与同步边缘霓虹灯。

import QuartzCore
import UIKit

extension QingjianKeyboardView {
    /// 在键盘顶部候选条区域展示短时轻提示（由 Rust 自绘并按 tick 自动收起）。
    func showBanner(_ message: String, duration: TimeInterval = 2.5) {
        guard let h = handle, !message.isEmpty else { return }
        let nowMs = UInt64(CACurrentMediaTime() * 1000.0)
        let durationMs = UInt64(max(0.5, duration) * 1000.0)
        let nextTick = message.withCString { msgPtr in
            "".withCString { actPtr in
                qj_mobile_show_notice(h, msgPtr, actPtr, durationMs, nowMs)
            }
        }
        renderIfNeeded(force: false)
        if nextTick > 0 {
            scheduleTick(afterMs: nextTick)
        }
    }

    func hideBanner() {
        guard let h = handle else { return }
        if qj_mobile_hide_notice(h) != 0 {
            renderIfNeeded(force: false)
        }
    }

    /// 显示剪贴板识别到的短期验证码一键填入胶囊（由 Rust 自绘与点击命中）。
    func showOtpSuggestion(code: String, expiresIn: TimeInterval = 120.0, onCommit: @escaping () -> Void) {
        guard let h = handle, !code.isEmpty, expiresIn > 0 else {
            hideOtpSuggestion()
            return
        }
        otpConsumedAction = onCommit
        let nowMs = UInt64(CACurrentMediaTime() * 1000.0)
        let expiresMs = UInt64(expiresIn * 1000.0)
        let nextTick = code.withCString { codePtr in
            qj_mobile_show_otp(h, codePtr, expiresMs, nowMs)
        }
        renderIfNeeded(force: false)
        if nextTick > 0 {
            scheduleTick(afterMs: nextTick)
        }
    }

    func hideOtpSuggestion() {
        otpConsumedAction = nil
        guard let h = handle else { return }
        if qj_mobile_hide_otp(h) != 0 {
            renderIfNeeded(force: false)
        }
    }

    /// 触发局域网剪贴板同步边缘霓虹灯（由 Rust 自绘，空闲零 CPU / 零内存占用）。
    func triggerSyncNeon(phase: String, speed: Int64 = 0) {
        guard SharedStore.clipboardSyncNeon, let h = handle else { return }
        let nowMs = UInt64(CACurrentMediaTime() * 1000.0)
        let animated: UInt8 = UIAccessibility.isReduceMotionEnabled ? 0 : 1
        let nextTick = phase.withCString { phasePtr in
            qj_mobile_trigger_sync_neon(h, phasePtr, UInt64(max(0, speed)), animated, nowMs)
        }
        renderIfNeeded(force: false)
        if nextTick > 0 {
            scheduleTick(afterMs: nextTick)
        }
    }
}
