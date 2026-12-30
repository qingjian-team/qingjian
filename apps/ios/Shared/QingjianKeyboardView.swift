import CoreGraphics
import ImageIO
import QuartzCore
import UIKit

/// 零拷贝承载 Rust `qingjian-mobile` 渲染画面的自绘键盘视图。
final class QingjianKeyboardView: UIView {
    #if DEBUG
    static let hasDebugHud = true
    #else
    static let hasDebugHud = false
    #endif

    static let a11yPointerId: UInt64 = 9001

    weak var delegate: QingjianKeyboardDelegate?

    var handle: OpaquePointer?
    let surfaceLayer = CALayer()
    let colorSpace = CGColorSpaceCreateDeviceRGB()
    let bitmapInfo = CGBitmapInfo(
        rawValue: CGBitmapInfo.byteOrder32Big.rawValue | CGImageAlphaInfo.premultipliedLast.rawValue
    )
    let lightTapImpactGenerator = UIImpactFeedbackGenerator(style: .light)
    let mediumTapImpactGenerator = UIImpactFeedbackGenerator(style: .medium)
    let heavyTapImpactGenerator = UIImpactFeedbackGenerator(style: .heavy)
    let holdImpactGenerator = UIImpactFeedbackGenerator(style: .medium)

    #if DEBUG
    let hudBar = UIView()
    let hudLabel = UILabel()
    #endif

    var needsGlobeKey: Bool = true
    var currentThemeId: String = SharedStore.themeId
    var isTraditional: Bool = SharedStore.traditional
    var currentHeightPercent: Int = SharedStore.heightPercent
    var hapticEnabled: Bool = SharedStore.haptic
    var currentReturnLabel: String = ""
    var currentInputContext: KeyboardInputContext = .standard
    var currentHasSelection: Bool = false
    var lastMarkedPreedit: String = ""
    var lastLoadedContactsStamp: String?
    var lastMetricsKey: (Int, Int, Int, Bool, Int, Int)?
    weak var activeTouchEvent: UIEvent?
    /// 仅在开启「详细诊断日志」时记录每根活跃手指的落点与时刻，用于追踪快打误触位移。
    var verboseTouchStarts: [UInt64: (xPt: CGFloat, yPt: CGFloat, ms: UInt64)] = [:]

    var otpConsumedAction: (() -> Void)?

    var hasNetworkAccess: Bool = true
    var cachedExtraTopHeightPt: CGFloat = 0.0

    var resizeTouch: UITouch?
    var resizeStartWindowY: CGFloat = 0.0
    var resizeDownPt: CGPoint = .zero
    var resizeDragged: Bool = false

    var tickTimer: DispatchSourceTimer?
    var lastTouchMs: Double = 0.0
    var lastRenderMs: Double = 0.0
    var peakFrameMs: Double = 0.0
    var peakWindowStart: CFTimeInterval = 0.0
    var peakFootprintMB: Double = 0.0
    var lastReclaimTime: CFTimeInterval = 0.0

    var a11yDirty: Bool = true
    var cachedA11yElements: [UIAccessibilityElement] = []
    var lastA11yCount: Int = 0

    private var hudHeightPt: CGFloat {
        Self.hasDebugHud ? SharedStore.debugHudHeightPt : 0.0
    }

    var extraTopHeightPt: CGFloat {
        cachedExtraTopHeightPt
    }

    var surfaceTopOffsetPt: CGFloat {
        hudHeightPt
    }

    private var isCompactHeight: Bool {
        traitCollection.verticalSizeClass == .compact
    }

    /// 预期自绘键盘画布高度（不含调试 HUD），与 `KeyboardViewController` / `HomeViewController` 保持同一公式。
    var expectedSurfaceHeightPt: CGFloat {
        SharedStore.keyboardHeightPt(
            heightPercent: currentHeightPercent,
            includeHud: false,
            compactHeight: isCompactHeight
        ) + cachedExtraTopHeightPt
    }

