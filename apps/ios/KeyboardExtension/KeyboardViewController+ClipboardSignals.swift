// 剪贴板验证码识别与局域网同步霓虹灯。

import os.log
import Photos
import UIKit
import UniformTypeIdentifiers

extension KeyboardViewController {
    // MARK: - 剪贴板验证码识别 & 局域网同步霓虹灯

    /// 密码、电话、邮箱、网址输入框不提示验证码。
    private func acceptsVerificationCode() -> Bool {
        if textDocumentProxy.isSecureTextEntry == true {
            return false
        }
        switch textDocumentProxy.keyboardType ?? .default {
        case .phonePad, .namePhonePad, .emailAddress, .URL, .webSearch:
            return false
        default:
            return true
        }
    }

    /// 等键盘显示、高度定下来再读剪贴板：读取可能弹出系统的粘贴授权框，主线程会一直停到用户选完。
    func scheduleClipboardOtpCheck() {
        otpCheckGeneration &+= 1
        let generation = otpCheckGeneration
        DispatchQueue.main.async { [weak self] in
            guard let self,
                  self.otpCheckGeneration == generation,
                  self.view.window != nil,
                  self.keyboardView.delegate === self else {
                return
            }
            self.checkClipboardOtpIfEligible()
        }
    }

    private func checkClipboardOtpIfEligible() {
        guard SharedStore.verificationClipboard, hasFullAccess, acceptsVerificationCode() else {
            keyboardView.hideOtpSuggestion()
            return
        }
        let pb = UIPasteboard.general
        let changeCount = pb.changeCount
        guard changeCount != Self.consumedOtpChangeCount else {
            keyboardView.hideOtpSuggestion()
            return
        }
        let now = CACurrentMediaTime()
        let code: String
        let remaining: TimeInterval
        if changeCount == Self.cachedOtpChangeCount {
            guard let cached = Self.cachedOtpCode, now < Self.cachedOtpExpiresAt else {
                keyboardView.hideOtpSuggestion()
                return
            }
            code = cached
            remaining = Self.cachedOtpExpiresAt - now
        } else {
            Self.cachedOtpChangeCount = changeCount
            Self.cachedOtpCode = nil
            Self.cachedOtpExpiresAt = 0
            guard pb.hasStrings, let text = pb.string, !text.isEmpty,
                  let found = SharedStore.detectOtp(in: text) else {
                keyboardView.hideOtpSuggestion()
                return
            }
            code = found.code
            remaining = 120.0
            Self.cachedOtpCode = code
            Self.cachedOtpExpiresAt = now + remaining
        }
        keyboardView.showOtpSuggestion(code: code, expiresIn: remaining) {
            Self.consumedOtpChangeCount = changeCount
        }
    }

    func registerSyncNeonObserver() {
        guard !neonDarwinRegistered else { return }
        neonDarwinRegistered = true
        let center = CFNotificationCenterGetDarwinNotifyCenter()
        let ptr = Unmanaged.passUnretained(self).toOpaque()
        CFNotificationCenterAddObserver(
            center,
            ptr,
            { _, observer, _, _, _ in
                guard let observer else { return }
                let vc = Unmanaged<KeyboardViewController>.fromOpaque(observer).takeUnretainedValue()
                DispatchQueue.main.async {
                    vc.handleSyncNeonDarwinEvent()
                }
            },
            SharedStore.darwinClipboardNeonName as CFString,
            nil,
            .deliverImmediately
        )
    }

    func unregisterSyncNeonObserver() {
        guard neonDarwinRegistered else { return }
        neonDarwinRegistered = false
        let center = CFNotificationCenterGetDarwinNotifyCenter()
        let ptr = Unmanaged.passUnretained(self).toOpaque()
        CFNotificationCenterRemoveObserver(
            center,
            ptr,
            CFNotificationName(SharedStore.darwinClipboardNeonName as CFString),
            nil
        )
    }

    private func handleSyncNeonDarwinEvent() {
        guard let event = SharedStore.readSyncNeonEvent(),
              event.seq != lastSyncNeonSeq,
              Date().timeIntervalSince1970 - event.at < 15.0 else {
            return
        }
        lastSyncNeonSeq = event.seq
        if SharedStore.clipboardSyncNeon {
            keyboardView.triggerSyncNeon(phase: event.phase, speed: event.speed)
        }
        if event.phase == "finished" {
            keyboardView.refreshClipboard()
            scheduleClipboardOtpCheck()
        }
    }

