import os.log
import Photos
import UIKit
import UniformTypeIdentifiers

/// 正式 iOS 系统键盘扩展入口：极薄 Swift 壳，全部界面与输入逻辑由 Rust `qingjian-mobile` 驱动。
final class KeyboardViewController: UIInputViewController, QingjianKeyboardDelegate {
    static let log = OSLog(subsystem: "app.qingjian.inputmethod.keyboard", category: "IME")

    /// 进程级唯一复用的自绘键盘视图：
    /// iOS 17–27 系统框架在多次收起/弹出期间可能滞留历史 `UIInputViewController`，
    /// 将唯一的 `QingjianKeyboardView` 随前台控制器迁移挂载，避免旧控制器残留子视图、CALayer 与触觉 XPC 连接。
    private static let sharedKeyboardView = QingjianKeyboardView()

    var keyboardView: QingjianKeyboardView { Self.sharedKeyboardView }
    private var heightConstraint: NSLayoutConstraint?
    var currentHeightPercent: Int = SharedStore.heightPercent
    var extraTopHeightPt: CGFloat = 0.0
    var beforeBackspaceSnapshot: String?
    var suppressingCompletions = false
    var lastLoggedFootprintMB: Double = 0.0
    var lastLogTime: CFTimeInterval = 0.0
    var voiceSessionId: String?
    var voicePollTimer: Timer?
    var voiceAfterAct: Bool = false
    var voiceAfterHide: Bool = false
    var voiceLastSeq: UInt64 = 0
    var voiceLastPartial: String = ""
    var neonDarwinRegistered: Bool = false
    var lastSyncNeonSeq: UInt64 = 0
    var otpCheckGeneration: UInt64 = 0
    static var consumedOtpChangeCount: Int = -1
    static var cachedOtpChangeCount: Int = -1
    static var cachedOtpCode: String?
    static var cachedOtpExpiresAt: CFTimeInterval = 0
    /// 高内存日志的节流状态按进程记：系统每次弹出键盘都可能新建控制器。
    static var lastHighFootprintLogTime: CFTimeInterval = 0.0
    static var lastLoggedPeakFootprintMB: Double = 0.0

    private var isCompactHeight: Bool {
        traitCollection.verticalSizeClass == .compact
    }

    deinit {
        unregisterSyncNeonObserver()
        let fp = MemoryProbe.physFootprintMB()
        os_log("appex deinit footprint=%.2f MB", log: Self.log, type: .info, fp)
        DiagnosticsLog.info(String(format: "appex deinit fp=%.2fMB", fp))
    }

    override func viewDidLoad() {
        super.viewDidLoad()
        DiagnosticsLog.configure(process: "appex")
        let fp = MemoryProbe.physFootprintMB()
        os_log("appex viewDidLoad base_footprint=%.2f MB", log: Self.log, type: .info, fp)
        DiagnosticsLog.info(String(format: "appex viewDidLoad fp=%.2fMB fullAccess=%d layout=%@ lang=%@", fp, hasFullAccess ? 1 : 0, SharedStore.keyboardLayout, SharedStore.language))
        currentHeightPercent = SharedStore.heightPercent
        attachSharedKeyboardView()
        keyboardView.configure(
            needsGlobeKey: needsInputModeSwitchKey,
            themeId: SharedStore.themeId,
            traditional: SharedStore.traditional
        )
        syncInputContext()
        syncReturnKeyLabel()
        syncSelectionAndCompletions()
    }

    override func viewWillAppear(_ animated: Bool) {
        super.viewWillAppear(animated)
        DiagnosticsLog.info(String(format: "appex viewWillAppear fp=%.2fMB layout=%@ lang=%@", MemoryProbe.physFootprintMB(), SharedStore.keyboardLayout, SharedStore.language))
        currentHeightPercent = SharedStore.heightPercent
        extraTopHeightPt = keyboardView.extraTopHeightPt
        attachSharedKeyboardView()
        SharedStore.extensionFullAccessGranted = hasFullAccess
        keyboardView.hasNetworkAccess = hasFullAccess
        updateKeyboardHeight(percent: currentHeightPercent)
        keyboardView.configure(
            needsGlobeKey: needsInputModeSwitchKey,
            themeId: SharedStore.themeId,
            traditional: SharedStore.traditional
        )
        syncInputContext()
        syncReturnKeyLabel()
        syncSelectionAndCompletions()
        keyboardView.refreshClipboard()
        registerSyncNeonObserver()
        if let pendingVoice = SharedStore.consumePendingVoiceText() {
            let committed = keyboardView.commitVoiceText(pendingVoice)
            if !committed.isEmpty {
                textDocumentProxy.insertText(committed)
                keyboardView.showBanner("已上屏语音识别结果")
            }
        }
    }

