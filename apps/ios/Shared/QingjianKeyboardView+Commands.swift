// 执行 Rust 吐出的命令：上屏、删除、光标、面板、顶部浮条高度与翻译调度。

import CoreGraphics
import ImageIO
import QuartzCore
import UIKit

extension QingjianKeyboardView {
    private struct DrainedCommand {
        let kind: Int
        let text: String?
        let deleteCount: UInt32
        let cursorDelta: Int32
        let editOp: UInt8
        let editSelecting: UInt8
    }

    private func commitTextToDelegate(_ text: String) -> Bool {
        if !lastMarkedPreedit.isEmpty {
            lastMarkedPreedit = ""
            // 用 setMarkedText(text, end) + unmarkText() 原地替换组合态并落定：
            // 避免部分自定义 UITextInput（如富文本评论框）在 insertText 时不替换 markedText，
            // 以及同帧 setMarkedText("") + insertText 时把光标重置回 marked 起点。
            delegate?.keyboard(self, commitMarkedText: text)
            return true
        }
        delegate?.keyboard(self, commitText: text)
        return false
    }

    private func clearMarkedTextBeforeNonCommit() {
        guard !lastMarkedPreedit.isEmpty else { return }
        lastMarkedPreedit = ""
        delegate?.keyboardClearMarkedText(self)
    }

