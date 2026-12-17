// 剪贴板面板里图片卡片的缩略图叠加层。

import CoreGraphics
import ImageIO
import QuartzCore
import UIKit

extension QingjianKeyboardView {
    // MARK: - 剪贴板 96pt 图片缩略图叠加层

    private func syncClipboardThumbnails(handle: OpaquePointer) {
        if qj_mobile_has_open_panel(handle) == 0 {
            if clipThumbContainer != nil || !clipThumbCache.isEmpty {
                clearClipThumbnailOverlay()
            }
            return
        }
        var outLen: Int = 0
        guard let ptr = qj_mobile_visible_clipboard_images_json(handle, &outLen), outLen > 0 else {
            if clipThumbContainer != nil {
                clipThumbContainer?.removeFromSuperview()
                clipThumbContainer = nil
                lastClipSlotsKey = ""
            }
            return
        }
        let data = Data(bytes: ptr, count: outLen)
        let key = "\(isDarkAppearance ? 1 : 0):\(currentThemeId):" + String(decoding: data, as: UTF8.self)
        if key == lastClipSlotsKey, clipThumbContainer != nil {
            return
        }
        guard let slots = try? JSONDecoder().decode([RawClipboardImageSlot].self, from: data),
              !slots.isEmpty else {
            clearClipThumbnailOverlay()
            return
        }
        lastClipSlotsKey = key

        let container: UIView
        if let existing = clipThumbContainer {
            container = existing
            for sub in container.subviews {
                sub.removeFromSuperview()
            }
        } else {
            let created = UIView()
            created.isUserInteractionEnabled = false
            created.clipsToBounds = true
            addSubview(created)
            clipThumbContainer = created
            container = created
            bringOverlaysToFront()
        }
        let topOff = surfaceTopOffsetPt
        container.frame = CGRect(
            x: 0,
            y: topOff,
            width: bounds.width,
            height: max(1.0, bounds.height - topOff)
        )

        let scale = max(1.0, effectiveScale)
        let cardBg = isDarkAppearance
            ? UIColor(red: 0x2A / 255.0, green: 0x2D / 255.0, blue: 0x33 / 255.0, alpha: 1.0)
            : UIColor.white
        var activePaths = Set<String>()

        for slot in slots {
            activePaths.insert(slot.path)
            let targetPx = max(96, Int(slot.h * 1.25))
            let img: UIImage?
            if let cached = clipThumbCache[slot.path] {
                img = cached
            } else if let decoded = ImagePreviewOverlay.decodeThumbnail(path: slot.path, maxPixelSize: targetPx) {
                clipThumbCache[slot.path] = decoded
                img = decoded
            } else {
                img = nil
            }
            guard let image = img else { continue }

            let clipY = CGFloat(slot.clipTop) / scale
            let clipH = max(0.0, CGFloat(slot.clipBottom - slot.clipTop) / scale)
            let maskView = UIView(frame: CGRect(x: 0, y: clipY, width: container.bounds.width, height: clipH))
            maskView.clipsToBounds = true
            maskView.isUserInteractionEnabled = false

            let slotX = CGFloat(slot.x) / scale
            let slotY = CGFloat(slot.y) / scale - clipY
            let slotW = CGFloat(slot.w) / scale
            let slotH = CGFloat(slot.h) / scale

            // 用卡片底色覆盖 Rust 底层 `[图片]` 占位字，再按原图宽高比绘制 96pt 缩略图
            let bgCover = UIView(frame: CGRect(x: slotX, y: slotY, width: slotW, height: slotH))
            bgCover.backgroundColor = cardBg
            maskView.addSubview(bgCover)

            let aspectW: CGFloat
            if image.size.height > 0 {
                aspectW = min(slotW, image.size.width * slotH / image.size.height)
            } else {
                aspectW = slotW
            }
            let iv = UIImageView(frame: CGRect(x: slotX, y: slotY, width: aspectW, height: slotH))
            iv.image = image
            iv.contentMode = .scaleAspectFit
            iv.layer.cornerRadius = 6.0
            iv.clipsToBounds = true
            maskView.addSubview(iv)

            container.addSubview(maskView)
        }

        // 及时淘汰滑出视野外的图片缩略图缓存
        if clipThumbCache.count > activePaths.count + 4 {
            clipThumbCache = clipThumbCache.filter { activePaths.contains($0.key) }
        }
    }

    func bringOverlaysToFront() {
        if let editor = inlineEditor { bringSubviewToFront(editor) }
        if let preview = imagePreviewOverlay { bringSubviewToFront(preview) }
        if let neon = neonOverlay { bringSubviewToFront(neon) }
        if let otp = otpChipContainer { bringSubviewToFront(otp) }
        if let banner = bannerLabel { bringSubviewToFront(banner) }
        #if DEBUG
        bringSubviewToFront(hudBar)
        #endif
    }

    func clearClipThumbnailOverlay() {
        clipThumbContainer?.removeFromSuperview()
        clipThumbContainer = nil
        clipThumbCache.removeAll(keepingCapacity: false)
        lastClipSlotsKey = ""
    }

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
        syncClipboardThumbnails(handle: h)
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
