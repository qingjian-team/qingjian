// 真机端到端验收与多轮内存监控（`--parity-verify` 启动，仅 Debug 编译）。

import AVFoundation
import Photos
import Speech
import UIKit
import UniformTypeIdentifiers

#if DEBUG
extension HomeViewController {
    /// 真机端到端全功能对齐验收 + 10 轮收起/重开/面板/图片内存监控（`--parity-verify` 启动）。
    func runRealDeviceParityVerification() {
        var passCount = 0
        var failCount = 0
        func check(_ name: String, _ ok: Bool, _ detail: String = "") {
            if ok {
                passCount += 1
                print("PARITY_PASS [\(name)] \(detail)")
            } else {
                failCount += 1
                print("PARITY_FAIL [\(name)] \(detail)")
            }
            fflush(stdout)
        }

        let savedHeight = SharedStore.heightPercent
        let savedLayout = SharedStore.keyboardLayout
        let savedLang = SharedStore.language
        let savedTrad = SharedStore.traditional
        let savedHapticLevel = SharedStore.hapticLevel
        let savedShowPeriodKey = SharedStore.showPeriodKey
        let savedNineKeyPunct = SharedStore.nineKeyPunctJson
        let savedCommonSymbols = SharedStore.commonSymbolsJson
        let savedPinCommonSymbols = SharedStore.pinCommonSymbols
        let userDir = SharedStore.userDataDirectory()
        let clipFile = userDir?.appendingPathComponent("clipboard.jsonl")
        let phraseFile = userDir?.appendingPathComponent("phrases.tsv")
        let demotedFile = userDir?.appendingPathComponent("user-demoted.tsv")
        let clipBackup = clipFile.flatMap { try? Data(contentsOf: $0) }
        let phraseBackup = phraseFile.flatMap { try? Data(contentsOf: $0) }
        let demotedBackup = demotedFile.flatMap { try? Data(contentsOf: $0) }

        defer {
            SharedStore.heightPercent = savedHeight
            SharedStore.keyboardLayout = savedLayout
            SharedStore.language = savedLang
            SharedStore.traditional = savedTrad
            SharedStore.hapticLevel = savedHapticLevel
            SharedStore.showPeriodKey = savedShowPeriodKey
            SharedStore.nineKeyPunctJson = savedNineKeyPunct
            SharedStore.commonSymbolsJson = savedCommonSymbols
            SharedStore.pinCommonSymbols = savedPinCommonSymbols
            if let clipFile {
                if let clipBackup {
                    try? clipBackup.write(to: clipFile, options: .atomic)
                } else {
                    try? FileManager.default.removeItem(at: clipFile)
                }
            }
            if let phraseFile {
                if let phraseBackup {
                    try? phraseBackup.write(to: phraseFile, options: .atomic)
                } else {
                    try? FileManager.default.removeItem(at: phraseFile)
                }
            }
            if let demotedFile {
                if let demotedBackup {
                    try? demotedBackup.write(to: demotedFile, options: .atomic)
                } else {
                    try? FileManager.default.removeItem(at: demotedFile)
                }
            }
            embeddedKeyboard.configure(needsGlobeKey: true, themeId: SharedStore.themeId, traditional: savedTrad)
        }

        // 统一回到中文 26 键标准态开始验收
        SharedStore.keyboardLayout = "QWERTY"
        SharedStore.language = "CHINESE"
        SharedStore.traditional = false
        SharedStore.heightPercent = 100
        SharedStore.hapticLevel = 2
        syncPreferencesToEmbedded()

        let kb = embeddedKeyboard
        let scale = Float(kb.debugEffectiveScale)
        let (surfW, surfH) = kb.debugSurfaceSizePx
        let fpBase = MemoryProbe.physFootprintMB()
        print(String(format: "PARITY_START surface=%dx%d@%.1fx fp_base=%.2fMB", surfW, surfH, scale, fpBase))
        fflush(stdout)

        var t: UInt64 = 10_000
        func tapKey(_ label: String) -> Bool {
            t += 45
            if kb.debugTapNode(label: label, timeMs: t) {
                return true
            }
            return kb.debugTapNode(label: label.uppercased(), timeMs: t)
        }

        // 2A: 内联组句 setMarkedText & 上屏
        textView.text = ""
        textView.selectedRange = NSRange(location: 0, length: 0)
        let typed = ["n", "i", "h", "a", "o"].allSatisfy { tapKey($0) }
        let hasMarked = textView.markedTextRange != nil
        let markedStr = kb.debugLastMarkedPreedit
        let committedFirst = tapKey("你好")
        let clearedMarked = textView.markedTextRange == nil
        let fpAfter2A = MemoryProbe.physFootprintMB()
        check(
            "2A_inline_marked_text",
            typed && hasMarked && !markedStr.isEmpty && committedFirst && clearedMarked && textView.text == "你好",
            String(format: "marked='%@' text='%@' fp=%.2fMB", markedStr, textView.text ?? "", fpAfter2A)
        )

        // 2A2: 九宫格长句「我觉得其实还不错」+ 全 8 数字首键防内存暴涨回归
        SharedStore.keyboardLayout = "NINE_KEY"
        kb.configure(needsGlobeKey: true, themeId: SharedStore.themeId, traditional: false)
        textView.text = ""
        textView.selectedRange = NSRange(location: 0, length: 0)
        let fpBeforeNineKey = MemoryProbe.physFootprintMB()
        let nineKeyMap: [Character: String] = [
            "2": "ABC", "3": "DEF", "4": "GHI", "5": "JKL",
            "6": "MNO", "7": "PQRS", "8": "TUV", "9": "WXYZ",
        ]
        var nineKeyOk = true
        for ch in "96583337474442428286" {
            if let lbl = nineKeyMap[ch] {
                if !tapKey(lbl) { nineKeyOk = false }
            }
        }
        let nineKeyMarked = kb.debugLastMarkedPreedit
        _ = tapKey("空格")
        let nineKeyCommitted = textView.text ?? ""
        for ch in "23456789" {
            if let lbl = nineKeyMap[ch] {
                _ = tapKey(lbl)
                _ = tapKey("重输")
            }
        }
        let fpAfterNineKey = MemoryProbe.physFootprintMB()
        let nineKeyDelta = fpAfterNineKey - fpBeforeNineKey
        SharedStore.keyboardLayout = "QWERTY"
        kb.configure(needsGlobeKey: true, themeId: SharedStore.themeId, traditional: false)
        check(
            "2A2_nine_key_sentence_and_memory",
            nineKeyOk && nineKeyMarked == "wo'jue'de'qi'shi'hai'bu'cuo" && nineKeyCommitted == "我觉得其实还不错" && nineKeyDelta < 15.0,
            String(format: "marked='%@' text='%@' fp=%.2f->%.2fMB(delta=%+.2fMB)", nineKeyMarked, nineKeyCommitted, fpBeforeNineKey, fpAfterNineKey, nineKeyDelta)
        )

        // 2B: 光标前算式补全 & 邮箱后缀补全
        textView.text = "12+34="
        textView.selectedRange = NSRange(location: (textView.text as NSString).length, length: 0)
        kb.refreshCompletions(beforeCursor: "12+34=")
        let mathLabels = kb.debugNodeRects().filter { $0.role == "candidate" }.map(\.label)
        check("2B_math_completion", mathLabels.contains("46"), "candidates=\(mathLabels)")

        textView.text = "abc@"
        textView.selectedRange = NSRange(location: (textView.text as NSString).length, length: 0)
        kb.refreshCompletions(beforeCursor: "abc@")
        let mailLabels = kb.debugNodeRects().filter { $0.role == "candidate" }.map(\.label)
        check(
            "2B_email_completion",
            mailLabels.contains(where: { $0.contains(".com") }),
            "candidates=\(mailLabels.prefix(5))"
        )

        // 2C: 长按候选词删词 ShowNotice + 继续打字自动隐藏横幅（关闭释义以便精确测 forget_only 弹窗）
        let savedLearningLang = SharedStore.learningLanguage
        SharedStore.learningLanguage = "off"
        kb.configure(needsGlobeKey: true, themeId: SharedStore.themeId, traditional: false)
        textView.text = ""
        textView.selectedRange = NSRange(location: 0, length: 0)
        for ch in ["q", "i", "n", "g", "j", "i", "a", "n"] { _ = tapKey(ch) }
        _ = tapKey("空格")
        textView.text = ""
        textView.selectedRange = NSRange(location: 0, length: 0)
        for ch in ["q", "i", "n", "g", "j", "i", "a", "n"] { _ = tapKey(ch) }
        if let cand = kb.debugNodeRects().first(where: { $0.role == "candidate" }) {
            let cx = cand.x + cand.w * 0.5
            let cy = cand.y + cand.h * 0.5
            t += 60
            _ = kb.debugSendTouch(pointerId: 201, phase: QjTouchPhase(QJ_TOUCH_DOWN), xPx: cx, yPx: cy, timeMs: t)
            t += 450
            let holdRes = kb.debugTick(nowMs: t)
            // iOS native_choice_popup = false，删除气泡在候选条下方（strip_height_px + 25pt）
            let popupY = 62.0 * scale + 25.0 * scale
            t += 40
            _ = kb.debugSendTouch(pointerId: 201, phase: QjTouchPhase(QJ_TOUCH_MOVE), xPx: cx, yPx: popupY, timeMs: t)
            t += 40
            _ = kb.debugSendTouch(pointerId: 201, phase: QjTouchPhase(QJ_TOUCH_UP), xPx: cx, yPx: popupY, timeMs: t)
            let bannerShown = kb.debugHasBanner
            let bannerMsg = kb.debugBannerText ?? ""
            _ = tapKey("a")
            let bannerHiddenOnType = !kb.debugHasBanner
            check(
                "2C_delete_notice_and_autohide",
                (holdRes.haptic & UInt8(QJ_HAPTIC_HOLD)) != 0 && bannerShown && bannerHiddenOnType,
                "cand='\(cand.label)' hold_haptic=\(holdRes.haptic) banner='\(bannerMsg.trimmingCharacters(in: .whitespaces))' hidden_after_type=\(bannerHiddenOnType)"
            )
            SharedStore.learningLanguage = savedLearningLang
            kb.suspendSession()
            kb.configure(needsGlobeKey: true, themeId: SharedStore.themeId, traditional: false)
        } else {
            SharedStore.learningLanguage = savedLearningLang
            check("2C_delete_notice_and_autohide", false, "no candidate found")
        }

        // 3A: 成对标点补全、成对退格、跳过右半边（底排 Z/X 上滑角标 '(' / ')' 自动转全角 '（' / '）'）
        textView.text = ""
        textView.selectedRange = NSRange(location: 0, length: 0)
        func flickUpKey(_ label: String) -> Bool {
            guard let pt = kb.debugNodeCenter(label: label) ?? kb.debugNodeCenter(label: label.uppercased()) else {
                return false
            }
            t += 60
            _ = kb.debugSendTouch(pointerId: 210, phase: QjTouchPhase(QJ_TOUCH_DOWN), xPx: pt.0, yPx: pt.1, timeMs: t)
            t += 25
            _ = kb.debugSendTouch(pointerId: 210, phase: QjTouchPhase(QJ_TOUCH_MOVE), xPx: pt.0, yPx: pt.1 - 45.0 * scale, timeMs: t)
            t += 25
            _ = kb.debugSendTouch(pointerId: 210, phase: QjTouchPhase(QJ_TOUCH_UP), xPx: pt.0, yPx: pt.1 - 45.0 * scale, timeMs: t)
            return true
        }
        // 第一组：上滑 '(' 成对补全 -> 紧接按删除应成对删除
        let flicked1 = flickUpKey("Z")
        let afterPairText = textView.text ?? ""
        let afterPairLoc = textView.selectedRange.location
        _ = tapKey("删除")
        let afterDeletePairText = textView.text ?? ""
        // 第二组：上滑 '(' 成对补全 -> 上滑 ')' 跳过右半边不重复插入
        let flicked2 = flickUpKey("Z")
        let flickedRightParen = flickUpKey("X")
        let afterSkipText = textView.text ?? ""
        let afterSkipLoc = textView.selectedRange.location
        check(
            "3A_pair_commit_skip_delete",
            flicked1 && flicked2 && flickedRightParen && afterPairText == "（）" && afterPairLoc == 1
                && afterDeletePairText.isEmpty && afterSkipText == "（）" && afterSkipLoc == 2,
            "pair='\(afterPairText)'@\(afterPairLoc) del='\(afterDeletePairText)' skip='\(afterSkipText)'@\(afterSkipLoc)"
        )

        // 3B: 删除键上滑清空（PrepareBackspace 快照 + offerUndoClear 含首字完整恢复）
        textView.text = "测试上滑清空"
        textView.selectedRange = NSRange(location: (textView.text as NSString).length, length: 0)
        if let bs = kb.debugNodeCenter(label: "删除") {
            t += 60
            _ = kb.debugSendTouch(pointerId: 202, phase: QjTouchPhase(QJ_TOUCH_DOWN), xPx: bs.0, yPx: bs.1, timeMs: t)
            t += 30
            _ = kb.debugSendTouch(pointerId: 202, phase: QjTouchPhase(QJ_TOUCH_MOVE), xPx: bs.0, yPx: bs.1 - 72.0 * scale, timeMs: t)
            t += 30
            _ = kb.debugSendTouch(pointerId: 202, phase: QjTouchPhase(QJ_TOUCH_UP), xPx: bs.0, yPx: bs.1 - 72.0 * scale, timeMs: t)
            let clearedEmpty = (textView.text ?? "").isEmpty
            let undoOffered = kb.debugNodeCenter(label: "撤销") != nil
            _ = tapKey("撤销")
            let restoredText = textView.text ?? ""
            check(
                "3B_flick_clear_and_undo",
                clearedEmpty && undoOffered && restoredText == "测试上滑清空",
                "cleared=\(clearedEmpty) undo_btn=\(undoOffered) restored='\(restoredText)'"
            )
        } else {
            check("3B_flick_clear_and_undo", false, "backspace node not found")
        }

        // 3C: 删除键左拖删词 + 右滑放回（含词后空格无多余撤销，e06e162b #1）+ 下滑删整行与撤销（e06e162b #2）
        let prevDelLine = SharedStore.flickDeleteLine
        let prevDelWord = SharedStore.flickDeleteWord
        SharedStore.flickDeleteLine = true
        SharedStore.flickDeleteWord = true
        kb.configure(needsGlobeKey: false)
        if let bs = kb.debugNodeCenter(label: "删除") {
            let stepPx = 14.0 * scale
            // 1) "abc def ghi " 左拖 1 格再滑回起点：完整恢复含尾随空格且无多余「撤销」
            textView.text = "abc def ghi "
            textView.selectedRange = NSRange(location: (textView.text as NSString).length, length: 0)
            t += 60
            _ = kb.debugSendTouch(pointerId: 203, phase: QjTouchPhase(QJ_TOUCH_DOWN), xPx: bs.0, yPx: bs.1, timeMs: t)
            t += 30
            _ = kb.debugSendTouch(pointerId: 203, phase: QjTouchPhase(QJ_TOUCH_MOVE), xPx: bs.0 - stepPx * 1.3, yPx: bs.1, timeMs: t)
            let midDragText = textView.text ?? ""
            t += 30
            _ = kb.debugSendTouch(pointerId: 203, phase: QjTouchPhase(QJ_TOUCH_MOVE), xPx: bs.0 - stepPx * 0.15, yPx: bs.1, timeMs: t)
            t += 20
            _ = kb.debugSendTouch(pointerId: 203, phase: QjTouchPhase(QJ_TOUCH_UP), xPx: bs.0 - stepPx * 0.15, yPx: bs.1, timeMs: t)
            let backOriginText = textView.text ?? ""
            let noStaleUndo = kb.debugNodeCenter(label: "撤销") == nil

            // 2) 多行 "line1\nline two" 下滑删整行：仅删第二行，点撤销恢复完整第二行
            textView.text = "line1\nline two"
            textView.selectedRange = NSRange(location: (textView.text as NSString).length, length: 0)
            t += 60
            _ = kb.debugSendTouch(pointerId: 204, phase: QjTouchPhase(QJ_TOUCH_DOWN), xPx: bs.0, yPx: bs.1, timeMs: t)
            t += 30
            _ = kb.debugSendTouch(pointerId: 204, phase: QjTouchPhase(QJ_TOUCH_MOVE), xPx: bs.0, yPx: bs.1 + 36.0 * scale, timeMs: t)
            t += 30
            _ = kb.debugSendTouch(pointerId: 204, phase: QjTouchPhase(QJ_TOUCH_UP), xPx: bs.0, yPx: bs.1 + 36.0 * scale, timeMs: t)
            let afterLineDel = textView.text ?? ""
            let lineUndoBtn = kb.debugNodeCenter(label: "撤销") != nil
            _ = tapKey("撤销")
            let afterLineUndo = textView.text ?? ""

            check(
                "3C_delete_drag_restore_and_line",
                midDragText == "abc def " && backOriginText == "abc def ghi " && noStaleUndo
                    && afterLineDel == "line1\n" && lineUndoBtn && afterLineUndo == "line1\nline two",
                "mid='\(midDragText)' back='\(backOriginText)' no_undo=\(noStaleUndo) line_del='\(afterLineDel)' undo_btn=\(lineUndoBtn) line_undo='\(afterLineUndo)'"
            )
        } else {
            check("3C_delete_drag_restore_and_line", false, "backspace node not found")
        }
        SharedStore.flickDeleteLine = prevDelLine
        SharedStore.flickDeleteWord = prevDelWord
        kb.configure(needsGlobeKey: false)

        // 4A: 空格长按 QJ_HAPTIC_HOLD + UTF-16 跨 Emoji 移动光标（步距 14pt，左滑 28pt 退 2 字跨越 B 与 😀）
        // 临时关闭「长按空格说话」以测试纯空格移光标路径，测完立即恢复
        let prevVoiceHold = SharedStore.voiceHoldSpace
        SharedStore.voiceHoldSpace = false
        kb.configure(needsGlobeKey: false)
        textView.text = "A😀B"
        textView.selectedRange = NSRange(location: (textView.text as NSString).length, length: 0)
        if let sp = kb.debugNodeCenter(label: "空格") {
            t += 80
            _ = kb.debugSendTouch(pointerId: 203, phase: QjTouchPhase(QJ_TOUCH_DOWN), xPx: sp.0, yPx: sp.1, timeMs: t)
            t += 420
            let holdSp = kb.debugTick(nowMs: t)
            let hasHoldHaptic = (holdSp.haptic & UInt8(QJ_HAPTIC_HOLD)) != 0
            t += 30
            _ = kb.debugSendTouch(pointerId: 203, phase: QjTouchPhase(QJ_TOUCH_MOVE), xPx: sp.0 - 28.0 * scale, yPx: sp.1, timeMs: t)
            t += 30
            _ = kb.debugSendTouch(pointerId: 203, phase: QjTouchPhase(QJ_TOUCH_UP), xPx: sp.0 - 28.0 * scale, yPx: sp.1, timeMs: t)
            let cursorAfterMove = textView.selectedRange.location
            textView.insertText("X")
            let finalEmojiText = textView.text ?? ""
            check(
                "4A_space_hold_haptic_and_utf16_emoji_cursor",
                hasHoldHaptic && finalEmojiText == "AX😀B",
                "haptic=\(holdSp.haptic) cursor=\(cursorAfterMove) text='\(finalEmojiText)'"
            )
        } else {
            check("4A_space_hold_haptic_and_utf16_emoji_cursor", false, "space node not found")
        }
        SharedStore.voiceHoldSpace = prevVoiceHold
        kb.configure(needsGlobeKey: false)

        // 4A2: 剪贴板验证码识别 FFI + 胶囊 UI + 同步霓虹灯烟雾测试
        let otpHit = SharedStore.detectOtp(in: "【青简】验证码 618293，5分钟内有效")
        var otpCommitted = false
        kb.showOtpSuggestion(code: otpHit?.code ?? "") { otpCommitted = true }
        kb.hideOtpSuggestion()
        kb.triggerSyncNeon(phase: "started")
        kb.triggerSyncNeon(phase: "progress", speed: 2_000_000)
        kb.triggerSyncNeon(phase: "finished")
        check(
            "4A2_otp_ffi_and_sync_neon",
            otpHit?.code == "618293" && otpHit?.contextual == true && !otpCommitted,
            "code='\(otpHit?.code ?? "")' ctx=\(otpHit?.contextual ?? false)"
        )

        // 4B: Emoji 面板惯性滚动
        let fpBeforeEmoji = MemoryProbe.physFootprintMB()
        let openedEmoji = tapKey("表情")
        let bodyX = Float(surfW) * 0.5
        let bodyY = Float(surfH) * 0.72
        t += 60
        _ = kb.debugSendTouch(pointerId: 204, phase: QjTouchPhase(QJ_TOUCH_DOWN), xPx: bodyX, yPx: bodyY, timeMs: t)
        t += 16
        _ = kb.debugSendTouch(pointerId: 204, phase: QjTouchPhase(QJ_TOUCH_MOVE), xPx: bodyX, yPx: bodyY - 90.0 * scale, timeMs: t)
        t += 16
        let flingUp = kb.debugSendTouch(pointerId: 204, phase: QjTouchPhase(QJ_TOUCH_UP), xPx: bodyX, yPx: bodyY - 170.0 * scale, timeMs: t)
        var flingTicks = 0
        for _ in 0..<10 {
            t += 16
            let tr = kb.debugTick(nowMs: t)
            if tr.needs_render != 0 { flingTicks += 1 }
            if tr.next_tick_ms == 0 { break }
        }
        kb.debugClosePanel()
        let fpAfterEmoji = MemoryProbe.physFootprintMB()
        check(
            "4B_emoji_inertial_fling",
            openedEmoji && flingUp.next_tick_ms > 0 && flingTicks > 0,
            String(format: "opened=%d next_tick=%llu fling_frames=%d fp=%.2f->%.2fMB", openedEmoji ? 1 : 0, flingUp.next_tick_ms, flingTicks, fpBeforeEmoji, fpAfterEmoji)
        )

        // 4C: 高度调节拖拽 + 完成退出
        _ = tapKey("功能")
        let enteredResize = tapKey("键盘高度")
        let resizingBefore = kb.debugIsResizing()
        kb.debugResizeDrag(deltaPx: 36.0 * scale, done: false)
        kb.debugResizeDrag(deltaPx: 36.0 * scale, done: true)
        let pctAfterDrag = SharedStore.heightPercent
        let doneTapped = tapKey("完成")
        let resizingAfter = kb.debugIsResizing()
        SharedStore.heightPercent = 100
        updateEmbeddedHeight(percent: 100)
        check(
            "4C_resize_drag_and_done",
            enteredResize && resizingBefore && pctAfterDrag > 100 && doneTapped && !resizingAfter,
            "resizing=\(resizingBefore)->\(resizingAfter) pct=\(pctAfterDrag)"
        )

        // 4D: 剪贴板图片 96pt 缩略图 + 长按预览 + 剪贴板/常用语内联编辑浮条
        let testPng: Data = autoreleasepool {
            let fmt = UIGraphicsImageRendererFormat()
            fmt.scale = 1.0
            let renderer = UIGraphicsImageRenderer(size: CGSize(width: 800, height: 600), format: fmt)
            return renderer.pngData { ctx in
                UIColor.systemTeal.setFill()
                ctx.fill(CGRect(x: 0, y: 0, width: 800, height: 600))
            }
        }
        MemoryProbe.reclaimMallocCaches()
        let fpBeforeClip = MemoryProbe.physFootprintMB()
        kb.recordClipboardText("旧剪贴板内容")
        kb.recordClipboardImage(testPng, ext: "png")
        kb.debugOpenClipboardPanel(phrasesFirst: false)
        let fpThumb = MemoryProbe.physFootprintMB()
        let thumbCount = kb.debugClipThumbCount
        let imgPath = kb.debugFirstVisibleClipImagePath()
        var previewOpened = false
        var fpPreview = fpThumb
        var previewClosed = false
        if let imgPath {
            autoreleasepool {
                kb.debugShowImagePreview(path: imgPath)
                previewOpened = kb.debugHasImagePreview
                fpPreview = MemoryProbe.physFootprintMB()
                kb.debugDismissImagePreview()
                previewClosed = !kb.debugHasImagePreview
            }
        }
        check(
            "4D_clipboard_image_thumb_and_preview",
            thumbCount >= 1 && previewOpened && previewClosed,
            String(format: "thumbs=%d preview=%d->%d fp=%.2f->thumb:%.2f->prev:%.2fMB", thumbCount, previewOpened ? 1 : 0, previewClosed ? 0 : 1, fpBeforeClip, fpThumb, fpPreview)
        )

        // Rust 自绘剪贴板编辑浮条
        kb.debugOpenClipEditor(index: 1, text: "旧剪贴板内容")
        let clipEditorOpened = kb.debugHasInlineEditor && abs(extraTopHeightPt - 148.0) < 1.0
        _ = tapKey("a")
        _ = tapKey("完成")
        let clipEditorClosed = !kb.debugHasInlineEditor && extraTopHeightPt == 0.0
        kb.debugClosePanel()
        check(
            "4D_inline_clip_editor",
            clipEditorOpened && clipEditorClosed,
            "opened=\(clipEditorOpened) closed=\(clipEditorClosed)"
        )

        // Rust 自绘常用语编辑浮条（含正文组句不泄露到宿主 -> 切输入码直通 -> 保存）
        kb.debugOpenPhraseEditor(indexPlusOne: 0, group: "默认")
        let phraseEditorOpened = kb.debugHasInlineEditor && abs(extraTopHeightPt - 190.0) < 1.0
        _ = tapKey("n")
        _ = tapKey("i")
        let hostIsolated = kb.debugLastMarkedPreedit.isEmpty
        _ = tapKey("输入码")
        _ = tapKey("a")
        _ = tapKey("b")
        _ = tapKey("完成")
        let phraseEditorClosed = !kb.debugHasInlineEditor && extraTopHeightPt == 0.0
        kb.debugClosePanel()
        check(
            "4D_inline_phrase_editor",
            phraseEditorOpened && hostIsolated && phraseEditorClosed,
            "opened=\(phraseEditorOpened) host_isolated=\(hostIsolated) closed=\(phraseEditorClosed)"
        )

        // 5: 10 轮「重开 -> 打字 -> 切 Emoji 滚屏 -> 开剪贴板图片 -> 收起 suspendSession()」内存监控
        MemoryProbe.reclaimMallocCaches()
        let fpBeforeCycles = MemoryProbe.physFootprintMB()
        var cycleFps: [Double] = []
        var peakFp = max(fpBase, fpThumb, fpPreview, fpBeforeCycles)
        for cycle in 1...10 {
            autoreleasepool {
                kb.configure(needsGlobeKey: true, themeId: SharedStore.themeId, traditional: false)
                for ch in ["q", "i", "n", "g", "j", "i", "a", "n"] { _ = tapKey(ch) }
                _ = tapKey("空格")
                _ = tapKey("表情")
                t += 40
                _ = kb.debugSendTouch(pointerId: 300, phase: QjTouchPhase(QJ_TOUCH_DOWN), xPx: bodyX, yPx: bodyY, timeMs: t)
                t += 20
                _ = kb.debugSendTouch(pointerId: 300, phase: QjTouchPhase(QJ_TOUCH_MOVE), xPx: bodyX, yPx: bodyY - 100.0 * scale, timeMs: t)
                t += 20
                _ = kb.debugSendTouch(pointerId: 300, phase: QjTouchPhase(QJ_TOUCH_UP), xPx: bodyX, yPx: bodyY - 100.0 * scale, timeMs: t)
                kb.debugOpenClipboardPanel(phrasesFirst: false)
                peakFp = max(peakFp, MemoryProbe.physFootprintMB())
                kb.suspendSession()
            }
            let fpAfterCycle = MemoryProbe.physFootprintMB()
            cycleFps.append(fpAfterCycle)
            peakFp = max(peakFp, fpAfterCycle)
            if cycle == 1 || cycle == 3 || cycle == 5 || cycle == 10 {
                print(String(format: "PARITY_MEM cycle=%d fp_after_suspend=%.2fMB thumbs_cached=%d", cycle, fpAfterCycle, kb.debugClipThumbCacheCount))
                fflush(stdout)
            }
        }
        // 模拟扩展离屏收到系统内存警告，核验帧缓冲与缩略图缓存已真释放、且重启恢复不叠加内存
        // （iOS 18+/26 xzone_malloc 会把已释放的大块暂留在可复用桶里，phys_footprint 未必立刻低于 peak，
        // 故同时核验 Rust 帧缓冲已归零且恢复重建无净增）。
        kb.isHidden = true
        kb.handleMemoryWarning()
        let surfaceAfterMemWarn = kb.debugSurfaceSizePx
        let fpAfterMemWarn = MemoryProbe.physFootprintMB()
        kb.isHidden = false
        kb.configure(needsGlobeKey: true, themeId: SharedStore.themeId, traditional: false)
        let surfaceAfterRecover = kb.debugSurfaceSizePx
        let fpAfterRecover = MemoryProbe.physFootprintMB()
        let drift = (cycleFps.last ?? 0) - (cycleFps.first ?? 0)
        let buffersReleased = surfaceAfterMemWarn.0 == 0 && surfaceAfterMemWarn.1 == 0
        let buffersRecovered = surfaceAfterRecover.0 > 0 && surfaceAfterRecover.1 > 0
        let recoverDelta = fpAfterRecover - fpAfterMemWarn
        check(
            "5_memory_stability_10_cycles",
            drift < 3.0
                && kb.debugClipThumbCacheCount == 0
                && buffersReleased
                && buffersRecovered
                && fpAfterMemWarn <= peakFp + 0.5
                && recoverDelta < 3.0,
            String(
                format: "c1=%.2fMB c10=%.2fMB drift=%+.2fMB peak=%.2fMB offscreen_memwarn=%.2fMB(fb=%ux%u) recover=%.2fMB(fb=%ux%u,delta=%+.2fMB)",
                cycleFps.first ?? 0,
                cycleFps.last ?? 0,
                drift,
                peakFp,
                fpAfterMemWarn,
                surfaceAfterMemWarn.0,
                surfaceAfterMemWarn.1,
                fpAfterRecover,
                surfaceAfterRecover.0,
                surfaceAfterRecover.1,
                recoverDelta
            )
        )

        // 6A: 上屏后联想出现时，首次退格直接收起联想并删掉刚上屏的字（issue #1344）
        let savedFollowUps = SharedStore.followUps
        SharedStore.followUps = true
        syncPreferencesToEmbedded()
        textView.text = ""
        textView.selectedRange = NSRange(location: 0, length: 0)
        for ch in ["n", "i"] { _ = tapKey(ch) }
        _ = tapKey("空格")
        for ch in ["h", "a", "o"] { _ = tapKey(ch) }
        _ = tapKey("空格")
        textView.text = ""
        textView.selectedRange = NSRange(location: 0, length: 0)
        for ch in ["n", "i"] { _ = tapKey(ch) }
        _ = tapKey("空格")
        let committedBeforeBs = textView.text ?? ""
        let followUpsShown = !kb.debugNodeRects().filter { $0.role == "candidate" }.isEmpty
        _ = tapKey("删除")
        let textAfterOneBs = textView.text ?? ""
        let followUpsCleared = kb.debugNodeRects().filter { $0.role == "candidate" }.isEmpty
        SharedStore.followUps = savedFollowUps
        check(
            "6A_followup_backspace_1344",
            !committedBeforeBs.isEmpty && followUpsShown && textAfterOneBs.isEmpty && followUpsCleared,
            "before='\(committedBeforeBs)' followUps=\(followUpsShown) after='\(textAfterOneBs)' cleared=\(followUpsCleared)"
        )

        // 6B: 未学过的系统词库词长按降权 + 候选展开网格长按菜单（issue #1018）
        let savedLearnForDemote = SharedStore.learningLanguage
        SharedStore.learningLanguage = "off"
        kb.configure(needsGlobeKey: true, themeId: SharedStore.themeId, traditional: false)
        textView.text = ""
        textView.selectedRange = NSRange(location: 0, length: 0)
        for ch in ["t", "i", "a", "n", "q", "i"] { _ = tapKey(ch) }
        let candsBefore = kb.debugNodeRects().filter { $0.role == "candidate" }
        var stripDemoteOk = false
        var stripDemoteDetail = "no_candidate"
        if let second = candsBefore.first(where: { $0.label == "天启" }) ?? candsBefore.dropFirst().first {
            let cx = second.x + second.w * 0.5
            let cy = second.y + second.h * 0.5
            t += 60
            _ = kb.debugSendTouch(pointerId: 401, phase: QjTouchPhase(QJ_TOUCH_DOWN), xPx: cx, yPx: cy, timeMs: t)
            t += 450
            let hold = kb.debugTick(nowMs: t)
            let popupY = 62.0 * scale + 25.0 * scale
            t += 40
            _ = kb.debugSendTouch(pointerId: 401, phase: QjTouchPhase(QJ_TOUCH_MOVE), xPx: cx, yPx: popupY, timeMs: t)
            t += 40
            _ = kb.debugSendTouch(pointerId: 401, phase: QjTouchPhase(QJ_TOUCH_UP), xPx: cx, yPx: popupY, timeMs: t)
            let notice = kb.debugBannerText ?? ""
            let demotedContent = demotedFile.flatMap { try? String(contentsOf: $0, encoding: .utf8) } ?? ""
            stripDemoteOk = (hold.haptic & UInt8(QJ_HAPTIC_HOLD)) != 0
                && notice.contains(second.label)
                && demotedContent.contains(second.label)
            stripDemoteDetail = "word='\(second.label)' notice='\(notice.trimmingCharacters(in: .whitespaces))' persisted=\(demotedContent.contains(second.label))"
        }
        // 打开候选展开网格并长按第一格验证展开页长按气泡
        var gridLongPressOk = false
        var gridDetail = "no_expand"
        if let expand = kb.debugNodeRects().first(where: { $0.label.contains("展开") }) {
            let ex = expand.x + expand.w * 0.5
            let ey = expand.y + expand.h * 0.5
            t += 60
            _ = kb.debugSendTouch(pointerId: 402, phase: QjTouchPhase(QJ_TOUCH_DOWN), xPx: ex, yPx: ey, timeMs: t)
            t += 30
            _ = kb.debugSendTouch(pointerId: 402, phase: QjTouchPhase(QJ_TOUCH_UP), xPx: ex, yPx: ey, timeMs: t)
            if let gridCand = kb.debugNodeRects().first(where: { $0.role == "candidate" }) {
                let gx = gridCand.x + gridCand.w * 0.5
                let gy = gridCand.y + gridCand.h * 0.5
                t += 60
                _ = kb.debugSendTouch(pointerId: 403, phase: QjTouchPhase(QJ_TOUCH_DOWN), xPx: gx, yPx: gy, timeMs: t)
                t += 450
                let hold = kb.debugTick(nowMs: t)
                gridLongPressOk = (hold.haptic & UInt8(QJ_HAPTIC_HOLD)) != 0 && hold.needs_render != 0
                gridDetail = "gridWord='\(gridCand.label)' hold_haptic=\(hold.haptic) needs_render=\(hold.needs_render)"
                t += 30
                _ = kb.debugSendTouch(pointerId: 403, phase: QjTouchPhase(QJ_TOUCH_CANCEL), xPx: gx, yPx: gy, timeMs: t)
            }
            kb.debugClosePanel()
        }
        SharedStore.learningLanguage = savedLearnForDemote
        kb.suspendSession()
        kb.configure(needsGlobeKey: true, themeId: SharedStore.themeId, traditional: false)
        check("6B_demote_and_grid_longpress_1018", stripDemoteOk && gridLongPressOk, "\(stripDemoteDetail) | \(gridDetail)")

        // 7A: iOS 随包数据补齐验证（wubi86.qj / dicts/idioms.qj / levels-en.tsv / levels-ja.tsv）与五笔真实打字
        let dataDir = SharedStore.bundledDataDirectory()
        let requiredFiles = ["wubi86.qj", "dicts/idioms.qj", "levels-en.tsv", "levels-ja.tsv"]
        let missingFiles = requiredFiles.filter { rel in
            guard let base = dataDir else { return true }
            return !FileManager.default.fileExists(atPath: base.appendingPathComponent(rel).path)
        }
        SharedStore.keyboardLayout = "WUBI"
        kb.configure(needsGlobeKey: true, themeId: SharedStore.themeId, traditional: false)
        textView.text = ""
        textView.selectedRange = NSRange(location: 0, length: 0)
        // 五笔 86 二级简码 gg ->「五」（若未加载 wubi86.qj 回退拼音，gg 只会出「刚刚/哥哥」，不会出「五」）
        // 键帽无障碍标签为大写字母，显式指定 role: "key" 避免第二下误点候选条里的原样候选 "g"
        var tappedG: [Bool] = []
        for ch in ["G", "G"] {
            t += 45
            tappedG.append(kb.debugTapNode(label: ch, role: "key", timeMs: t))
        }
        let wubiPreedit = kb.debugLastMarkedPreedit
        let wubiCands = kb.debugNodeRects().filter { $0.role == "candidate" }.map(\.label)
        kb.suspendSession()
        SharedStore.keyboardLayout = "QWERTY"
        kb.configure(needsGlobeKey: true, themeId: SharedStore.themeId, traditional: false)
        check(
            "7A_ios_bundled_wubi_idioms_levels",
            missingFiles.isEmpty && tappedG.allSatisfy { $0 } && wubiCands.contains("五"),
            "missing=\(missingFiles) pre='\(wubiPreedit)' wubi_gg=\(wubiCands.prefix(4))"
        )

        // 7B: #1367 九宫格删空拼音后点左侧句号仍输出中文全角「。」
        SharedStore.keyboardLayout = "NINE_KEY"
        kb.configure(needsGlobeKey: true, themeId: SharedStore.themeId, traditional: false)
        textView.text = ""
        textView.selectedRange = NSRange(location: 0, length: 0)
        _ = tapKey("MNO")
        _ = tapKey("GHI")
        _ = tapKey("删除")
        _ = tapKey("删除")
        let tappedPeriod = tapKey("。") || tapKey(".")
        let afterNineKeyPeriod = textView.text ?? ""
        SharedStore.keyboardLayout = "QWERTY"
        kb.configure(needsGlobeKey: true, themeId: SharedStore.themeId, traditional: false)
        check(
            "7B_nine_key_backspace_period_1367",
            tappedPeriod && afterNineKeyPeriod == "。",
            "tapped=\(tappedPeriod) text='\(afterNineKeyPeriod)'"
        )

        // 7C: 非组句态（补全 / 联想）候选条右端是「关闭候选」，组句态恢复「展开候选」
        textView.text = "abc@"
        textView.selectedRange = NSRange(location: (textView.text as NSString).length, length: 0)
        kb.refreshCompletions(beforeCursor: "abc@")
        let compNodes = kb.debugNodeRects()
        let hasCloseInComp = compNodes.contains(where: { $0.label == "关闭候选" })
        let noExpandInComp = !compNodes.contains(where: { $0.label == "展开候选" })
        _ = tapKey("n")
        _ = tapKey("i")
        let composeNodes = kb.debugNodeRects()
        let hasExpandInCompose = composeNodes.contains(where: { $0.label == "展开候选" })
        kb.suspendSession()
        check(
            "7C_non_composing_close_strip",
            hasCloseInComp && noExpandInComp && hasExpandInCompose,
            "comp_close=\(hasCloseInComp) comp_no_expand=\(noExpandInComp) compose_expand=\(hasExpandInCompose)"
        )

        // 7D: #1370 空格旁句号键开关（关闭时隐藏句号键并把宽度并入空格，保留逗号）
        SharedStore.keyboardLayout = "QWERTY"
        SharedStore.showPeriodKey = true
        kb.configure(needsGlobeKey: true, themeId: SharedStore.themeId, traditional: false)
        let nodesPeriodOn = kb.debugNodeRects()
        let spaceOnW = nodesPeriodOn.first(where: { $0.label == "空格" })?.w ?? 0
        let hasPeriodOn = nodesPeriodOn.contains(where: { $0.role == "key" && ($0.label == "。" || $0.label == ".") })
        SharedStore.showPeriodKey = false
        kb.configure(needsGlobeKey: true, themeId: SharedStore.themeId, traditional: false)
        let nodesPeriodOff = kb.debugNodeRects()
        let spaceOffW = nodesPeriodOff.first(where: { $0.label == "空格" })?.w ?? 0
        let hasPeriodOff = nodesPeriodOff.contains(where: { $0.role == "key" && ($0.label == "。" || $0.label == ".") })
        let hasCommaOff = nodesPeriodOff.contains(where: { $0.role == "key" && ($0.label == "，" || $0.label == ",") })
        SharedStore.showPeriodKey = true
        kb.configure(needsGlobeKey: true, themeId: SharedStore.themeId, traditional: false)
        check(
            "7D_show_period_key_toggle_1370",
            hasPeriodOn && !hasPeriodOff && hasCommaOff && spaceOffW > spaceOnW + 20.0 * scale,
            String(format: "on=%d off=%d comma=%d space=%.0f->%.0f", hasPeriodOn ? 1 : 0, hasPeriodOff ? 1 : 0, hasCommaOff ? 1 : 0, spaceOnW, spaceOffW)
        )

        // 7E: #1375 / #1054 退格点按/连删与点击候选词均触发触觉反馈
        textView.text = ""
        textView.selectedRange = NSRange(location: 0, length: 0)
        for ch in ["n", "i"] { _ = tapKey(ch) }
        var candHapticOk = false
        if let cand = kb.debugNodeRects().first(where: { $0.role == "candidate" }) {
            let cx = cand.x + cand.w * 0.5
            let cy = cand.y + cand.h * 0.5
            t += 50
            let down = kb.debugSendTouch(pointerId: 410, phase: QjTouchPhase(QJ_TOUCH_DOWN), xPx: cx, yPx: cy, timeMs: t)
            candHapticOk = (down.haptic & UInt8(QJ_HAPTIC_TAP)) != 0
            t += 30
            _ = kb.debugSendTouch(pointerId: 410, phase: QjTouchPhase(QJ_TOUCH_UP), xPx: cx, yPx: cy, timeMs: t)
        }
        var bsDownHaptic = false
        var bsRepeatHaptic = false
        if let bs = kb.debugNodeRects().first(where: { $0.label == "删除" }) {
            let bx = bs.x + bs.w * 0.5
            let by = bs.y + bs.h * 0.5
            t += 50
            let down = kb.debugSendTouch(pointerId: 411, phase: QjTouchPhase(QJ_TOUCH_DOWN), xPx: bx, yPx: by, timeMs: t)
            bsDownHaptic = (down.haptic & UInt8(QJ_HAPTIC_TAP)) != 0
            t += 460
            let rep = kb.debugTick(nowMs: t)
            bsRepeatHaptic = (rep.haptic & UInt8(QJ_HAPTIC_TAP)) != 0
            t += 30
            _ = kb.debugSendTouch(pointerId: 411, phase: QjTouchPhase(QJ_TOUCH_UP), xPx: bx, yPx: by, timeMs: t)
        }
        kb.suspendSession()
        check(
            "7E_backspace_and_candidate_haptic_1375_1054",
            candHapticOk && bsDownHaptic && bsRepeatHaptic,
            "cand=\(candHapticOk) bs_down=\(bsDownHaptic) bs_repeat=\(bsRepeatHaptic)"
        )

        // 7F: #1017 九宫格左侧自定义标点顺序生效
        SharedStore.keyboardLayout = "NINE_KEY"
        SharedStore.nineKeyPunctJson = SharedStore.encodeSymbolListJson(["！", "？", "~", "。"])
        kb.configure(needsGlobeKey: true, themeId: SharedStore.themeId, traditional: false)
        let customSideLabels = kb.debugNodeRects().filter { $0.role == "side_item" }.map(\.label)
        SharedStore.nineKeyPunctJson = nil
        SharedStore.keyboardLayout = savedLayout
        kb.configure(needsGlobeKey: true, themeId: SharedStore.themeId, traditional: false)
        check(
            "7F_custom_nine_key_punct_1017",
            customSideLabels == ["！", "？", "~", "。"],
            "side=\(customSideLabels)"
        )

        // 7G: #1198 符号面板内置常用列表 FFI + 固定/自定义常用符号同步无异常
        let defaultsCommon = SharedStore.commonSymbolsPreset.defaults
        SharedStore.commonSymbolsJson = SharedStore.encodeSymbolListJson(["★", "→", "【】", "·"])
        SharedStore.pinCommonSymbols = true
        kb.configure(needsGlobeKey: true, themeId: SharedStore.themeId, traditional: false)
        let tappedSym = tapKey("打开符号面板")
        let symOpened = kb.debugHasOpenPanel()
        kb.debugClosePanel()
        SharedStore.commonSymbolsJson = nil
        SharedStore.pinCommonSymbols = false
        kb.configure(needsGlobeKey: true, themeId: SharedStore.themeId, traditional: false)
        check(
            "7G_pinned_common_symbols_1198",
            !defaultsCommon.isEmpty && tappedSym && symOpened,
            "defaults=\(defaultsCommon.count) opened=\(symOpened)"
        )

        // 7H: #907 笔画键盘
        peakFp = max(peakFp, verifyStrokeKeyboard(savedLayout: savedLayout, clock: &t, check: check))

        print("PARITY_VERIFY_RESULT pass=\(passCount) fail=\(failCount)")
        fflush(stdout)
        statusLabel.text = String(format: "验收 %d/%d · FP %.1f/%.1fM", passCount, passCount + failCount, fpAfterRecover, peakFp)

        if ProcessInfo.processInfo.arguments.contains("--bench-auto-exit") {
            DispatchQueue.main.asyncAfter(deadline: .now() + 0.5) {
                exit(failCount == 0 ? 0 : 2)
            }
        }
    }
}
#endif
