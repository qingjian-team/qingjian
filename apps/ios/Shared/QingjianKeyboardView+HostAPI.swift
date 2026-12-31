// 宿主调用的设置与动作：回车文案、外观、输入框上下文、删除手势、语音面板、剪贴板与常用语。

import CoreGraphics
import ImageIO
import QuartzCore
import UIKit

extension QingjianKeyboardView {
    func setReturnLabel(_ label: String) {
        let trimmed = label.trimmingCharacters(in: .whitespacesAndNewlines)
        guard trimmed != currentReturnLabel else { return }
        currentReturnLabel = trimmed
        guard let h = handle else { return }
        trimmed.withCString { cStr in
            qj_mobile_set_return_label(h, cStr)
        }
        renderIfNeeded(force: true)
    }

    func setAppearance(themeId: String, dark: Bool) {
        currentThemeId = themeId
        guard let h = handle else { return }
        themeId.withCString { cStr in
            qj_mobile_set_appearance(h, cStr, dark ? 1 : 0)
        }
        renderIfNeeded(force: true)
    }

    func setTraditional(_ enabled: Bool) {
        isTraditional = enabled
        guard let h = handle else { return }
        qj_mobile_set_traditional(h, enabled ? 1 : 0)
        renderIfNeeded(force: true)
    }

    /// 按当前宿主输入框语义同步到 Rust `set_input_context`，绝不覆盖用户持久化的 `MobileOptions`。
    func applyInputContext(_ context: KeyboardInputContext) {
        guard context != currentInputContext else { return }
        currentInputContext = context
        guard let h = handle else { return }
        qj_mobile_set_input_context(
            h,
            context.directInput ? 1 : 0,
            context.plainPunctuation ? 1 : 0,
            context.privateInput ? 1 : 0,
            context.numbers ? 1 : 0
        )
        renderIfNeeded(force: true)
    }

    /// 同步输入框是否存在选区（控制编辑板复制/剪切高亮态）。
    func setHasSelection(_ hasSelection: Bool) {
        guard hasSelection != currentHasSelection else { return }
        currentHasSelection = hasSelection
        guard let h = handle else { return }
        if qj_mobile_set_has_selection(h, hasSelection ? 1 : 0) != 0 {
            renderIfNeeded(force: false)
        }
    }

    /// 删除键上滑清空光标前文字后，在候选条放一个「撤销」按钮。
    func offerUndoClear(_ text: String) {
        guard !text.isEmpty, let h = handle else { return }
        text.withCString { cStr in
            qj_mobile_offer_undo_clear(h, cStr)
        }
        renderIfNeeded(force: false)
    }

    /// 同步删除键按下前快照的光标前正文到 Rust 会话（传 nil 清空）。
    func setBeforeBackspace(_ text: String?) {
        guard let h = handle else { return }
        if let text {
            text.withCString { cStr in
                qj_mobile_set_before_backspace(h, cStr)
            }
        } else {
            qj_mobile_set_before_backspace(h, nil)
        }
    }

    /// 删除键下滑删整行：传入当前光标前正文，返回还需删除的后缀并在候选条挂「撤销」。
    func applyDeleteLine(remaining: String) -> String {
        guard let h = handle else { return "" }
        var outLen: Int = 0
        let toDelete: String = remaining.withCString { cStr in
            guard let ptr = qj_mobile_apply_delete_line(h, cStr, &outLen), outLen > 0 else {
                return ""
            }
            return String(decoding: UnsafeBufferPointer(start: ptr, count: outLen), as: UTF8.self)
        }
        renderIfNeeded(force: false)
        return toDelete
    }

    /// 删除键快速左划删一词：传入当前光标前正文，返回还需删除的后缀并在候选条挂「撤销」。
    func applyDeleteWord(remaining: String) -> String {
        guard let h = handle else { return "" }
        var outLen: Int = 0
        let toDelete: String = remaining.withCString { cStr in
            guard let ptr = qj_mobile_apply_delete_word(h, cStr, &outLen), outLen > 0 else {
                return ""
            }
            return String(decoding: UnsafeBufferPointer(start: ptr, count: outLen), as: UTF8.self)
        }
        renderIfNeeded(force: false)
        return toDelete
    }

    /// 删除键左拖在非组句态删一格：返回 nil 表示删不动停循环，否则删除返回后缀（可能为空串代表首删已吞）。
    func applyDeleteDragStep(remaining: String) -> String? {
        guard let h = handle else { return nil }
        var outLen: Int = 0
        var shouldContinue: UInt8 = 0
        let result: String? = remaining.withCString { cStr in
            let ptr = qj_mobile_apply_delete_drag_step(h, cStr, &outLen, &shouldContinue)
            guard shouldContinue != 0 else { return nil }
            guard let ptr, outLen > 0 else { return "" }
            return String(decoding: UnsafeBufferPointer(start: ptr, count: outLen), as: UTF8.self)
        }
        return result
    }

