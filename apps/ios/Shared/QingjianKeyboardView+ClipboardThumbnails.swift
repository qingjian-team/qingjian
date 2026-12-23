// 定时器驱动、本地设置同步与零拷贝帧呈屏（缩略图与浮层由 Rust 画进同一帧）。

import CoreGraphics
import QuartzCore
import UIKit

extension QingjianKeyboardView {
    func applyLocalSetting(key: String, value: String) {
        let truthy = value == "true" || value == "1"
        switch key {
        case "haptic":
            hapticEnabled = truthy
        case "traditional":
            isTraditional = truthy
        case "theme":
            if !value.isEmpty {
                currentThemeId = value
            }
        default:
            break
        }
    }

    func scheduleTick(afterMs: UInt64) {
        cancelTickTimer()
        guard afterMs > 0 else { return }
        let timer = DispatchSource.makeTimerSource(queue: .main)
        timer.schedule(deadline: .now() + .milliseconds(Int(afterMs)))
        timer.setEventHandler { [weak self] in
            self?.handleTick()
        }
        tickTimer = timer
        timer.resume()
    }

    func cancelTickTimer() {
        tickTimer?.cancel()
        tickTimer = nil
    }

    private func handleTick() {
        guard let h = handle else { return }
        let nowMs = UInt64(CACurrentMediaTime() * 1000.0)
        let res = qj_mobile_tick(h, nowMs)
        triggerHaptic(flags: res.haptic)
        let committed = drainCommands(handle: h)
        syncMarkedText(handle: h, committed: committed)
        scheduleTick(afterMs: res.next_tick_ms)
        if res.needs_render != 0 {
            renderIfNeeded(force: false)
        }
    }

    func updatePeak(frameMs: Double) {
        let now = CACurrentMediaTime()
        if now - peakWindowStart > 10.0 || frameMs > peakFrameMs {
            peakFrameMs = frameMs
            peakWindowStart = now
        }
    }

    func renderIfNeeded(force: Bool) {
        guard let h = handle else { return }
        let t0 = CACurrentMediaTime()
        // 把整帧 CoreText 栅格化与 CGImage 贴屏统一包在 autoreleasepool 内，避免连划期间 ObjC/CoreGraphics 临时对象滞留
        var dirty = QjDirtyRect()
        var frameWidth: UInt32 = 0
        var frameHeight: UInt32 = 0
        var didPresent = false
        autoreleasepool {
            dirty = qj_mobile_render(h)
            if !force && (dirty.width == 0 || dirty.height == 0) {
                return
            }

            let view = qj_mobile_frame_view(h)
            guard let pixels = view.pixels, view.width > 0, view.height > 0, view.byte_len > 0 else {
                return
            }
            frameWidth = view.width
            frameHeight = view.height

            guard let provider = CGDataProvider(
                dataInfo: nil,
                data: pixels,
                size: view.byte_len,
                releaseData: { _, _, _ in }
            ) else {
                return
            }

            guard let cgImage = CGImage(
                width: Int(view.width),
                height: Int(view.height),
                bitsPerComponent: 8,
                bitsPerPixel: 32,
                bytesPerRow: Int(view.stride_bytes),
                space: colorSpace,
                bitmapInfo: bitmapInfo,
                provider: provider,
                decode: nil,
                shouldInterpolate: false,
                intent: .defaultIntent
            ) else {
                return
            }

            CATransaction.begin()
            CATransaction.setDisableActions(true)
            surfaceLayer.contentsScale = effectiveScale
            surfaceLayer.contents = cgImage
            CATransaction.commit()
            didPresent = true
        }

        guard didPresent else { return }
        let renderMs = (CACurrentMediaTime() - t0) * 1000.0

        a11yDirty = true
        if UIAccessibility.isVoiceOverRunning {
            rebuildAccessibilityElements()
            if cachedA11yElements.count != lastA11yCount {
                lastA11yCount = cachedA11yElements.count
                UIAccessibility.post(notification: .layoutChanged, argument: nil)
            }
        }

        var footprint = MemoryProbe.physFootprintMB()
        let now = CACurrentMediaTime()
        let totalPixels = Double(frameWidth) * Double(frameHeight)
        let dirtyRatio = totalPixels > 0
            ? (Double(dirty.width) * Double(dirty.height) / totalPixels) * 100.0
            : 0.0
        if (dirtyRatio >= 95.0 || footprint > 32.0) && now - lastReclaimTime >= 0.5 {
            lastReclaimTime = now
            MemoryProbe.reclaimMallocCaches()
            footprint = MemoryProbe.physFootprintMB()
        }
        if footprint > peakFootprintMB {
            peakFootprintMB = footprint
        }

        lastRenderMs = renderMs
        updatePeak(frameMs: lastTouchMs + renderMs)

        #if DEBUG
        hudLabel.text = String(
            format: "T %.1fms · R %.1fms(%.0f%%) · P %.1fms · FP %.1f/%.1fM",
            lastTouchMs,
            renderMs,
            dirtyRatio,
            peakFrameMs,
            footprint,
            peakFootprintMB
        )
        hudLabel.textColor = peakFrameMs > 8.3
            ? UIColor(red: 1.0, green: 0x8A / 255.0, blue: 0x65 / 255.0, alpha: 1.0)
            : UIColor(red: 0xE8 / 255.0, green: 0xF5 / 255.0, blue: 0xE9 / 255.0, alpha: 1.0)
        #endif

        delegate?.keyboard(
            self,
            didUpdateTelemetry: KeyboardTelemetry(
                lastTouchMs: lastTouchMs,
                lastRenderMs: renderMs,
                peakFrameMs: peakFrameMs,
                dirtyRatioPct: dirtyRatio,
                currentFootprintMB: footprint,
                peakFootprintMB: peakFootprintMB
            )
        )
    }
}