    /// 实际用于 Rust 排版与 `surfaceLayer` 布局的画布高度。
    /// 键盘刚弹出或被系统弹窗遮挡时，扩展根视图可能暂时是整屏高，照此排版键帽会被拉长、帧缓冲成倍变大，
    /// 所以明显超出预期高度时按预期值算。
    var effectiveSurfaceHeightPt: CGFloat {
        let raw = max(0.0, bounds.height - surfaceTopOffsetPt)
        guard raw > 10.0 else { return raw }
        let expected = expectedSurfaceHeightPt
        if raw > expected + 24.0 {
            return expected
        }
        return raw
    }

    override init(frame: CGRect) {
        super.init(frame: frame)
        commonInit()
    }

    required init?(coder: NSCoder) {
        super.init(coder: coder)
        commonInit()
    }

    deinit {
        cancelTickTimer()
        CloudService.shared.cancelAll()
        otpConsumedAction = nil
        surfaceLayer.contents = nil
        handle = nil
        SharedRustKeyboardStore.shared.detach(self)
    }

    private func commonInit() {
        isMultipleTouchEnabled = true
        isOpaque = true
        isAccessibilityElement = false

        surfaceLayer.contentsGravity = .resize
        surfaceLayer.magnificationFilter = .nearest
        surfaceLayer.isOpaque = true
        layer.addSublayer(surfaceLayer)

        #if DEBUG
        hudBar.backgroundColor = UIColor(red: 0x1A / 255.0, green: 0x1D / 255.0, blue: 0x23 / 255.0, alpha: 1.0)
        hudBar.isUserInteractionEnabled = false
        hudBar.isAccessibilityElement = false

        hudLabel.font = .monospacedSystemFont(ofSize: 9.5, weight: .medium)
        hudLabel.textColor = UIColor(red: 0xE8 / 255.0, green: 0xF5 / 255.0, blue: 0xE9 / 255.0, alpha: 1.0)
        hudLabel.textAlignment = .center
        hudLabel.adjustsFontSizeToFitWidth = true
        hudLabel.minimumScaleFactor = 0.8
        hudLabel.isUserInteractionEnabled = false
        hudLabel.isAccessibilityElement = false
        hudBar.addSubview(hudLabel)
        addSubview(hudBar)
        #endif

        lightTapImpactGenerator.prepare()
        mediumTapImpactGenerator.prepare()
        heavyTapImpactGenerator.prepare()
    }

    func configure(needsGlobeKey: Bool, themeId: String? = nil, traditional: Bool? = nil) {
        self.needsGlobeKey = needsGlobeKey
        self.currentThemeId = themeId ?? SharedStore.themeId
        self.isTraditional = traditional ?? SharedStore.traditional
        self.currentHeightPercent = SharedStore.heightPercent
        self.hapticEnabled = SharedStore.haptic
        if handle == nil, bounds.width > 10, effectiveSurfaceHeightPt > 10 {
            acquireRustHandle()
            return
        }
        if let h = handle {
            applyStoredPreferences(handle: h)
            let needsSurface = (surfaceLayer.contents == nil)
            syncSizeAndRender(force: needsSurface)
        }
    }

    /// 键盘收起/离屏时挂起会话：清除未提交 marked text、落盘学习数据并释放所有瞬态 UI 缓存。
    func suspendSession() {
        cancelTickTimer()
        CloudService.shared.cancelAll()
        otpConsumedAction = nil
        resizeTouch = nil
        resizeDragged = false
        verboseTouchStarts.removeAll(keepingCapacity: false)
        if !lastMarkedPreedit.isEmpty {
            lastMarkedPreedit = ""
            delegate?.keyboardClearMarkedText(self)
        }
        cachedA11yElements.removeAll(keepingCapacity: false)
        a11yDirty = true
        if let h = handle {
            qj_mobile_reset(h)
        }
        // 收起浮条会重新布局并重画一帧，放在释放之前，否则帧缓冲又被分配回来
        applyExtraTopHeight(0.0)
        // 图层零拷贝引用帧缓冲，先断开再释放
        clearSurfaceLayer()
        if let h = handle {
            // 收起后进程仍常驻，可重建的底图、帧缓冲与文字缓存不留着，免得逼近系统给扩展的内存上限
            qj_mobile_memory_warning(h)
        }
        MemoryProbe.reclaimMallocCaches()
    }