    @discardableResult
    func drainCommands(handle: OpaquePointer) -> Bool {
        var queue: [DrainedCommand] = []
        while true {
            let cmd = qj_mobile_next_command(handle)
            let kind = Int(cmd.kind)
            if kind == Int(QJ_CMD_NONE) {
                break
            }
            queue.append(DrainedCommand(
                kind: kind,
                text: decodeCommandText(cmd),
                deleteCount: cmd.delete_count,
                cursorDelta: cmd.cursor_delta,
                editOp: cmd.edit_op,
                editSelecting: cmd.edit_selecting
            ))
        }

        var committed = false
        var committedViaMarked = false
        var index = 0
        while index < queue.count {
            let cmd = queue[index]
            switch cmd.kind {
            case Int(QJ_CMD_COMMIT_TEXT):
                if var text = cmd.text {
                    // 将同批连续上屏（如组句中按标点/表情：先顶首选再附标点）合并为一次原子替换，
                    // 避免先 commitMarkedText 再紧跟 insertText 触发跨进程乱序。
                    var nextIndex = index + 1
                    var trailingPairBack = 0
                    while nextIndex < queue.count {
                        let next = queue[nextIndex]
                        if next.kind == Int(QJ_CMD_COMMIT_TEXT), let more = next.text {
                            text.append(more)
                            nextIndex += 1
                        } else if next.kind == Int(QJ_CMD_COMMIT_PAIR), let pair = next.text {
                            text.append(pair)
                            trailingPairBack = Int(next.deleteCount)
                            nextIndex += 1
                            break
                        } else {
                            break
                        }
                    }
                    index = nextIndex - 1
                    committed = true
                    hideBanner()
                    if !currentInputContext.privateInput {
                        if DiagnosticsLog.isVerbose {
                            DiagnosticsLog.verbose("cmd commit='\(text)' len=\(text.count) prevPre='\(lastMarkedPreedit)'", isPrivate: false)
                        } else if !lastMarkedPreedit.isEmpty {
                            DiagnosticsLog.info("commit chars=\(text.count) pre_len=\(lastMarkedPreedit.count)")
                        }
                    }
                    let usedMarked = commitTextToDelegate(text)
                    committedViaMarked = committedViaMarked || usedMarked
                    if trailingPairBack > 0 {
                        if usedMarked {
                            let back = trailingPairBack
                            DispatchQueue.main.async { [weak self] in
                                guard let self else { return }
                                self.delegate?.keyboard(self, moveCursor: -back)
                            }
                        } else {
                            delegate?.keyboard(self, moveCursor: -trailingPairBack)
                        }
                    }
                }
            case Int(QJ_CMD_DELETE_BACKWARD):
                hideBanner()
                let count = max(1, Int(cmd.deleteCount))
                delegate?.keyboard(self, deleteBackward: count)
            case Int(QJ_CMD_MOVE_CURSOR):
                delegate?.keyboard(self, moveCursor: Int(cmd.cursorDelta))
            case Int(QJ_CMD_CLEAR_BEFORE_CURSOR):
                delegate?.keyboardClearBeforeCursor(self)
            case Int(QJ_CMD_INSERT_NEWLINE):
                clearMarkedTextBeforeNonCommit()
                delegate?.keyboardInsertNewline(self)
            case Int(QJ_CMD_ADVANCE_INPUT_MODE):
                delegate?.keyboard(self, advanceInputModeWith: activeTouchEvent)
            case Int(QJ_CMD_HIDE_KEYBOARD):
                delegate?.keyboardHide(self)
            case Int(QJ_CMD_EDIT_ACTION):
                delegate?.keyboard(self, editAction: cmd.editOp, selecting: cmd.editSelecting != 0)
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
                let phrasesFirst = cmd.editSelecting != 0
                qj_mobile_open_clipboard_panel(handle, phrasesFirst ? 1 : 0)
                delegate?.keyboard(self, openClipboardPhrasesFirst: phrasesFirst)
            case Int(QJ_CMD_SET_SETTING):
                if let body = cmd.text,
                   let eq = body.firstIndex(of: "=") {
                    let key = String(body[..<eq])
                    let value = String(body[body.index(after: eq)...])
                    SharedStore.applySetting(key: key, value: value)
                    applyLocalSetting(key: key, value: value)
                    delegate?.keyboard(self, didSetSetting: key, value: value)
                }
            case Int(QJ_CMD_SET_HEIGHT_PERCENT):
                let percent = max(70, min(150, Int(cmd.deleteCount)))
                let commit = cmd.editSelecting != 0
                currentHeightPercent = percent
                if commit {
                    SharedStore.heightPercent = percent
                }
                delegate?.keyboard(self, didChangeHeightPercent: percent, commit: commit)
            case Int(QJ_CMD_COPY_TO_CLIPBOARD):
                if let text = cmd.text {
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
                delegate?.keyboard(self, voiceFinishAct: cmd.editOp != 0, hide: cmd.editSelecting != 0)
            case Int(QJ_CMD_COMMIT_IMAGE):
                if let path = cmd.text {
                    delegate?.keyboard(self, commitImagePath: path)
                }
            case Int(QJ_CMD_SAVE_IMAGE):
                if let path = cmd.text {
                    delegate?.keyboard(self, saveImagePath: path)
                }
            case Int(QJ_CMD_PREVIEW_IMAGE):
                if let path = cmd.text {
                    showImagePreview(path: path)
                }
            case Int(QJ_CMD_COMMIT_PAIR):
                if let text = cmd.text {
                    committed = true
                    hideBanner()
                    let back = Int(cmd.deleteCount)
                    let usedMarked = commitTextToDelegate(text)
                    committedViaMarked = committedViaMarked || usedMarked
                    if back > 0 {
                        if usedMarked {
                            DispatchQueue.main.async { [weak self] in
                                guard let self else { return }
                                self.delegate?.keyboard(self, moveCursor: -back)
                            }
                        } else {
                            delegate?.keyboard(self, moveCursor: -back)
                        }
                    }
                }
            case Int(QJ_CMD_SKIP_CLOSER):
                if let closer = cmd.text {
                    committed = true
                    hideBanner()
                    if committedViaMarked {
                        DispatchQueue.main.async { [weak self] in
                            guard let self else { return }
                            self.delegate?.keyboard(self, skipCloser: closer)
                        }
                    } else {
                        clearMarkedTextBeforeNonCommit()
                        delegate?.keyboard(self, skipCloser: closer)
                    }
                }
            case Int(QJ_CMD_DELETE_PAIR):
                hideBanner()
                let pair = cmd.text ?? ""
                let chars = Array(pair)
                if chars.count >= 2 {
                    let open = String(chars[0])
                    let close = String(chars[1...])
                    delegate?.keyboard(self, deletePairOpen: open, close: close)
                } else {
                    delegate?.keyboard(self, deleteBackward: 1)
                }
            case Int(QJ_CMD_SHOW_NOTICE):
                if let text = cmd.text, !text.isEmpty {
                    showBanner(text)
                }
            case Int(QJ_CMD_PREPARE_BACKSPACE):
                delegate?.keyboardPrepareBackspace(self)
            case Int(QJ_CMD_DELETE_LINE):
                delegate?.keyboardDeleteLine(self)
            case Int(QJ_CMD_DELETE_WORD):
                delegate?.keyboardDeleteWord(self)
            case Int(QJ_CMD_DELETE_DRAG_STEP):
                let steps = max(1, Int(cmd.deleteCount))
                delegate?.keyboard(self, deleteDragSteps: steps)
            case Int(QJ_CMD_END_DELETE_DRAG):
                delegate?.keyboardEndDeleteDrag(self)
            case Int(QJ_CMD_TOP_BAR_HEIGHT_CHANGED):
                applyExtraTopHeight(CGFloat(cmd.deleteCount))
            case Int(QJ_CMD_TRANSLATE_REQUEST):
                if let payload = cmd.text {
                    handleTranslateRequest(payload: payload)
                }
            case Int(QJ_CMD_TRANSLATE_CANCEL):
                CloudService.shared.cancelTranslate()
            default:
                break
            }
            index += 1
        }
        return committed
    }
}