    override func viewDidAppear(_ animated: Bool) {
        super.viewDidAppear(animated)
        updateKeyboardHeight(percent: currentHeightPercent)
        scheduleClipboardOtpCheck()
    }

    override func viewWillDisappear(_ animated: Bool) {
        super.viewWillDisappear(animated)
        DiagnosticsLog.info(String(format: "appex viewWillDisappear fp=%.2fMB", MemoryProbe.physFootprintMB()))
        otpCheckGeneration &+= 1
        unregisterSyncNeonObserver()
        stopInKeyboardVoice(sendCancel: true, clearMarked: true)
        beforeBackspaceSnapshot = nil
        if keyboardView.delegate === self {
            keyboardView.suspendSession()
        }
        extraTopHeightPt = 0.0
    }

    override func viewDidDisappear(_ animated: Bool) {
        super.viewDidDisappear(animated)
        view.endEditing(true)
        if keyboardView.delegate === self {
            keyboardView.delegate = nil
            keyboardView.removeFromSuperview()
            heightConstraint?.isActive = false
            heightConstraint = nil
        }
    }

    private func attachSharedKeyboardView() {
        let kb = keyboardView
        if kb.superview !== view {
            kb.removeFromSuperview()
            kb.translatesAutoresizingMaskIntoConstraints = false
            view.addSubview(kb)

            heightConstraint?.isActive = false
            let initialHeight = SharedStore.keyboardHeightPt(
                heightPercent: currentHeightPercent,
                includeHud: QingjianKeyboardView.hasDebugHud,
                compactHeight: isCompactHeight
            ) + extraTopHeightPt
            // 使用 999 优先级挂在扩展根视图上，避免与系统 UIView-Encapsulated-Layout-Height 冲突导致展开顶部浮条时压扁键盘
            let height = view.heightAnchor.constraint(equalToConstant: initialHeight)
            height.priority = UILayoutPriority(999)
            heightConstraint = height

            // 竖屏下 safeAreaLayoutGuide 左右内边距为 0；横屏时自动避让灵动岛/刘海，避免边缘键帽被遮挡。
            NSLayoutConstraint.activate([
                kb.leadingAnchor.constraint(equalTo: view.safeAreaLayoutGuide.leadingAnchor),
                kb.trailingAnchor.constraint(equalTo: view.safeAreaLayoutGuide.trailingAnchor),
                kb.topAnchor.constraint(equalTo: view.topAnchor),
                kb.bottomAnchor.constraint(equalTo: view.bottomAnchor),
                height,
            ])
        }
        kb.delegate = self
    }

    override func traitCollectionDidChange(_ previousTraitCollection: UITraitCollection?) {
        super.traitCollectionDidChange(previousTraitCollection)
        if previousTraitCollection?.verticalSizeClass != traitCollection.verticalSizeClass {
            updateKeyboardHeight(percent: currentHeightPercent)
        }
    }

    override func viewWillTransition(to size: CGSize, with coordinator: UIViewControllerTransitionCoordinator) {
        super.viewWillTransition(to: size, with: coordinator)
        coordinator.animate(alongsideTransition: { _ in
            self.updateKeyboardHeight(percent: self.currentHeightPercent)
        })
    }

    override func textDidChange(_ textInput: UITextInput?) {
        super.textDidChange(textInput)
        syncInputContext()
        syncReturnKeyLabel()
        syncSelectionAndCompletions()
    }

    override func didReceiveMemoryWarning() {
        super.didReceiveMemoryWarning()
        let fp = MemoryProbe.physFootprintMB()
        os_log("didReceiveMemoryWarning: footprint=%.2f MB", log: Self.log, type: .default, fp)
        DiagnosticsLog.warn(String(format: "appex didReceiveMemoryWarning fp=%.2fMB", fp))
        beforeBackspaceSnapshot = nil
        keyboardView.handleMemoryWarning()
        extraTopHeightPt = keyboardView.extraTopHeightPt
        updateKeyboardHeight(percent: currentHeightPercent)
    }

    func updateKeyboardHeight(percent: Int) {
        currentHeightPercent = percent
        let next = SharedStore.keyboardHeightPt(
            heightPercent: percent,
            includeHud: QingjianKeyboardView.hasDebugHud,
            compactHeight: isCompactHeight
        ) + extraTopHeightPt
        guard let heightConstraint else { return }
        let constantChanged = abs(heightConstraint.constant - next) > 0.5
        let boundsMismatched = view.bounds.height > 10 && abs(view.bounds.height - next) > 2.0
        guard constantChanged || boundsMismatched else { return }
        if constantChanged {
            heightConstraint.constant = next
        }
        // 画布高度还取决于横竖屏与高度设置，视图尺寸没变时也要重新算
        keyboardView.setNeedsLayout()
        view.setNeedsLayout()
        view.superview?.setNeedsLayout()
        view.superview?.layoutIfNeeded()
        view.layoutIfNeeded()
    }

