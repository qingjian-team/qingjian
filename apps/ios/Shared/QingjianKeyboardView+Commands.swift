// 执行 Rust 吐出的命令：上屏、删除、光标、面板与宿主跳转。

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
                    if let editor = inlineEditor {
                        editor.insertText(text)
                    } else if let bar = translateBar {
                        bar.insertText(text)
                    } else {
                        delegate?.keyboard(self, commitText: text)
                    }
                }
            case Int(QJ_CMD_DELETE_BACKWARD):
                hideBanner()
                let count = max(1, Int(cmd.delete_count))
                if let editor = inlineEditor {
                    editor.deleteBackward(count)
                } else if let bar = translateBar {
                    bar.deleteBackward(count)
                } else {
                    delegate?.keyboard(self, deleteBackward: count)
                }
            case Int(QJ_CMD_MOVE_CURSOR):
                let delta = Int(cmd.cursor_delta)
                if let editor = inlineEditor {
                    editor.moveCursor(delta)
                } else if let bar = translateBar {
                    bar.moveCursor(delta)
                } else {
                    delegate?.keyboard(self, moveCursor: delta)
                }
            case Int(QJ_CMD_CLEAR_BEFORE_CURSOR):
                if let editor = inlineEditor {
                    let removed = editor.clearBeforeCursor()
                    if !removed.isEmpty {
                        offerUndoClear(removed)
                    }
                } else if let bar = translateBar {
                    let removed = bar.clearBeforeCursor()
                    if !removed.isEmpty {
                        offerUndoClear(removed)
                    }
                } else {
                    delegate?.keyboardClearBeforeCursor(self)
                }
            case Int(QJ_CMD_INSERT_NEWLINE):
                if let editor = inlineEditor {
                    editor.insertNewline()
                } else if let bar = translateBar {
                    bar.commitCurrentOrNewline()
                } else {
                    delegate?.keyboardInsertNewline(self)
                }
            case Int(QJ_CMD_ADVANCE_INPUT_MODE):
                delegate?.keyboard(self, advanceInputModeWith: activeTouchEvent)
            case Int(QJ_CMD_HIDE_KEYBOARD):
                delegate?.keyboardHide(self)
            case Int(QJ_CMD_EDIT_ACTION):
                if let editor = inlineEditor {
                    editor.performEditAction(op: cmd.edit_op)
                } else {
                    delegate?.keyboard(self, editAction: cmd.edit_op, selecting: cmd.edit_selecting != 0)
                }
            case Int(QJ_CMD_OPEN_SETTINGS):
                delegate?.keyboardOpenSettings(self)
            case Int(QJ_CMD_OPEN_VOICE):
                delegate?.keyboardOpenVoice(self)
            case Int(QJ_CMD_OPEN_TRANSLATE):
                if hasNetworkAccess && CloudService.currentConfig().isConfigured {
                    openTranslateBar()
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
            case Int(QJ_CMD_EDIT_PHRASE):
                let group = decodeCommandText(cmd) ?? ""
                openPhraseEditor(handle: handle, indexPlusOne: cmd.delete_count, fallbackGroup: group)
            case Int(QJ_CMD_EDIT_CLIP):
                let text = decodeCommandText(cmd) ?? ""
                openClipEditor(handle: handle, index: cmd.delete_count, initialText: text)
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
                    if let editor = inlineEditor {
                        editor.insertPair(text, back: back)
                    } else if let bar = translateBar {
                        bar.insertPair(text, back: back)
                    } else {
                        delegate?.keyboard(self, commitText: text)
                        if back > 0 {
                            delegate?.keyboard(self, moveCursor: -back)
                        }
                    }
                }
            case Int(QJ_CMD_SKIP_CLOSER):
                if let closer = decodeCommandText(cmd) {
                    committed = true
                    hideBanner()
                    if let editor = inlineEditor {
                        editor.skipCloser(closer)
                    } else if let bar = translateBar {
                        bar.skipCloser(closer)
                    } else {
                        delegate?.keyboard(self, skipCloser: closer)
                    }
                }
            case Int(QJ_CMD_DELETE_PAIR):
                hideBanner()
                let pair = decodeCommandText(cmd) ?? ""
                let chars = Array(pair)
                if chars.count >= 2 {
                    let open = String(chars[0])
                    let close = String(chars[1...])
                    if let editor = inlineEditor {
                        editor.deletePair(open: open, close: close)
                    } else if let bar = translateBar {
                        bar.deletePair(open: open, close: close)
                    } else {
                        delegate?.keyboard(self, deletePairOpen: open, close: close)
                    }
                } else if let editor = inlineEditor {
                    editor.deleteBackward(1)
                } else if let bar = translateBar {
                    bar.deleteBackward(1)
                } else {
                    delegate?.keyboard(self, deleteBackward: 1)
                }
            case Int(QJ_CMD_SHOW_NOTICE):
                if let text = decodeCommandText(cmd), !text.isEmpty {
                    showBanner(text)
                }
            case Int(QJ_CMD_PREPARE_BACKSPACE):
                if let editor = inlineEditor {
                    setBeforeBackspace(editor.textBeforeCursor())
                } else if let bar = translateBar {
                    setBeforeBackspace(bar.textBeforeCursor())
                } else {
                    delegate?.keyboardPrepareBackspace(self)
                }
            case Int(QJ_CMD_DELETE_LINE):
                if let editor = inlineEditor {
                    let toDelete = applyDeleteLine(remaining: editor.textBeforeCursor())
                    if !toDelete.isEmpty {
                        editor.deleteBackward(toDelete.count)
                    }
                } else if let bar = translateBar {
                    let toDelete = applyDeleteLine(remaining: bar.textBeforeCursor())
                    if !toDelete.isEmpty {
                        bar.deleteBackward(toDelete.count)
                    }
                } else {
                    delegate?.keyboardDeleteLine(self)
                }
            case Int(QJ_CMD_DELETE_WORD):
                if let editor = inlineEditor {
                    let toDelete = applyDeleteWord(remaining: editor.textBeforeCursor())
                    if !toDelete.isEmpty {
                        editor.deleteBackward(toDelete.count)
                    }
                } else if let bar = translateBar {
                    let toDelete = applyDeleteWord(remaining: bar.textBeforeCursor())
                    if !toDelete.isEmpty {
                        bar.deleteBackward(toDelete.count)
                    }
                } else {
                    delegate?.keyboardDeleteWord(self)
                }
            case Int(QJ_CMD_DELETE_DRAG_STEP):
                let steps = max(1, Int(cmd.delete_count))
                if let editor = inlineEditor {
                    for _ in 0..<steps {
                        guard let toDelete = applyDeleteDragStep(remaining: editor.textBeforeCursor()) else { break }
                        if !toDelete.isEmpty {
                            editor.deleteBackward(toDelete.count)
                        }
                    }
                } else if let bar = translateBar {
                    for _ in 0..<steps {
                        guard let toDelete = applyDeleteDragStep(remaining: bar.textBeforeCursor()) else { break }
                        if !toDelete.isEmpty {
                            bar.deleteBackward(toDelete.count)
                        }
                    }
                } else {
                    delegate?.keyboard(self, deleteDragSteps: steps)
                }
            case Int(QJ_CMD_END_DELETE_DRAG):
                if let editor = inlineEditor {
                    finishDeleteDrag(nowBeforeCursor: editor.textBeforeCursor())
                } else if let bar = translateBar {
                    finishDeleteDrag(nowBeforeCursor: bar.textBeforeCursor())
                } else {
                    delegate?.keyboardEndDeleteDrag(self)
                }
            default:
                break
            }
        }
    }
}
