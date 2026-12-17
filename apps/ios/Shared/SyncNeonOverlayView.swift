import CoreGraphics
import ImageIO
import QuartzCore
import UIKit

/// 键盘边缘的局域网剪贴板同步霓虹灯（颜色和节奏与安卓、Windows 相同）。
/// 仅在同步进行中短暂挂载并驱动 `CADisplayLink`，收起后自动卸载，空闲零 CPU / 零内存占用。
final class SyncNeonOverlayView: UIView {
    private enum Phase { case idle, flowing, closing }

    private struct RGB {
        let r: CGFloat
        let g: CGFloat
        let b: CGFloat
    }

    private static let blue = RGB(r: 64.0 / 255.0, g: 140.0 / 255.0, b: 1.0)
    private static let cyan = RGB(r: 40.0 / 255.0, g: 220.0 / 255.0, b: 235.0 / 255.0)
    private static let violet = RGB(r: 175.0 / 255.0, g: 95.0 / 255.0, b: 1.0)
    private static let green = RGB(r: 55.0 / 255.0, g: 225.0 / 255.0, b: 120.0 / 255.0)
    private static let red = RGB(r: 1.0, g: 70.0 / 255.0, b: 70.0 / 255.0)

    private static let thicknessPt: CGFloat = 14.0
    private static let minFlowSec: CFTimeInterval = 0.60
    private static let closeSec: CFTimeInterval = 0.55
    private static let stallLimitSec: CFTimeInterval = 20.0
    private static let segmentPt: CGFloat = 24.0
    private static let slowBytes: Int64 = 1024 * 1024
    private static let fastBytes: Int64 = 10 * 1024 * 1024

    var onIdle: (() -> Void)?

    private var phase: Phase = .idle
    private var startedAt: CFTimeInterval = 0
    private var closingAt: CFTimeInterval = 0
    private var heardAt: CFTimeInterval = 0
    private var color: RGB = SyncNeonOverlayView.blue
    private var target: RGB = SyncNeonOverlayView.blue
    private var result: RGB = SyncNeonOverlayView.green
    private var pendingResult: RGB?
    private var displayLink: CADisplayLink?
    private let colorSpace = CGColorSpaceCreateDeviceRGB()

    override init(frame: CGRect) {
        super.init(frame: frame)
        backgroundColor = .clear
        isOpaque = false
        isUserInteractionEnabled = false
        isAccessibilityElement = false
        contentMode = .redraw
    }

    required init?(coder: NSCoder) {
        fatalError("init(coder:) has not been implemented")
    }

    deinit {
        displayLink?.invalidate()
    }

    func start() {
        let now = CACurrentMediaTime()
        heardAt = now
        if phase == .flowing { return }
        phase = .flowing
        startedAt = now
        color = Self.blue
        target = Self.blue
        pendingResult = nil
        ensureDisplayLink()
        setNeedsDisplay()
    }

    func updateSpeed(_ bytesPerSecond: Int64) {
        heardAt = CACurrentMediaTime()
        guard bytesPerSecond > 0 else { return }
        if bytesPerSecond >= Self.fastBytes {
            target = Self.violet
        } else if bytesPerSecond >= Self.slowBytes {
            target = Self.cyan
        } else {
            target = Self.blue
        }
    }

    func finish(success: Bool) {
        let outcome = success ? Self.green : Self.red
        if phase == .idle {
            start()
            startedAt = CACurrentMediaTime() - Self.minFlowSec
        }
        pendingResult = outcome
        ensureDisplayLink()
        setNeedsDisplay()
    }

    func stopImmediately() {
        phase = .idle
        pendingResult = nil
        displayLink?.invalidate()
        displayLink = nil
    }