    /// 零解码透传图片原始字节到系统剪贴板，避免 12MP 位图解压触发 `.appex` 48MB Jetsam。
    func keyboard(_ view: QingjianKeyboardView, commitImagePath path: String) {
        guard hasFullAccess else {
            keyboardView.showBanner("请先开启「允许完全访问」以复制图片")
            return
        }
        let url = URL(fileURLWithPath: path)
        guard let data = try? Data(contentsOf: url, options: .mappedIfSafe), !data.isEmpty else {
            keyboardView.showBanner("图片文件不存在")
            return
        }
        let utType = UTType(filenameExtension: url.pathExtension)?.identifier ?? UTType.png.identifier
        UIPasteboard.general.setData(data, forPasteboardType: utType)
        keyboardView.showBanner("图片已复制，请在输入框长按粘贴")
    }

    /// 直接以文件 URL 写入相册，全程零位图解码，避免扩展 OOM。
    func keyboard(_ view: QingjianKeyboardView, saveImagePath path: String) {
        guard hasFullAccess else {
            keyboardView.showBanner("请先开启「允许完全访问」以保存图片")
            return
        }
        let url = URL(fileURLWithPath: path)
        guard FileManager.default.fileExists(atPath: path) else {
            keyboardView.showBanner("图片文件不存在")
            return
        }
        PHPhotoLibrary.requestAuthorization(for: .addOnly) { [weak self] status in
            guard status == .authorized || status == .limited else {
                DispatchQueue.main.async {
                    self?.keyboardView.showBanner("请在系统设置中允许「青简」添加照片")
                }
                return
            }
            PHPhotoLibrary.shared().performChanges({
                let req = PHAssetCreationRequest.forAsset()
                req.addResource(with: .photo, fileURL: url, options: nil)
            }) { success, _ in
                DispatchQueue.main.async {
                    self?.keyboardView.showBanner(success ? "已保存到相册" : "保存相册失败")
                }
            }
        }
    }

    func keyboard(_ view: QingjianKeyboardView, didUpdateTelemetry telemetry: KeyboardTelemetry) {
        let now = CACurrentMediaTime()
        if abs(telemetry.currentFootprintMB - lastLoggedFootprintMB) >= 1.0 || (now - lastLogTime) >= 5.0 {
            lastLoggedFootprintMB = telemetry.currentFootprintMB
            lastLogTime = now
            os_log(
                "appex telemetry: render=%.2fms dirty=%.0f%% cur=%.2fMB peak=%.2fMB",
                log: Self.log,
                type: .info,
                telemetry.lastRenderMs,
                telemetry.dirtyRatioPct,
                telemetry.currentFootprintMB,
                telemetry.peakFootprintMB
            )
        }
        let curOverThreshold = telemetry.currentFootprintMB > 38.0
        let newPeakJump = telemetry.peakFootprintMB > 38.0
            && telemetry.peakFootprintMB >= Self.lastLoggedPeakFootprintMB + 1.0
        let significantJump = telemetry.peakFootprintMB >= Self.lastLoggedPeakFootprintMB + 2.0
        if (curOverThreshold || newPeakJump)
            && (Self.lastHighFootprintLogTime == 0.0 || (now - Self.lastHighFootprintLogTime) >= 10.0 || significantJump)
        {
            Self.lastHighFootprintLogTime = now
            Self.lastLoggedPeakFootprintMB = max(Self.lastLoggedPeakFootprintMB, telemetry.peakFootprintMB)
            os_log(
                "High phys_footprint warning: cur=%.2f MB peak=%.2f MB",
                log: Self.log,
                type: .fault,
                telemetry.currentFootprintMB,
                telemetry.peakFootprintMB
            )
            DiagnosticsLog.warn(String(
                format: "appex high_fp cur=%.2fMB peak=%.2fMB render=%.2fms",
                telemetry.currentFootprintMB,
                telemetry.peakFootprintMB,
                telemetry.lastRenderMs
            ))
        }
    }
}
