#if DEBUG
import CoreGraphics
import Foundation
import QuartzCore
import UIKit

/// M1 真机自动化压测：在真实 iPhone 上用随包只读 mmap 词库 + 轻量章句模型连续打中文整句，
/// 核验冷启耗时、单键脏矩形帧耗时（p50/p90/max）、真实中文产出、内存警告回落与 `phys_footprint` 峰值。
enum M1BenchRunner {
    static let didFinishNotification = Notification.Name("QingjianM1BenchDidFinish")

    static func runIfRequested() {
        guard ProcessInfo.processInfo.arguments.contains("--m1-bench") else { return }
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.3) {
            run()
        }
    }

    private static func run() {
        let baseFootprint = MemoryProbe.physFootprintMB()
        guard let dataDir = SharedStore.bundledDataDirectory() else {
            logLine("M1_BENCH_ERROR missing bundled Data directory")
            return
        }
        let userDir = SharedStore.userDataDirectory()
        let scale = Float(UIScreen.main.scale)
        let widthPt = Float(UIScreen.main.bounds.width)
        let heightPt: Float = 286.0

        let metrics = QjMetrics(
            width_pt: widthPt,
            height_pt: heightPt,
            scale: scale,
            safe_bottom_pt: 0,
            needs_globe_key: 1,
            full_width_punct: 1,
            height_percent: 100
        )

        let tInit0 = CACurrentMediaTime()
        let created: OpaquePointer? = dataDir.path.withCString { dataCStr in
            if let userPath = userDir?.path {
                return userPath.withCString { userCStr in
                    qj_mobile_create(dataCStr, userCStr, metrics, 0)
                }
            } else {
                return qj_mobile_create(dataCStr, nil, metrics, 0)
            }
        }
        let initMs = (CACurrentMediaTime() - tInit0) * 1000.0
        guard let handle = created else {
            logLine("M1_BENCH_ERROR qj_mobile_create returned nil")
            return
        }
        defer { qj_mobile_destroy(handle) }

        let afterInitFootprint = MemoryProbe.physFootprintMB()

        let tFirst0 = CACurrentMediaTime()
        let firstDirty = qj_mobile_render(handle)
        let firstRenderMs = (CACurrentMediaTime() - tFirst0) * 1000.0
        let view0 = qj_mobile_frame_view(handle)
        let afterFirstFootprint = MemoryProbe.physFootprintMB()

        // 模拟真实 iPhone 17 Pro Max 键盘上的字母坐标映射（与 QWERTY 10 单位网格一致）
        let keyCoords = buildQwertyCoords(widthPx: Float(view0.width), heightPx: Float(view0.height), scale: scale)

        let sentences = [
            "jintiantianqizhenbucuo",
            "qingjianshuruhaoyong",
            "womenyiqiquchihuoguo",
            "nihaoshijie",
            "zhongguorenmin",
            "xianzaikaishiceshi",
            // 快打高歧义长简拼压力串（复现之前 O(N²) 预选卡死与内存飙升）
            "hhfjjfyjjfthhffg",
            "hjfgfhfjhjgjjgyjbfg",
            "shshshshshshshshshsh",
            "jintiantianqizhenbucuowomenyiqiquchihuoguo",
        ]

        let colorSpace = CGColorSpaceCreateDeviceRGB()
        let bitmapInfo = CGBitmapInfo(
            rawValue: CGBitmapInfo.byteOrder32Big.rawValue | CGImageAlphaInfo.premultipliedLast.rawValue
        )
        let presentLayer = CALayer()
        presentLayer.bounds = CGRect(x: 0, y: 0, width: CGFloat(widthPt), height: CGFloat(heightPt))
        presentLayer.contentsScale = CGFloat(scale)

        var downRenderMs: [Double] = []
        var upRenderMs: [Double] = []
        var downDirtyPct: [Double] = []
        var upDirtyPct: [Double] = []
        var touchMsList: [Double] = []
        var committedTexts: [String] = []
        var peakFootprint = max(baseFootprint, afterInitFootprint, afterFirstFootprint)

        let totalPixels = Double(view0.width) * Double(view0.height)
        var simTimeMs: UInt64 = 1000

        for sentence in sentences {
            var lineCommitted = ""
            for ch in sentence {
                guard let pt = keyCoords[ch] else { continue }
                let (tMsDown, rMsDown, dPctDown, cmdDown, _, _) = stepTouch(
                    handle: handle,
                    pointerId: 1,
                    phase: QjTouchPhase(QJ_TOUCH_DOWN),
                    x: pt.0,
                    y: pt.1,
                    timeMs: simTimeMs,
                    totalPixels: totalPixels,
                    presentLayer: presentLayer,
                    colorSpace: colorSpace,
                    bitmapInfo: bitmapInfo
                )
                touchMsList.append(tMsDown)
                downRenderMs.append(rMsDown)
                downDirtyPct.append(dPctDown)
                lineCommitted += cmdDown
                simTimeMs += 35

                let (tMsUp, rMsUp, dPctUp, cmdUp, _, fpAfterUpRender) = stepTouch(
                    handle: handle,
                    pointerId: 1,
                    phase: QjTouchPhase(QJ_TOUCH_UP),
                    x: pt.0,
                    y: pt.1,
                    timeMs: simTimeMs,
                    totalPixels: totalPixels,
                    presentLayer: presentLayer,
                    colorSpace: colorSpace,
                    bitmapInfo: bitmapInfo
                )
                touchMsList.append(tMsUp)
                upRenderMs.append(rMsUp)
                upDirtyPct.append(dPctUp)
                lineCommitted += cmdUp
                simTimeMs += 55

                peakFootprint = max(peakFootprint, fpAfterUpRender)
            }

            // 按空格上屏首选整句
            if let spacePt = keyCoords[" "] {
                let (_, _, _, c1, _, _) = stepTouch(
                    handle: handle,
                    pointerId: 1,
                    phase: QjTouchPhase(QJ_TOUCH_DOWN),
                    x: spacePt.0,
                    y: spacePt.1,
                    timeMs: simTimeMs,
                    totalPixels: totalPixels
                )
                simTimeMs += 30
                let (_, _, _, c2, _, _) = stepTouch(
                    handle: handle,
                    pointerId: 1,
                    phase: QjTouchPhase(QJ_TOUCH_UP),
                    x: spacePt.0,
                    y: spacePt.1,
                    timeMs: simTimeMs,
                    totalPixels: totalPixels
                )
                simTimeMs += 60
                lineCommitted += c1 + c2
            }
            committedTexts.append(lineCommitted)
            peakFootprint = max(peakFootprint, MemoryProbe.physFootprintMB())
        }

        let afterZhFootprint = MemoryProbe.physFootprintMB()

        // 测繁体切换 + 打「zhongguo」
        qj_mobile_set_traditional(handle, 1)
        let afterSetTradFootprint = MemoryProbe.physFootprintMB()
        var tradCommitted = ""
        for ch in "zhongguo" {
            guard let pt = keyCoords[ch] else { continue }
            _ = stepTouch(handle: handle, pointerId: 1, phase: QjTouchPhase(QJ_TOUCH_DOWN), x: pt.0, y: pt.1, timeMs: simTimeMs, totalPixels: totalPixels)
            simTimeMs += 30
            _ = stepTouch(handle: handle, pointerId: 1, phase: QjTouchPhase(QJ_TOUCH_UP), x: pt.0, y: pt.1, timeMs: simTimeMs, totalPixels: totalPixels)
            simTimeMs += 40
        }
        if let spacePt = keyCoords[" "] {
            _ = stepTouch(handle: handle, pointerId: 1, phase: QjTouchPhase(QJ_TOUCH_DOWN), x: spacePt.0, y: spacePt.1, timeMs: simTimeMs, totalPixels: totalPixels)
            simTimeMs += 30
            let (_, _, _, c2, _, _) = stepTouch(handle: handle, pointerId: 1, phase: QjTouchPhase(QJ_TOUCH_UP), x: spacePt.0, y: spacePt.1, timeMs: simTimeMs, totalPixels: totalPixels)
            tradCommitted += c2
        }

        // 清除上屏后的下一词联想栏，回到空闲工具栏再点「表情」打开 Emoji 面板
        qj_mobile_reset(handle)
        _ = qj_mobile_render(handle)

        // 测 Emoji 面板打开 + 切到「笑脸」全量分类 + 120Hz 连续拖拽滚屏（与安卓 Emoji 滚屏基准同一套操作）
        var emojiOpenRenderMs = 0.0
        var emojiScrollTouchMs: [Double] = []
        var emojiScrollRenderMs: [Double] = []
        var emojiScrollDirtyPct: [Double] = []
        var emojiOpened = false
        if let emojiBtn = findA11yNodeCenter(handle: handle, label: "表情") {
            _ = stepTouch(handle: handle, pointerId: 1, phase: QjTouchPhase(QJ_TOUCH_DOWN), x: emojiBtn.0, y: emojiBtn.1, timeMs: simTimeMs, totalPixels: totalPixels, presentLayer: presentLayer, colorSpace: colorSpace, bitmapInfo: bitmapInfo)
            simTimeMs += 30
            let (_, openRMs, _, _, _, fpOpen) = stepTouch(handle: handle, pointerId: 1, phase: QjTouchPhase(QJ_TOUCH_UP), x: emojiBtn.0, y: emojiBtn.1, timeMs: simTimeMs, totalPixels: totalPixels, presentLayer: presentLayer, colorSpace: colorSpace, bitmapInfo: bitmapInfo)
            emojiOpenRenderMs = openRMs
            peakFootprint = max(peakFootprint, fpOpen)
            simTimeMs += 60
            emojiOpened = true

            // 切到条目最多的「笑脸」分类，确保有充足内容可连续滚屏
            if let smileTab = findA11yNodeCenter(handle: handle, label: "笑脸") {
                _ = stepTouch(handle: handle, pointerId: 1, phase: QjTouchPhase(QJ_TOUCH_DOWN), x: smileTab.0, y: smileTab.1, timeMs: simTimeMs, totalPixels: totalPixels, presentLayer: presentLayer, colorSpace: colorSpace, bitmapInfo: bitmapInfo)
                simTimeMs += 30
                let (_, _, _, _, _, fpTab) = stepTouch(handle: handle, pointerId: 1, phase: QjTouchPhase(QJ_TOUCH_UP), x: smileTab.0, y: smileTab.1, timeMs: simTimeMs, totalPixels: totalPixels, presentLayer: presentLayer, colorSpace: colorSpace, bitmapInfo: bitmapInfo)
                peakFootprint = max(peakFootprint, fpTab)
                simTimeMs += 60
            }

            let dragX = Float(view0.width) * 0.5
            let dragStartY = Float(view0.height) * 0.72
            let dragEndY = Float(view0.height) * 0.24
            let stepsPerSwipe = 12
            // 连续向下滚动 6 趟（遍历全部「笑脸」分类 ~180 个不重复 Emoji），再回滚 2 趟验证多屏内存峰值
            for swipeIdx in 0..<8 {
                let forward = swipeIdx < 6
                let y0 = forward ? dragStartY : dragEndY
                let y1 = forward ? dragEndY : dragStartY
                _ = stepTouch(handle: handle, pointerId: 2, phase: QjTouchPhase(QJ_TOUCH_DOWN), x: dragX, y: y0, timeMs: simTimeMs, totalPixels: totalPixels, presentLayer: presentLayer, colorSpace: colorSpace, bitmapInfo: bitmapInfo)
                simTimeMs += 8
                for s in 1...stepsPerSwipe {
                    let frac = Float(s) / Float(stepsPerSwipe)
                    let curY = y0 + (y1 - y0) * frac
                    let (tMs, rMs, dPct, _, _, fpMove) = stepTouch(
                        handle: handle,
                        pointerId: 2,
                        phase: QjTouchPhase(QJ_TOUCH_MOVE),
                        x: dragX,
                        y: curY,
                        timeMs: simTimeMs,
                        totalPixels: totalPixels,
                        presentLayer: presentLayer,
                        colorSpace: colorSpace,
                        bitmapInfo: bitmapInfo
                    )
                    if dPct > 0.0 {
                        emojiScrollTouchMs.append(tMs)
                        emojiScrollRenderMs.append(rMs)
                        emojiScrollDirtyPct.append(dPct)
                    }
                    peakFootprint = max(peakFootprint, fpMove)
                    simTimeMs += 8
                }
                _ = stepTouch(handle: handle, pointerId: 2, phase: QjTouchPhase(QJ_TOUCH_UP), x: dragX, y: y1, timeMs: simTimeMs, totalPixels: totalPixels, presentLayer: presentLayer, colorSpace: colorSpace, bitmapInfo: bitmapInfo)
                simTimeMs += 40
            }

            if let backBtn = findA11yNodeCenter(handle: handle, label: "返回") {
                _ = stepTouch(handle: handle, pointerId: 1, phase: QjTouchPhase(QJ_TOUCH_DOWN), x: backBtn.0, y: backBtn.1, timeMs: simTimeMs, totalPixels: totalPixels, presentLayer: presentLayer, colorSpace: colorSpace, bitmapInfo: bitmapInfo)
                simTimeMs += 30
                _ = stepTouch(handle: handle, pointerId: 1, phase: QjTouchPhase(QJ_TOUCH_UP), x: backBtn.0, y: backBtn.1, timeMs: simTimeMs, totalPixels: totalPixels, presentLayer: presentLayer, colorSpace: colorSpace, bitmapInfo: bitmapInfo)
                simTimeMs += 40
            }
        }
        let afterEmojiFootprint = MemoryProbe.physFootprintMB()

        let steadyFootprint = MemoryProbe.physFootprintMB()
        peakFootprint = max(peakFootprint, steadyFootprint)

        // 测主动归还 malloc 延迟回收页（不丢底图）与内存警告释放恢复
        let _ = MemoryProbe.reclaimMallocCaches()
        let afterReclaimFootprint = MemoryProbe.physFootprintMB()

        presentLayer.contents = nil
        qj_mobile_memory_warning(handle)
        let afterWarnFootprint = MemoryProbe.physFootprintMB()
        let tRec0 = CACurrentMediaTime()
        _ = qj_mobile_render(handle)
        let recoverMs = (CACurrentMediaTime() - tRec0) * 1000.0
        let afterRecoverFootprint = MemoryProbe.physFootprintMB()

        logLine("M1_BENCH_BEGIN")
        logLine(String(format: "surface=%dx%d@%.1fx first_dirty=%dx%d", view0.width, view0.height, scale, firstDirty.width, firstDirty.height))
        logLine(String(format: "init_ms=%.2f first_render_ms=%.2f recover_ms=%.2f", initMs, firstRenderMs, recoverMs))
        logLine(String(format: "touch_ms p50=%.2f p90=%.2f max=%.2f (n=%d)", percentile(touchMsList, 0.5), percentile(touchMsList, 0.9), touchMsList.max() ?? 0, touchMsList.count))
        logLine(String(format: "render_down_ms p50=%.2f p90=%.2f max=%.2f avg_dirty=%.1f%%", percentile(downRenderMs, 0.5), percentile(downRenderMs, 0.9), downRenderMs.max() ?? 0, average(downDirtyPct)))
        logLine(String(format: "render_up_ms   p50=%.2f p90=%.2f max=%.2f avg_dirty=%.1f%%", percentile(upRenderMs, 0.5), percentile(upRenderMs, 0.9), upRenderMs.max() ?? 0, average(upDirtyPct)))
        logLine(String(format: "emoji_scroll   opened=%d open_ms=%.2f touch_p50=%.2f render_p50=%.2f p90=%.2f max=%.2f avg_dirty=%.1f%% (n=%d)", emojiOpened ? 1 : 0, emojiOpenRenderMs, percentile(emojiScrollTouchMs, 0.5), percentile(emojiScrollRenderMs, 0.5), percentile(emojiScrollRenderMs, 0.9), emojiScrollRenderMs.max() ?? 0, average(emojiScrollDirtyPct), emojiScrollRenderMs.count))
        logLine(String(format: "footprint_mb base=%.2f init=%.2f first=%.2f after_zh=%.2f after_set_trad=%.2f after_emoji=%.2f steady=%.2f reclaim=%.2f peak=%.2f memwarn=%.2f recover=%.2f", baseFootprint, afterInitFootprint, afterFirstFootprint, afterZhFootprint, afterSetTradFootprint, afterEmojiFootprint, steadyFootprint, afterReclaimFootprint, peakFootprint, afterWarnFootprint, afterRecoverFootprint))
        logLine("committed_zh=\(committedTexts.joined(separator: " | "))")
        logLine("committed_trad=\(tradCommitted)")
        logLine("M1_BENCH_END")

        let summary = String(
            format: "压测完成\n按下 p50 %.2fms · 抬起 p50 %.2fms\nEmoji 滚屏 p50 %.2fms (n=%d)\n内存峰值 %.1f MB（宿主基准 %.1f MB）",
            percentile(downRenderMs, 0.5),
            percentile(upRenderMs, 0.5),
            percentile(emojiScrollRenderMs, 0.5),
            emojiScrollRenderMs.count,
            peakFootprint,
            baseFootprint
        )
        NotificationCenter.default.post(
            name: didFinishNotification,
            object: nil,
            userInfo: ["summary": summary]
        )
        if ProcessInfo.processInfo.arguments.contains("--bench-auto-exit") {
            DispatchQueue.main.asyncAfter(deadline: .now() + 0.8) {
                exit(0)
            }
        }
    }

    private static func stepTouch(
        handle: OpaquePointer,
        pointerId: UInt64,
        phase: QjTouchPhase,
        x: Float,
        y: Float,
        timeMs: UInt64,
        totalPixels: Double,
        presentLayer: CALayer? = nil,
        colorSpace: CGColorSpace? = nil,
        bitmapInfo: CGBitmapInfo? = nil
    ) -> (Double, Double, Double, String, Double, Double) {
        let t0 = CACurrentMediaTime()
        _ = qj_mobile_touch(handle, pointerId, phase, x, y, timeMs)
        let touchMs = (CACurrentMediaTime() - t0) * 1000.0
        let fpAfterTouch = MemoryProbe.physFootprintMB()

        var committed = ""
        while true {
            let cmd = qj_mobile_next_command(handle)
            if Int(cmd.kind) == Int(QJ_CMD_NONE) { break }
            if Int(cmd.kind) == Int(QJ_CMD_COMMIT_TEXT), let ptr = cmd.text_ptr, cmd.text_len > 0 {
                let buf = UnsafeBufferPointer(start: ptr, count: cmd.text_len)
                committed += String(decoding: buf, as: UTF8.self)
            }
        }

        let r0 = CACurrentMediaTime()
        var dirty = QjDirtyRect()
        autoreleasepool {
            dirty = qj_mobile_render(handle)
            if let presentLayer, let colorSpace, let bitmapInfo, dirty.width > 0, dirty.height > 0 {
                let view = qj_mobile_frame_view(handle)
                if let pixels = view.pixels, view.width > 0, view.height > 0, view.byte_len > 0 {
                    if let provider = CGDataProvider(
                        dataInfo: nil,
                        data: pixels,
                        size: view.byte_len,
                        releaseData: { _, _, _ in }
                    ),
                       let cgImage = CGImage(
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
                       ) {
                        CATransaction.begin()
                        CATransaction.setDisableActions(true)
                        presentLayer.contents = cgImage
                        CATransaction.commit()
                    }
                }
            }
        }
        let renderMs = (CACurrentMediaTime() - r0) * 1000.0
        let fpAfterRender = MemoryProbe.physFootprintMB()
        let dirtyPct = totalPixels > 0
            ? (Double(dirty.width) * Double(dirty.height) / totalPixels) * 100.0
            : 0.0
        return (touchMs, renderMs, dirtyPct, committed, fpAfterTouch, fpAfterRender)
    }

    private static func buildQwertyCoords(widthPx: Float, heightPx: Float, scale: Float) -> [Character: (Float, Float)] {
        let stripH = min(62.0 * scale, heightPx * 0.28)
        let kbH = max(120.0 * scale, heightPx - stripH)
        let edge = 2.0 * scale
        let topPad = 4.0 * scale
        let bottomPad = 4.0 * scale
        let unit = (widthPx - edge * 2.0) / 10.0
        let rowH = (kbH - topPad - bottomPad) / 4.0

        var map: [Character: (Float, Float)] = [:]
        let rows: [(String, Float)] = [
            ("qwertyuiop", 0.0),
            ("asdfghjkl", 0.5),
            ("zxcvbnm", 1.5),
        ]
        for (rowIdx, (chars, startUnit)) in rows.enumerated() {
            let cy = stripH + topPad + (Float(rowIdx) + 0.5) * rowH
            for (i, ch) in chars.enumerated() {
                let cx = edge + (startUnit + Float(i) + 0.5) * unit
                map[ch] = (cx, cy)
            }
        }
        // 空格键位于底排中段（约 5.25 单位处）
        map[" "] = (edge + 5.25 * unit, stripH + topPad + 3.5 * rowH)
        return map
    }

    private struct BenchA11yNode: Decodable {
        let label: String
        let x: Float
        let y: Float
        let width: Float
        let height: Float
    }

    private static func findA11yNodeCenter(handle: OpaquePointer, label: String) -> (Float, Float)? {
        var outLen: Int = 0
        guard let ptr = qj_mobile_accessibility_json(handle, &outLen), outLen > 0 else { return nil }
        let data = Data(bytes: ptr, count: outLen)
        guard let nodes = try? JSONDecoder().decode([BenchA11yNode].self, from: data) else { return nil }
        guard let node = nodes.first(where: { $0.label == label }) else { return nil }
        return (node.x + node.width * 0.5, node.y + node.height * 0.5)
    }

    private static func percentile(_ values: [Double], _ p: Double) -> Double {
        guard !values.isEmpty else { return 0 }
        let sorted = values.sorted()
        let idx = min(sorted.count - 1, max(0, Int(Double(sorted.count - 1) * p)))
        return sorted[idx]
    }

    private static func average(_ values: [Double]) -> Double {
        guard !values.isEmpty else { return 0 }
        return values.reduce(0, +) / Double(values.count)
    }

    private static func logLine(_ line: String) {
        print(line)
        fflush(stdout)
    }
}
#endif
