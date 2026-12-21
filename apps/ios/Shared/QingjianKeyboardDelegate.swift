// 键盘视图回调宿主的代理，以及它用到的输入框上下文与遥测数据。

import CoreGraphics
import ImageIO
import QuartzCore
import UIKit

struct KeyboardTelemetry {
    let lastTouchMs: Double
    let lastRenderMs: Double
    let peakFrameMs: Double
    let dirtyRatioPct: Double
    let currentFootprintMB: Double
    let peakFootprintMB: Double
}

struct KeyboardInputContext: Equatable {
    /// 邮箱 / URL / ASCII 等直出英文上下文。
    let directInput: Bool
    /// 网址 / 邮箱等强制半角标点上下文。
    let plainPunctuation: Bool
    /// 密码 / 无痕模式：关闭个人词频学习（不影响其他输入选项）。
    let privateInput: Bool
    /// 数字 / 电话 / 验证码输入框：自动切到数字键盘。
    let numbers: Bool

    static let standard = KeyboardInputContext(
        directInput: false,
        plainPunctuation: false,
        privateInput: false,
        numbers: false
    )
}

protocol QingjianKeyboardDelegate: AnyObject {
    func keyboard(_ view: QingjianKeyboardView, commitText text: String)
    func keyboard(_ view: QingjianKeyboardView, commitMarkedText text: String)
    func keyboard(_ view: QingjianKeyboardView, setMarkedText text: String)
    func keyboardClearMarkedText(_ view: QingjianKeyboardView)
    func keyboard(_ view: QingjianKeyboardView, skipCloser closer: String)
    func keyboard(_ view: QingjianKeyboardView, deletePairOpen open: String, close: String)
    func keyboardPrepareBackspace(_ view: QingjianKeyboardView)
    func keyboardDeleteLine(_ view: QingjianKeyboardView)
    func keyboardDeleteWord(_ view: QingjianKeyboardView)
    func keyboard(_ view: QingjianKeyboardView, deleteDragSteps steps: Int)
    func keyboardEndDeleteDrag(_ view: QingjianKeyboardView)
    func keyboard(_ view: QingjianKeyboardView, deleteBackward count: Int)
    func keyboard(_ view: QingjianKeyboardView, moveCursor delta: Int)
    func keyboard(_ view: QingjianKeyboardView, editAction op: UInt8, selecting: Bool)
    func keyboardClearBeforeCursor(_ view: QingjianKeyboardView)
    func keyboardInsertNewline(_ view: QingjianKeyboardView)
    func keyboardAdvanceInputMode(_ view: QingjianKeyboardView)
    func keyboard(_ view: QingjianKeyboardView, advanceInputModeWith event: UIEvent?)
    func keyboardHide(_ view: QingjianKeyboardView)
    func keyboardOpenSettings(_ view: QingjianKeyboardView)
    func keyboardOpenVoice(_ view: QingjianKeyboardView)
    func keyboardOpenTranslate(_ view: QingjianKeyboardView)
    func keyboard(_ view: QingjianKeyboardView, openClipboardPhrasesFirst phrasesFirst: Bool)
    func keyboard(_ view: QingjianKeyboardView, didSetSetting key: String, value: String)
    func keyboard(_ view: QingjianKeyboardView, didChangeHeightPercent percent: Int, commit: Bool)
    func keyboard(_ view: QingjianKeyboardView, didChangeExtraTopHeight extraPt: CGFloat)
    func keyboard(_ view: QingjianKeyboardView, copyToClipboard text: String)
    func keyboard(_ view: QingjianKeyboardView, commitImagePath path: String)
    func keyboard(_ view: QingjianKeyboardView, saveImagePath path: String)
    func keyboardClipboardChanged(_ view: QingjianKeyboardView)
    func keyboardVoiceHoldStart(_ view: QingjianKeyboardView) -> Bool
    func keyboardVoiceCancel(_ view: QingjianKeyboardView)
    func keyboard(_ view: QingjianKeyboardView, voiceFinishAct act: Bool, hide: Bool)
    func keyboard(_ view: QingjianKeyboardView, didUpdateTelemetry telemetry: KeyboardTelemetry)
}

extension QingjianKeyboardDelegate {
    func keyboard(_ view: QingjianKeyboardView, commitMarkedText text: String) {
        keyboard(view, commitText: text)
    }
    func keyboard(_ view: QingjianKeyboardView, setMarkedText text: String) {}
    func keyboardClearMarkedText(_ view: QingjianKeyboardView) {}
    func keyboard(_ view: QingjianKeyboardView, skipCloser closer: String) {
        keyboard(view, commitText: closer)
    }
    func keyboard(_ view: QingjianKeyboardView, deletePairOpen open: String, close: String) {
        keyboard(view, deleteBackward: 1)
    }
    func keyboardPrepareBackspace(_ view: QingjianKeyboardView) {}
    func keyboardDeleteLine(_ view: QingjianKeyboardView) {}
    func keyboardDeleteWord(_ view: QingjianKeyboardView) {}
    func keyboard(_ view: QingjianKeyboardView, deleteDragSteps steps: Int) {}
    func keyboardEndDeleteDrag(_ view: QingjianKeyboardView) {}
    func keyboard(_ view: QingjianKeyboardView, moveCursor delta: Int) {}
    func keyboard(_ view: QingjianKeyboardView, editAction op: UInt8, selecting: Bool) {}
    func keyboardClearBeforeCursor(_ view: QingjianKeyboardView) {}
    func keyboard(_ view: QingjianKeyboardView, advanceInputModeWith event: UIEvent?) {
        keyboardAdvanceInputMode(view)
    }
    func keyboardHide(_ view: QingjianKeyboardView) {}
    func keyboardOpenSettings(_ view: QingjianKeyboardView) {}
    func keyboardOpenVoice(_ view: QingjianKeyboardView) {}
    func keyboardOpenTranslate(_ view: QingjianKeyboardView) {}
    func keyboard(_ view: QingjianKeyboardView, openClipboardPhrasesFirst phrasesFirst: Bool) {}
    func keyboard(_ view: QingjianKeyboardView, didSetSetting key: String, value: String) {}
    func keyboard(_ view: QingjianKeyboardView, didChangeHeightPercent percent: Int, commit: Bool) {}
    func keyboard(_ view: QingjianKeyboardView, didChangeExtraTopHeight extraPt: CGFloat) {}
    func keyboard(_ view: QingjianKeyboardView, copyToClipboard text: String) {}
    func keyboard(_ view: QingjianKeyboardView, commitImagePath path: String) {}
    func keyboard(_ view: QingjianKeyboardView, saveImagePath path: String) {}
    func keyboardClipboardChanged(_ view: QingjianKeyboardView) {}
    func keyboardVoiceHoldStart(_ view: QingjianKeyboardView) -> Bool { false }
    func keyboardVoiceCancel(_ view: QingjianKeyboardView) {}
    func keyboard(_ view: QingjianKeyboardView, voiceFinishAct act: Bool, hide: Bool) {}
    func keyboard(_ view: QingjianKeyboardView, didUpdateTelemetry telemetry: KeyboardTelemetry) {}
}