    /// 按当前宿主文本框语义同步到 Rust `set_input_context`，不覆写用户持久化的主布局与 `MobileOptions`。
    private func syncInputContext() {
        let isSecure = textDocumentProxy.isSecureTextEntry == true
        let kbType = textDocumentProxy.keyboardType ?? .default
        let numbers: Bool
        let directInput: Bool
        let plainPunctuation: Bool
        if isSecure {
            numbers = false
            directInput = true
            plainPunctuation = true
        } else {
            switch kbType {
            case .numberPad, .phonePad, .decimalPad, .asciiCapableNumberPad, .numbersAndPunctuation:
                numbers = true
                directInput = false
                plainPunctuation = true
            case .emailAddress, .URL:
                numbers = false
                directInput = true
                plainPunctuation = true
            case .asciiCapable:
                numbers = false
                directInput = true
                plainPunctuation = false
            default:
                numbers = false
                directInput = false
                plainPunctuation = false
            }
        }
        keyboardView.applyInputContext(KeyboardInputContext(
            directInput: directInput,
            plainPunctuation: plainPunctuation,
            privateInput: isSecure,
            numbers: numbers
        ))
    }

    private func syncSelectionAndCompletions() {
        let hasSelection = !(textDocumentProxy.selectedText?.isEmpty ?? true)
        keyboardView.setHasSelection(hasSelection)
        let isPrivate = textDocumentProxy.isSecureTextEntry == true
        let before = String((textDocumentProxy.documentContextBeforeInput ?? "").suffix(64))
        let after = String((textDocumentProxy.documentContextAfterInput ?? "").prefix(32))
        if !hasSelection && !suppressingCompletions {
            keyboardView.refreshCompletions(beforeCursor: before)
        }
        if !isPrivate {
            keyboardView.setSurrounding(before: before, after: after)
        }
    }

    private func syncReturnKeyLabel() {
        let label: String
        switch textDocumentProxy.returnKeyType {
        case .send:
            label = "发送"
        case .search:
            label = "搜索"
        case .go:
            label = "前往"
        case .done:
            label = "完成"
        case .next:
            label = "下一项"
        case .join:
            label = "加入"
        case .route:
            label = "路线"
        case .continue:
            label = "继续"
        default:
            label = ""
        }
        keyboardView.setReturnLabel(label)
    }

    /// 尝试跳转宿主 App（优先 `UIWindowScene.open(_:options:completionHandler:)`，失败再回退 `UIApplication.open` 与 `extensionContext?.open`，并记诊断日志）。
    func openHostApp(path: String, featureName: String) {
        guard hasFullAccess else {
            keyboardView.showBanner("请到 系统设置 → 键盘 → 青简 开启「允许完全访问」以使用\(featureName)")
            return
        }
        guard let url = URL(string: "qingjian://\(path)") else { return }

        var chain: [String] = []
        var foundScene: UIScene? = view.window?.windowScene
        var foundApp: UIApplication?
        var responder: UIResponder? = self
        while let current = responder {
            chain.append(String(describing: type(of: current)))
            if foundScene == nil, let scene = current as? UIScene {
                foundScene = scene
            }
            if foundApp == nil, let app = current as? UIApplication {
                foundApp = app
            }
            responder = current.next
        }
        DiagnosticsLog.info("openHostApp url=\(url.absoluteString) scene=\(foundScene != nil) app=\(foundApp != nil) chain=\(chain.joined(separator: "->"))")

        let tryFallbackApp: () -> Void = { [weak self] in
            if let app = foundApp {
                app.open(url, options: [:]) { success in
                    DiagnosticsLog.info("openHostApp UIApplication.open success=\(success)")
                    if !success {
                        self?.extensionContext?.open(url) { extOk in
                            DiagnosticsLog.info("openHostApp extensionContext.open success=\(extOk)")
                            if !extOk {
                                DispatchQueue.main.async {
                                    self?.keyboardView.showBanner("无法自动跳转青简，请手动切换回「青简」App 打开\(featureName)")
                                }
                            }
                        }
                    }
                }
            } else {
                self?.extensionContext?.open(url) { extOk in
                    DiagnosticsLog.info("openHostApp extensionContext.open (no app) success=\(extOk)")
                    if !extOk {
                        DispatchQueue.main.async {
                            self?.keyboardView.showBanner("无法自动跳转青简，请手动切换回「青简」App 打开\(featureName)")
                        }
                    }
                }
            }
        }

        if let scene = foundScene {
            scene.open(url, options: nil) { success in
                DiagnosticsLog.info("openHostApp UIScene.open success=\(success)")
                if !success {
                    DispatchQueue.main.async {
                        tryFallbackApp()
                    }
                }
            }
        } else {
            tryFallbackApp()
        }
    }