    private func ensureDisplayLink() {
        guard displayLink == nil else { return }
        let link = CADisplayLink(target: self, selector: #selector(tick))
        link.add(to: .main, forMode: .common)
        displayLink = link
    }

    @objc private func tick() {
        guard phase != .idle else {
            stopImmediately()
            return
        }
        setNeedsDisplay()
    }

    private static func lerp(_ a: RGB, _ b: RGB, t: CGFloat) -> RGB {
        let c = max(0, min(1, t))
        return RGB(
            r: a.r + (b.r - a.r) * c,
            g: a.g + (b.g - a.g) * c,
            b: a.b + (b.b - a.b) * c
        )
    }

    override func draw(_ rect: CGRect) {
        guard phase != .idle, let ctx = UIGraphicsGetCurrentContext() else { return }
        let now = CACurrentMediaTime()
        if phase == .flowing && pendingResult == nil && now - heardAt > Self.stallLimitSec {
            pendingResult = Self.red
        }
        if phase == .flowing, let outcome = pendingResult, now - startedAt >= Self.minFlowSec {
            phase = .closing
            closingAt = now
            result = outcome
        }
        let strength: CGFloat
        switch phase {
        case .closing:
            let progress = CGFloat((now - closingAt) / Self.closeSec)
            if progress >= 1.0 {
                stopImmediately()
                onIdle?()
                return
            }
            color = Self.lerp(color, result, t: min(1.0, progress * 3.0))
            let tail = max(0.0, progress - 0.5) * 2.0
            strength = 1.0 - tail * tail
        case .flowing:
            color = Self.lerp(color, target, t: 0.12)
            strength = min(1.0, CGFloat((now - startedAt) / 0.20))
        case .idle:
            return
        }
        let animated = !UIAccessibility.isReduceMotionEnabled
        let time = animated ? CGFloat(now - startedAt) : 0.0
        drawEdges(in: ctx, strength: strength, time: time)
    }

    private func drawEdges(in ctx: CGContext, strength: CGFloat, time: CGFloat) {
        let w = bounds.width
        let h = bounds.height
        guard w > 4, h > 4 else { return }
        let perimeter = 2.0 * (w + h)
        let steps = max(8, Int((w + h) / Self.segmentPt))
        let thick = min(Self.thicknessPt, min(w, h) * 0.25)

        for i in 0..<steps {
            let x = w * CGFloat(i) / CGFloat(steps)
            let xNext = w * CGFloat(i + 1) / CGFloat(steps)
            let y = h * CGFloat(i) / CGFloat(steps)
            let yNext = h * CGFloat(i + 1) / CGFloat(steps)

            drawSegment(
                ctx: ctx,
                rect: CGRect(x: x, y: 0, width: xNext - x + 0.5, height: thick),
                start: CGPoint(x: 0, y: 0),
                end: CGPoint(x: 0, y: thick),
                alpha: wave(phase: x / perimeter, time: time) * strength
            )
            drawSegment(
                ctx: ctx,
                rect: CGRect(x: x, y: h - thick, width: xNext - x + 0.5, height: thick),
                start: CGPoint(x: 0, y: h),
                end: CGPoint(x: 0, y: h - thick),
                alpha: wave(phase: (w + h + w - x) / perimeter, time: time) * strength
            )
            drawSegment(
                ctx: ctx,
                rect: CGRect(x: 0, y: y, width: thick, height: yNext - y + 0.5),
                start: CGPoint(x: 0, y: 0),
                end: CGPoint(x: thick, y: 0),
                alpha: wave(phase: (2.0 * w + h + h - y) / perimeter, time: time) * strength
            )
            drawSegment(
                ctx: ctx,
                rect: CGRect(x: w - thick, y: y, width: thick, height: yNext - y + 0.5),
                start: CGPoint(x: w, y: 0),
                end: CGPoint(x: w - thick, y: 0),
                alpha: wave(phase: (w + y) / perimeter, time: time) * strength
            )
        }
    }

    private func wave(phase: CGFloat, time: CGFloat) -> CGFloat {
        0.62 + 0.38 * cos((phase * 3.0 - time * 0.7) * 2.0 * .pi)
    }

    private func drawSegment(
        ctx: CGContext,
        rect: CGRect,
        start: CGPoint,
        end: CGPoint,
        alpha: CGFloat
    ) {
        let a = max(0.0, min(1.0, alpha))
        let colors = [
            UIColor(red: color.r, green: color.g, blue: color.b, alpha: a).cgColor,
            UIColor(red: color.r, green: color.g, blue: color.b, alpha: 0.0).cgColor,
        ] as CFArray
        guard let gradient = CGGradient(colorsSpace: colorSpace, colors: colors, locations: [0.0, 1.0]) else {
            return
        }
        ctx.saveGState()
        ctx.clip(to: rect)
        ctx.drawLinearGradient(gradient, start: start, end: end, options: [])
        ctx.restoreGState()
    }
}
