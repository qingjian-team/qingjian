// Rust 句柄的装配与同步：偏好、云桥接、通讯录、尺寸与零拷贝渲染、拼音行。

import CoreGraphics
import ImageIO
import QuartzCore
import UIKit

extension QingjianKeyboardView {
    // MARK: - Rust 句柄与零拷贝渲染

    var effectiveScale: CGFloat {
        window?.screen.scale ?? traitCollection.displayScale.nonZero ?? UIScreen.main.scale
    }

    var isDarkAppearance: Bool {
        switch SharedStore.appearanceMode {
        case "light": return false
        case "dark": return true
        default: return traitCollection.userInterfaceStyle == .dark
        }
    }

    private func currentMetrics() -> QjMetrics {
        let kbHeight = max(1.0, effectiveSurfaceHeightPt)
        return QjMetrics(
            width_pt: Float(bounds.width),
            height_pt: Float(kbHeight),
            scale: Float(effectiveScale),
            safe_bottom_pt: 0,
            needs_globe_key: needsGlobeKey ? 1 : 0,
            full_width_punct: SharedStore.fullWidthPunct ? 1 : 0,
            height_percent: UInt16(max(70, min(150, currentHeightPercent)))
        )
    }

    func acquireRustHandle() {
        guard let dataDir = SharedStore.bundledDataDirectory() else {
            assertionFailure("Missing bundled Data directory in app bundle")
            return
        }
        let userDir = SharedStore.userDataDirectory()
        let metrics = currentMetrics()
        clearSurfaceLayer()

        guard let h = SharedRustKeyboardStore.shared.acquire(
            for: self,
            dataDir: dataDir,
            userDir: userDir,
            metrics: metrics,
            dark: isDarkAppearance
        ) else {
            return
        }
        handle = h
        lastLoadedContactsStamp = nil
        applyStoredPreferences(handle: h)
        currentReturnLabel.withCString { cStr in
            qj_mobile_set_return_label(h, cStr)
        }
        lastMetricsKey = metricsKey()
        renderIfNeeded(force: true)
    }

    func applyStoredPreferences(handle: OpaquePointer) {
        SharedStore.mobileOptionsJson().withCString { cStr in
            _ = qj_mobile_set_options_json(handle, cStr)
        }
        applyAppearance(handle: handle)
        qj_mobile_set_traditional(handle, isTraditional ? 1 : 0)
        SharedStore.shuangpinScheme.withCString { cStr in
            _ = qj_mobile_set_shuangpin(
                handle,
                cStr,
                SharedStore.shuangpinRawPreedit ? 1 : 0,
                SharedStore.shuangpinHints ? 1 : 0
            )
        }
        SharedStore.codeScheme.withCString { cStr in
            _ = qj_mobile_set_code_scheme(
                handle,
                cStr,
                SharedStore.wubiMixed ? 1 : 0,
                SharedStore.wubiClearOnEmpty ? 1 : 0
            )
        }
        qj_mobile_set_english_candidates(handle, SharedStore.englishCandidates ? 1 : 0)
        qj_mobile_set_text_scales(handle, SharedStore.textScale, SharedStore.keyTextScale)
        qj_mobile_set_clipboard_limit(handle, UInt32(SharedStore.clipboardLimit))
        qj_mobile_set_code_highlight(handle, SharedStore.codeHighlight ? 1 : 0)
        // iOS 扩展严格受限 48MB 内存，滑行输入保持关闭，避免懒加载全词库 SwipeLexicon 抬高 phys_footprint
        qj_mobile_set_gesture_config(
            handle,
            SharedStore.flickSymbols ? 1 : 0,
            SharedStore.flickClear ? 1 : 0,
            SharedStore.spaceCursor ? 1 : 0,
            0
        )
        qj_mobile_set_delete_gestures(
            handle,
            SharedStore.flickDeleteLine ? 1 : 0,
            SharedStore.flickDeleteWord ? 1 : 0,
            SharedStore.flickDeleteByCharChinese ? 1 : 0,
            SharedStore.flickDeleteByCharEnglish ? 1 : 0
        )
        qj_mobile_set_flick_down_edit(handle, SharedStore.flickDownEdit ? 1 : 0)
        qj_mobile_set_layout_prefs(
            handle,
            SharedStore.thumbSideCode,
            SharedStore.longPressUpper ? 1 : 0
        )
        qj_mobile_set_show_period_key(handle, SharedStore.showPeriodKey ? 1 : 0)
        if let csv = SharedStore.toolbarCsv {
            csv.withCString { cStr in
                qj_mobile_set_toolbar_csv(handle, cStr)
            }
        } else {
            qj_mobile_set_toolbar_csv(handle, nil)
        }
        syncSymbolPrefs(handle: handle)
        qj_mobile_set_quick_toggles(
            handle,
            SharedStore.haptic ? 1 : 0,
            SharedStore.keyPopup ? 1 : 0,
            SharedStore.fullscreenAdapt ? 1 : 0,
            SharedStore.keepChinese ? 1 : 0
        )
        // 同步「长按空格说话」设置：若后台音频待命未开启，keyboardVoiceHoldStart 返回 false，Rust 自动回落为空格移光标
        qj_mobile_set_voice_hold_space(handle, SharedStore.voiceHoldSpace ? 1 : 0)
        restoreUserModeAndLanguage(handle: handle)
        qj_mobile_set_input_context(
            handle,
            currentInputContext.directInput ? 1 : 0,
            currentInputContext.plainPunctuation ? 1 : 0,
            currentInputContext.privateInput ? 1 : 0,
            currentInputContext.numbers ? 1 : 0
        )
        _ = qj_mobile_set_has_selection(handle, currentHasSelection ? 1 : 0)
        syncCloudBridge(handle: handle)
        syncContactsIfChanged(handle: handle)
        // 消费切方案/切模式/切语言可能入队的收尾命令，并同步 marked text，避免残留到下次按键
        let committed = drainCommands(handle: handle)
        syncMarkedText(handle: handle, committed: committed)
    }

