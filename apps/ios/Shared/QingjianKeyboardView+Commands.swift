// 执行 Rust 吐出的命令：上屏、删除、光标、面板、顶部浮条高度与翻译调度。

import CoreGraphics
import ImageIO
import QuartzCore
import UIKit

extension QingjianKeyboardView {
    @discardableResult
    func drainCommands(handle: OpaquePointer) -> Bool {
        var committed = false
        while true {
            let cmd = qj_mobile_next_command(handle)
            switch Int(cmd.kind) {
            case Int(QJ_CMD_NONE):
                return committed
            case Int(QJ_CMD_COMMIT_TEXT):
                if let text = decodeCommandText(cmd) {
                    committed = true
                    hideBanner()
                    if !currentInputContext.privateInput {
                        if DiagnosticsLog.isVerbose {
                            DiagnosticsLog.verbose("cmd commit='\(text)' len=\(text.count) prevPre='\(lastMarkedPreedit)'", isPrivate: false)
                        } else if !lastMarkedPreedit.isEmpty {
                            DiagnosticsLog.info("commit chars=\(text.count) pre_len=\(lastMarkedPreedit.count)")
                        }
                    }
                    delegate?.keyboard(self, commitText: text)
                }
            case Int(QJ_CMD_DELETE_BACKWARD):
                hideBanner()
                let count = max(1, Int(cmd.delete_count))
                delegate?.keyboard(self, deleteBackward: count)
            case Int(QJ_CMD_MOVE_CURSOR):
                delegate?.keyboard(self, moveCursor: Int(cmd.cursor_delta))
            case Int(QJ_CMD_CLEAR_BEFORE_CURSOR):
                delegate?.keyboardClearBeforeCursor(self)
            case Int(QJ_CMD_INSERT_NEWLINE):
                delegate?.keyboardInsertNewline(self)
            case Int(QJ_CMD_ADVANCE_INPUT_MODE):
                delegate?.keyboard(self, advanceInputModeWith: activeTouchEvent)
            case Int(QJ_CMD_HIDE_KEYBOARD):
                delegate?.keyboardHide(self)
            case Int(QJ_CMD_EDIT_ACTION):
                delegate?.keyboard(self, editAction: cmd.edit_op, selecting: cmd.edit_selecting != 0)
            case Int(QJ_CMD_OPEN_SETTINGS):
                delegate?.keyboardOpenSettings(self)
            case Int(QJ_CMD_OPEN_VOICE):
                delegate?.keyboardOpenVoice(self)
            case Int(QJ_CMD_OPEN_TRANSLATE):
                if hasNetworkAccess && CloudService.currentConfig().isConfigured {
                    openTranslateBarInRust(handle: handle)
                } else {
                    if !hasNetworkAccess {
                        showBanner("请先在系统设置开启「允许完全访问」以使用快捷翻译")
                    } else {
                        showBanner("请先在青简「设置 → 云端大模型」配置 API Key")
                    }
                    delegate?.keyboardOpenTranslate(self)
                }
            case Int(QJ_CMD_OPEN_CLIPBOARD):
                let phrasesFirst = cmd.edit_selecting != 0
                qj_mobile_open_clipboard_panel(handle, phrasesFirst ? 1 : 0)
                delegate?.keyboard(self, openClipboardPhrasesFirst: phrasesFirst)
            case Int(QJ_CMD_SET_SETTING):
                if let body = decodeCommandText(cmd),
                   let eq = body.firstIndex(of: "=") {
                    let key = String(body[..<eq])
                    let value = String(body[body.index(after: eq)...])
                    SharedStore.applySetting(key: key, value: value)
                    applyLocalSetting(key: key, value: value)
                    delegate?.keyboard(self, didSetSetting: key, value: value)
                }
            case Int(QJ_CMD_SET_HEIGHT_PERCENT):
                let percent = max(70, min(150, Int(cmd.delete_count)))
                let commit = cmd.edit_selecting != 0
                currentHeightPercent = percent
                if commit {
                    SharedStore.heightPercent = percent
                }
                delegate?.keyboard(self, didChangeHeightPercent: percent, commit: commit)
            case Int(QJ_CMD_COPY_TO_CLIPBOARD):
                if let text = decodeCommandText(cmd) {
                    delegate?.keyboard(self, copyToClipboard: text)
                }
            case Int(QJ_CMD_CLIPBOARD_CHANGED):
                delegate?.keyboardClipboardChanged(self)
            case Int(QJ_CMD_VOICE_HOLD_START):
                let started = delegate?.keyboardVoiceHoldStart(self) ?? false
                if !started {
                    _ = qj_mobile_voice_hold_fallback(handle)
                }
            case Int(QJ_CMD_VOICE_CANCEL):
                delegate?.keyboardVoiceCancel(self)
            case Int(QJ_CMD_VOICE_FINISH):
                delegate?.keyboard(self, voiceFinishAct: cmd.edit_op != 0, hide: cmd.edit_selecting != 0)
            case Int(QJ_CMD_COMMIT_IMAGE):
                if let path = decodeCommandText(cmd) {
                    delegate?.keyboard(self, commitImagePath: path)
                }
            case Int(QJ_CMD_SAVE_IMAGE):
                if let path = decodeCommandText(cmd) {
                    delegate?.keyboard(self, saveImagePath: path)
                }
            case Int(QJ_CMD_PREVIEW_IMAGE):
                if let path = decodeCommandText(cmd) {
                    showImagePreview(path: path)
                }
            case Int(QJ_CMD_COMMIT_PAIR):
                if let text = decodeCommandText(cmd) {
                    committed = true
                    hideBanner()
                    let back = Int(cmd.delete_count)
                    delegate?.keyboard(self, commitText: text)
                    if back > 0 {
                        delegate?.keyboard(self, moveCursor: -back)
                    }
                }
            case Int(QJ_CMD_SKIP_CLOSER):
                if let closer = decodeCommandText(cmd) {
                    committed = true
                    hideBanner()
                    delegate?.keyboard(self, skipCloser: closer)
                }
            case Int(QJ_CMD_DELETE_PAIR):
                hideBanner()
                let pair = decodeCommandText(cmd) ?? ""
                let chars = Array(pair)
                if chars.count >= 2 {
                    let open = String(chars[0])
                    let close = String(chars[1...])
                    delegate?.keyboard(self, deletePairOpen: open, close: close)
                } else {
                    delegate?.keyboard(self, deleteBackward: 1)
                }
            case Int(QJ_CMD_SHOW_NOTICE):
                if let text = decodeCommandText(cmd), !text.isEmpty {
                    showBanner(text)
                }
            case Int(QJ_CMD_PREPARE_BACKSPACE):
                delegate?.keyboardPrepareBackspace(self)
            case Int(QJ_CMD_DELETE_LINE):
                delegate?.keyboardDeleteLine(self)
            case Int(QJ_CMD_DELETE_WORD):
                delegate?.keyboardDeleteWord(self)
            case Int(QJ_CMD_DELETE_DRAG_STEP):
                let steps = max(1, Int(cmd.delete_count))
                delegate?.keyboard(self, deleteDragSteps: steps)
            case Int(QJ_CMD_END_DELETE_DRAG):
                delegate?.keyboardEndDeleteDrag(self)
            case Int(QJ_CMD_TOP_BAR_HEIGHT_CHANGED):
                applyExtraTopHeight(CGFloat(cmd.delete_count))
            case Int(QJ_CMD_TRANSLATE_REQUEST):
                if let payload = decodeCommandText(cmd) {
                    handleTranslateRequest(payload: payload)
                }
            case Int(QJ_CMD_TRANSLATE_CANCEL):
                CloudService.shared.cancelTranslate()
            default:
                break
            }
        }
    }
}