    func resetSession() {
        suspendSession()
    }

    func handleMemoryWarning() {
        cancelTickTimer()
        CloudService.shared.cancelTranslate()
        otpConsumedAction = nil
        resizeTouch = nil
        resizeDragged = false
        cachedA11yElements.removeAll(keepingCapacity: false)
        a11yDirty = true
        lastMetricsKey = nil
        if let h = handle, qj_mobile_has_top_bar(h) != 0 {
            _ = qj_mobile_close_top_bar(h, 0)
            _ = drainCommands(handle: h)
        }
        applyExtraTopHeight(0.0)
        let isVisible = (window != nil && !isHidden)
        // 无论可见与否，必须先断开 CoreAnimation 零拷贝 CGDataProvider 引用再释放 Rust framebuffer，
        // 避免悬垂像素指针；同时避免在内存警告回调当下同步重分配 ~9MB 像素缓冲。
        clearSurfaceLayer()
        SharedRustKeyboardStore.shared.memoryWarning(from: self)
        DiagnosticsLog.warn(String(format: "kb handleMemoryWarning visible=%d fp=%.2fMB", isVisible ? 1 : 0, MemoryProbe.physFootprintMB()))
        if isVisible && handle != nil {
            DispatchQueue.main.async { [weak self] in
                guard let self, self.window != nil, !self.isHidden, self.handle != nil,
                      self.surfaceLayer.contents == nil else {
                    return
                }
                self.renderIfNeeded(force: true)
            }
        }
    }

    func reattachToSharedHandle() {
        guard handle == nil, window != nil else { return }
        acquireRustHandle()
    }

    func detachFromSharedHandle() {
        cancelTickTimer()
        CloudService.shared.cancelAll()
        otpConsumedAction = nil
        resizeTouch = nil
        resizeDragged = false
        lastMarkedPreedit = ""
        cachedExtraTopHeightPt = 0.0
        clearSurfaceLayer()
        cachedA11yElements.removeAll(keepingCapacity: false)
        a11yDirty = true
        lastMetricsKey = nil
        handle = nil
    }

    func clearSurfaceLayer() {
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        surfaceLayer.contents = nil
        CATransaction.commit()
        CATransaction.flush()
    }

    func layoutSurfaceLayer() {
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        surfaceLayer.frame = CGRect(
            x: 0,
            y: surfaceTopOffsetPt,
            width: bounds.width,
            height: effectiveSurfaceHeightPt
        )
        CATransaction.commit()
    }

    override func layoutSubviews() {
        super.layoutSubviews()
        let hudH = hudHeightPt
        #if DEBUG
        hudBar.frame = CGRect(x: 0, y: 0, width: bounds.width, height: hudH)
        hudLabel.frame = hudBar.bounds.insetBy(dx: 6, dy: 0)
        #endif

        guard bounds.width > 10, effectiveSurfaceHeightPt > 10 else { return }

        layoutSurfaceLayer()

        if handle == nil {
            acquireRustHandle()
        } else {
            syncSizeAndRender(force: false)
        }
    }

    override func traitCollectionDidChange(_ previousTraitCollection: UITraitCollection?) {
        super.traitCollectionDidChange(previousTraitCollection)
        guard previousTraitCollection?.userInterfaceStyle != traitCollection.userInterfaceStyle,
              let h = handle else {
            return
        }
        applyAppearance(handle: h)
        renderIfNeeded(force: true)
    }
}