    func setSurrounding(before: String, after: String) {
        guard let h = handle, qj_mobile_has_top_bar(h) == 0 else { return }
        before.withCString { bStr in
            after.withCString { aStr in
                qj_mobile_set_surrounding(h, bStr, aStr)
            }
        }
        pumpCloudBridge(handle: h)
    }

    private func syncCloudBridge(handle: OpaquePointer) {
        let predictOn = hasNetworkAccess && CloudService.shared.canRunAutomaticPredict()
        let glossOn = hasNetworkAccess && CloudService.shared.canRunGlossFill()
        qj_mobile_set_cloud_bridge(
            handle,
            CloudService.currentConfig().baseURL,
            CloudService.currentConfig().model,
            predictOn ? 1 : 0,
            glossOn ? 1 : 0
        )
    }

    func pumpCloudBridge(handle: OpaquePointer) {
        guard hasNetworkAccess else { return }
        if CloudService.shared.canRunAutomaticPredict() {
            var reqLen = 0
            if let ptr = qj_mobile_take_prediction_request_json(handle, &reqLen), reqLen > 0 {
                let reqJSON = String(decoding: UnsafeBufferPointer(start: ptr, count: reqLen), as: UTF8.self)
                CloudService.shared.submitPredictionRequestJSON(reqJSON) { [weak self] seq, status, response in
                    guard let self, let h = self.handle else { return }
                    let changed = qj_mobile_push_prediction_response(h, seq, status, response)
                    if changed != 0 {
                        self.renderIfNeeded(force: false)
                    }
                    // 接口拒了能改写的地方时 Rust 已排好重发
                    self.pumpCloudBridge(handle: h)
                }
            }
        }
        if CloudService.shared.canSendGloss {
            var glossLen = 0
            if let ptr = qj_mobile_take_gloss_request_json(handle, 8, &glossLen), glossLen > 0 {
                let requestJSON = String(decoding: UnsafeBufferPointer(start: ptr, count: glossLen), as: UTF8.self)
                CloudService.shared.submitGlossRequestJSON(requestJSON) { [weak self] id, status, response in
                    guard let self, let h = self.handle else { return }
                    let saved = qj_mobile_push_gloss_response(h, id, status, response)
                    if saved > 0 {
                        self.renderIfNeeded(force: false)
                    }
                    self.pumpCloudBridge(handle: h)
                }
            }
        }
    }

    private func syncContactsIfChanged(handle: OpaquePointer) {
        if !SharedStore.contactsEnabled {
            if lastLoadedContactsStamp != "off" {
                lastLoadedContactsStamp = "off"
                "[]".withCString { cStr in
                    _ = qj_mobile_set_contacts_with_details(handle, cStr, 0)
                }
            }
            return
        }
        guard let stamp = SharedStore.contactsFileStamp(),
              stamp != lastLoadedContactsStamp,
              let json = SharedStore.loadContactsJson() else {
            return
        }
        lastLoadedContactsStamp = stamp
        let details = SharedStore.contactDetails
        let loaded = json.withCString { cStr in
            qj_mobile_set_contacts_with_details(handle, cStr, details ? 1 : 0)
        }
        DiagnosticsLog.info("contacts synced count=\(loaded) details=\(details ? 1 : 0)")
    }