    /// 按 Swift `Character` 步数换算为 `UITextDocumentProxy.adjustTextPosition` 所需的 UTF-16 code unit 偏移（正确跨越 Emoji / 代理对）。
    func moveByCharacters(_ delta: Int) {
        guard delta != 0 else { return }
        if delta < 0 {
            let steps = -delta
            let before = textDocumentProxy.documentContextBeforeInput ?? ""
            if before.isEmpty {
                textDocumentProxy.adjustTextPosition(byCharacterOffset: delta)
                return
            }
            let slice = before.suffix(steps)
            let extra = max(0, steps - slice.count)
            textDocumentProxy.adjustTextPosition(byCharacterOffset: -(slice.utf16.count + extra))
        } else {
            let steps = delta
            let after = textDocumentProxy.documentContextAfterInput ?? ""
            if after.isEmpty {
                textDocumentProxy.adjustTextPosition(byCharacterOffset: delta)
                return
            }
            let slice = after.prefix(steps)
            let extra = max(0, steps - slice.count)
            textDocumentProxy.adjustTextPosition(byCharacterOffset: slice.utf16.count + extra)
        }
    }

    /// 计算编辑板「上一行」UTF-16 偏移（保留当前列位置，正确处理 Emoji）。
    func moveCursorUpLine() {
        guard let before = textDocumentProxy.documentContextBeforeInput, !before.isEmpty else { return }
        let chars = Array(before)
        guard let curLineBreak = chars.lastIndex(of: "\n") else {
            textDocumentProxy.adjustTextPosition(byCharacterOffset: -before.utf16.count)
            return
        }
        let currentCol = chars.count - 1 - curLineBreak
        let prevLineStart = chars[..<curLineBreak].lastIndex(of: "\n").map { $0 + 1 } ?? 0
        let prevLineLen = curLineBreak - prevLineStart
        let targetIndex = prevLineStart + min(currentCol, prevLineLen)
        let movedUtf16 = String(chars[targetIndex..<chars.count]).utf16.count
        if movedUtf16 > 0 {
            textDocumentProxy.adjustTextPosition(byCharacterOffset: -movedUtf16)
        }
    }

    /// 计算编辑板「下一行」UTF-16 偏移（保留当前列位置，正确处理 Emoji）。
    func moveCursorDownLine() {
        guard let after = textDocumentProxy.documentContextAfterInput, !after.isEmpty else { return }
        let beforeChars = Array(textDocumentProxy.documentContextBeforeInput ?? "")
        let currentCol: Int
        if let lastBreak = beforeChars.lastIndex(of: "\n") {
            currentCol = beforeChars.count - 1 - lastBreak
        } else {
            currentCol = beforeChars.count
        }
        let afterChars = Array(after)
        guard let nextBreak = afterChars.firstIndex(of: "\n") else {
            textDocumentProxy.adjustTextPosition(byCharacterOffset: after.utf16.count)
            return
        }
        let nextLineStart = nextBreak + 1
        let nextLineEnd = afterChars[nextLineStart...].firstIndex(of: "\n") ?? afterChars.count
        let nextLineLen = nextLineEnd - nextLineStart
        let targetCharCount = nextLineStart + min(currentCol, nextLineLen)
        let movedUtf16 = String(afterChars[0..<targetCharCount]).utf16.count
        if movedUtf16 > 0 {
            textDocumentProxy.adjustTextPosition(byCharacterOffset: movedUtf16)
        }
    }

    /// 移动到当前行首（若已在行首则不动）。
    func moveCursorLineStart() {
        guard let before = textDocumentProxy.documentContextBeforeInput, !before.isEmpty else { return }
        let chars = Array(before)
        let startIdx = chars.lastIndex(of: "\n").map { $0 + 1 } ?? 0
        let movedUtf16 = String(chars[startIdx..<chars.count]).utf16.count
        if movedUtf16 > 0 {
            textDocumentProxy.adjustTextPosition(byCharacterOffset: -movedUtf16)
        }
    }

    /// 移动到当前行尾（若已在行尾则不动）。
    func moveCursorLineEnd() {
        guard let after = textDocumentProxy.documentContextAfterInput, !after.isEmpty else { return }
        let chars = Array(after)
        let endIdx = chars.firstIndex(of: "\n") ?? chars.count
        let movedUtf16 = String(chars[0..<endIdx]).utf16.count
        if movedUtf16 > 0 {
            textDocumentProxy.adjustTextPosition(byCharacterOffset: movedUtf16)
        }
    }
}