    /// 删除键左拖在非组句态松手结算：净删除挂「撤销」并按需重绘候选条。
    func finishDeleteDrag(nowBeforeCursor: String) {
        guard let h = handle else { return }
        let changed = nowBeforeCursor.withCString { cStr in
            qj_mobile_finish_delete_drag(h, cStr)
        }
        if changed != 0 {
            renderIfNeeded(force: false)
        }
    }

    /// 非组句态按光标前文字刷新邮箱后缀或算式结果补全。
    func refreshCompletions(beforeCursor: String) {
        guard lastMarkedPreedit.isEmpty, let h = handle, qj_mobile_has_top_bar(h) == 0 else { return }
        let changed = beforeCursor.withCString { cStr in
            qj_mobile_complete(h, cStr)
        }
        if changed != 0 {
            renderIfNeeded(force: false)
        }
    }

    /// 收尾当前组句（上屏拼音原始串 / 日语平假名 / 注音首候选）并同步 marked text。
    func settleSession() {
        guard let h = handle else { return }
        let count = qj_mobile_settle(h)
        let committed = count > 0 ? drainCommands(handle: h) : false
        syncMarkedText(handle: h, committed: committed)
        renderIfNeeded(force: false)
    }

    /// 语音识别结果经引擎上屏（转繁体并记入输入历史与统计），返回最终文本。
    func commitVoiceText(_ text: String) -> String {
        guard !text.isEmpty, let h = handle else { return text }
        var outLen: Int = 0
        let result: String = text.withCString { cStr in
            guard let ptr = qj_mobile_commit_voice(h, cStr, &outLen), outLen > 0 else {
                return text
            }
            return String(decoding: UnsafeBufferPointer(start: ptr, count: outLen), as: UTF8.self)
        }
        renderIfNeeded(force: false)
        return result
    }

    /// 打开 Rust 全自绘语音面板（竹青光晕、24 根波形、左右弧形撤回/动作靶区）。
    func openVoicePanel(holding: Bool, actionLabel: String) {
        guard let h = handle else { return }
        actionLabel.withCString { cStr in
            qj_mobile_open_voice_panel(h, holding ? 1 : 0, cStr)
        }
        renderIfNeeded(force: true)
    }

    func closeVoicePanel() {
        guard let h = handle else { return }
        qj_mobile_close_voice_panel(h)
        renderIfNeeded(force: true)
    }

    func pushVoiceLevel(_ level: Float) {
        guard let h = handle else { return }
        if qj_mobile_push_voice_level(h, level) != 0 {
            renderIfNeeded(force: false)
        }
    }

    /// 面板显示「准备中…」，等第一帧音量到了再提示可以说话。
    func setVoicePreparing() {
        guard let h = handle else { return }
        if qj_mobile_set_voice_preparing(h) != 0 {
            renderIfNeeded(force: false)
        }
    }

    func setVoiceRecognizing(_ recognizing: Bool) {
        guard let h = handle else { return }
        if qj_mobile_set_voice_recognizing(h, recognizing ? 1 : 0) != 0 {
            renderIfNeeded(force: false)
        }
    }

    func recordClipboardText(_ text: String) {
        guard !text.isEmpty, let h = handle else { return }
        let needsRedraw = text.withCString { cStr in
            qj_mobile_record_clipboard(h, cStr)
        }
        if needsRedraw != 0 {
            renderIfNeeded(force: true)
        }
    }

    func recordClipboardImage(_ data: Data, ext: String = "png") {
        guard !data.isEmpty, let h = handle else { return }
        let needsRedraw: UInt8 = data.withUnsafeBytes { rawBuf in
            guard let ptr = rawBuf.bindMemory(to: UInt8.self).baseAddress else { return 0 }
            return ext.withCString { extCStr in
                qj_mobile_record_clipboard_image(h, ptr, data.count, extCStr)
            }
        }
        if needsRedraw != 0 {
            renderIfNeeded(force: true)
        }
    }

    func refreshClipboard() {
        guard let h = handle else { return }
        if qj_mobile_refresh_clipboard(h) != 0 {
            renderIfNeeded(force: true)
        }
    }

    func reloadPhrases() {
        guard let h = handle else { return }
        if qj_mobile_reload_phrases(h) != 0 {
            renderIfNeeded(force: true)
        }
    }
}