    private func syncSymbolPrefs(handle: OpaquePointer) {
        let pin: UInt8 = SharedStore.pinCommonSymbols ? 1 : 0
        let nk = SharedStore.nineKeyPunctJson
        let common = SharedStore.commonSymbolsJson
        let call: (UnsafePointer<CChar>?, UnsafePointer<CChar>?) -> Void = { nkPtr, commonPtr in
            qj_mobile_set_symbol_prefs(handle, nkPtr, commonPtr, pin)
        }
        switch (nk, common) {
        case let (a?, b?):
            a.withCString { ap in b.withCString { bp in call(ap, bp) } }
        case let (a?, nil):
            a.withCString { ap in call(ap, nil) }
        case let (nil, b?):
            b.withCString { bp in call(nil, bp) }
        case (nil, nil):
            call(nil, nil)
        }
    }

    private func restoreUserModeAndLanguage(handle: OpaquePointer) {
        let modeRaw = SharedStore.modeRaw(for: SharedStore.keyboardLayout)
        _ = qj_mobile_set_mode(handle, modeRaw)
        let langRaw = SharedStore.languageRaw(for: SharedStore.language)
        let partnerRaw = SharedStore.languageRaw(for: SharedStore.languagePartner)
        _ = qj_mobile_set_language(handle, langRaw, partnerRaw, SharedStore.keepChinese ? 1 : 0)
        qj_mobile_set_english_candidates(handle, SharedStore.englishCandidates ? 1 : 0)
    }

    func applyAppearance(handle: OpaquePointer) {
        let darkFlag: UInt8 = isDarkAppearance ? 1 : 0
        currentThemeId.withCString { cStr in
            qj_mobile_set_appearance(handle, cStr, darkFlag)
        }
    }

    private func metricsKey() -> (Int, Int, Int, Bool, Int, Int) {
        let kbHeight = max(0.0, effectiveSurfaceHeightPt)
        return (
            Int(bounds.width.rounded()),
            Int(kbHeight.rounded()),
            Int((effectiveScale * 100).rounded()),
            needsGlobeKey,
            currentHeightPercent,
            Int((SharedStore.textScale * 100).rounded())
        )
    }

    func syncSizeAndRender(force: Bool) {
        guard let h = handle else { return }
        let key = metricsKey()
        let sizeChanged = lastMetricsKey.map { $0 != key } ?? true
        if !force && !sizeChanged {
            renderIfNeeded(force: false)
            return
        }
        if sizeChanged {
            lastMetricsKey = key
            if bounds.width > 10, effectiveSurfaceHeightPt > 10 {
                layoutSurfaceLayer()
            }
            clearSurfaceLayer()
            qj_mobile_resize(h, currentMetrics())
        }
        renderIfNeeded(force: force || sizeChanged)
    }

    func decodeCommandText(_ cmd: QjCommand) -> String? {
        guard let ptr = cmd.text_ptr, cmd.text_len > 0 else { return nil }
        let buffer = UnsafeBufferPointer(start: ptr, count: cmd.text_len)
        return String(decoding: buffer, as: UTF8.self)
    }

    private func readPreedit(handle: OpaquePointer) -> String {
        var len: Int = 0
        guard let ptr = qj_mobile_preedit(handle, &len), len > 0 else {
            return ""
        }
        return String(decoding: UnsafeBufferPointer(start: ptr, count: len), as: UTF8.self)
    }

    func syncMarkedText(handle: OpaquePointer, committed: Bool) {
        let currentPreedit = readPreedit(handle: handle)
        if currentPreedit == lastMarkedPreedit && !committed {
            return
        }
        if !currentPreedit.isEmpty {
            hideBanner()
            delegate?.keyboard(self, setMarkedText: currentPreedit)
            DiagnosticsLog.verbose("marked set='\(currentPreedit)'", isPrivate: currentInputContext.privateInput)
        } else if !committed && !lastMarkedPreedit.isEmpty {
            delegate?.keyboardClearMarkedText(self)
            DiagnosticsLog.verbose("marked clear prev='\(lastMarkedPreedit)'", isPrivate: currentInputContext.privateInput)
        }
        lastMarkedPreedit = currentPreedit
    }
}

private extension CGFloat {
    var nonZero: CGFloat? { self > 0 ? self : nil }
}
