import AVFoundation
import Photos
import Speech
import UIKit
import UniformTypeIdentifiers

/// 青简 iOS 宿主应用：提供键盘启用指引、全量设置页入口、权限授权承接、进程内直连全功能试打区与性能读数。
final class HomeViewController: UIViewController, QingjianKeyboardDelegate, UITextViewDelegate {
    let statusLabel = UILabel()
    let textView = UITextView()
    let themeControl = UISegmentedControl(items: ["青简绿", "素笺", "墨岩"])
    let traditionalSwitch = UISwitch()
    let embeddedKeyboard = QingjianKeyboardView()
    private var embeddedHeightConstraint: NSLayoutConstraint?
    var currentHeightPercent: Int = SharedStore.heightPercent
    var extraTopHeightPt: CGFloat = 0.0
    var beforeBackspaceSnapshot: String?
    let inlineVoiceManager = VoiceInputManager()
    var inlineVoiceActive = false
    var inlineVoiceAfterAct = false
    var inlineVoiceAfterHide = false
    /// 编辑板带选区扩选时记录固定锚点与活动端，确保向左/向右/上下扩选均连贯工作。
    var editSelectionAnchor: UITextPosition?
    var editSelectionFocus: UITextPosition?
    var updatingSelectionProgrammatically = false
    var suppressingCompletions = false
    #if DEBUG
    private var parityVerifyStarted = false
    #endif

    let quickThemeIds = ["qingjian", "sujian", "slate"]

    private var isCompactHeight: Bool {
        traitCollection.verticalSizeClass == .compact
    }

    override func viewDidLoad() {
        super.viewDidLoad()
        DiagnosticsLog.configure(process: "app")
        title = "青简输入法"
        view.backgroundColor = .systemGroupedBackground

        if ProcessInfo.processInfo.arguments.contains("--dump-diag-log") {
            let text = DiagnosticsLog.readRecentText(maxBytes: 64 * 1024)
            print("DIAG_LOG_BEGIN")
            print(text)
            print("DIAG_LOG_END")
            fflush(stdout)
            if ProcessInfo.processInfo.arguments.contains("--bench-auto-exit") {
                DispatchQueue.main.asyncAfter(deadline: .now() + 0.2) { exit(0) }
                return
            }
        }

        if ProcessInfo.processInfo.arguments.contains("--m1-bench") {
            setupBenchPlaceholderUI()
        } else {
            navigationItem.rightBarButtonItem = UIBarButtonItem(
                title: "设置",
                style: .plain,
                target: self,
                action: #selector(openFullSettings)
            )
            setupUI()
            syncPreferencesToEmbedded()
        }
    }

    override func viewWillAppear(_ animated: Bool) {
        super.viewWillAppear(animated)
        if !ProcessInfo.processInfo.arguments.contains("--m1-bench") {
            syncPreferencesToEmbedded()
        }
    }

    #if DEBUG
    override func viewDidAppear(_ animated: Bool) {
        super.viewDidAppear(animated)
        if ProcessInfo.processInfo.arguments.contains("--parity-verify"), !parityVerifyStarted {
            parityVerifyStarted = true
            DispatchQueue.main.asyncAfter(deadline: .now() + 0.4) { [weak self] in
                self?.runRealDeviceParityVerification()
            }
        }
    }
    #endif

    override func viewWillDisappear(_ animated: Bool) {
        super.viewWillDisappear(animated)
        if !ProcessInfo.processInfo.arguments.contains("--m1-bench") {
            beforeBackspaceSnapshot = nil
            clearEditSelectionTracking()
            embeddedKeyboard.suspendSession()
        }
    }

    override func traitCollectionDidChange(_ previousTraitCollection: UITraitCollection?) {
        super.traitCollectionDidChange(previousTraitCollection)
        if previousTraitCollection?.verticalSizeClass != traitCollection.verticalSizeClass {
            updateEmbeddedHeight(percent: currentHeightPercent)
        }
    }

    override func viewWillTransition(to size: CGSize, with coordinator: UIViewControllerTransitionCoordinator) {
        super.viewWillTransition(to: size, with: coordinator)
        coordinator.animate(alongsideTransition: { _ in
            self.updateEmbeddedHeight(percent: self.currentHeightPercent)
        })
    }

    /// 处理键盘扩展通过 `qingjian://` 跳转过来的语音、云配置、同步与设置请求。
    func handleDeepLink(_ url: URL) {
        guard url.scheme == "qingjian" else { return }
        let route = (url.host ?? url.path).trimmingCharacters(in: CharacterSet(charactersIn: "/")).lowercased()
        switch route {
        case "voice":
            presentVoiceSheet(inlineCommit: nil)
        case "cloud", "translate":
            openCloudSettings()
        case "sync":
            openClipboardSync()
        case "settings":
            openFullSettings()
        default:
            break
        }
    }

    @objc func openFullSettings() {
        if navigationController?.topViewController is SettingsViewController {
            return
        }
        let vc = SettingsViewController()
        vc.onSettingsChanged = { [weak self] in
            self?.syncPreferencesToEmbedded()
        }
        navigationController?.pushViewController(vc, animated: true)
    }

    func openCloudSettings() {
        if navigationController?.topViewController is CloudSettingsViewController {
            return
        }
        navigationController?.pushViewController(CloudSettingsViewController(), animated: true)
    }

    private func openClipboardSync() {
        if navigationController?.topViewController is ClipboardSyncViewController {
            return
        }
        navigationController?.pushViewController(ClipboardSyncViewController(), animated: true)
    }

    private func presentVoiceSheet(inlineCommit: ((String) -> Void)?) {
        if presentedViewController != nil {
            dismiss(animated: false)
        }
        let sheet = VoiceSheetViewController()
        sheet.onCommitInline = inlineCommit
        let nav = UINavigationController(rootViewController: sheet)
        nav.modalPresentationStyle = .pageSheet
        present(nav, animated: true)
    }

    private func presentAlert(title: String, message: String, offerSettings: Bool) {
        if presentedViewController != nil {
            dismiss(animated: false)
        }
        let alert = UIAlertController(title: title, message: message, preferredStyle: .alert)
        if offerSettings {
            alert.addAction(UIAlertAction(title: "前往系统设置", style: .default) { [weak self] _ in
                self?.openSystemSettings()
            })
        }
        alert.addAction(UIAlertAction(title: "知道了", style: .cancel))
        present(alert, animated: true)
    }

    private func setupBenchPlaceholderUI() {
        let spinner = UIActivityIndicatorView(style: .medium)
        spinner.startAnimating()

        let benchLabel = UILabel()
        benchLabel.numberOfLines = 0
        benchLabel.textAlignment = .center
        benchLabel.font = .monospacedSystemFont(ofSize: 13, weight: .medium)
        benchLabel.textColor = .secondaryLabel
        benchLabel.text = "青简 iOS 自动化压测运行中…\n（正在模拟输入整句与压力串，请稍候）"

        let stack = UIStackView(arrangedSubviews: [spinner, benchLabel])
        stack.axis = .vertical
        stack.alignment = .center
        stack.spacing = 12
        stack.translatesAutoresizingMaskIntoConstraints = false
        view.addSubview(stack)

        NSLayoutConstraint.activate([
            stack.centerXAnchor.constraint(equalTo: view.centerXAnchor),
            stack.centerYAnchor.constraint(equalTo: view.centerYAnchor),
            stack.leadingAnchor.constraint(greaterThanOrEqualTo: view.leadingAnchor, constant: 24),
            stack.trailingAnchor.constraint(lessThanOrEqualTo: view.trailingAnchor, constant: -24),
        ])

        NotificationCenter.default.addObserver(
            forName: M1BenchRunner.didFinishNotification,
            object: nil,
            queue: .main
        ) { [weak spinner, weak benchLabel] note in
            spinner?.stopAnimating()
            spinner?.isHidden = true
            benchLabel?.textColor = .label
            benchLabel?.text = (note.userInfo?["summary"] as? String) ?? "青简 iOS 自动化压测已完成"
        }
    }

    private func setupUI() {
        let groupReady = FileManager.default.containerURL(
            forSecurityApplicationGroupIdentifier: SharedStore.appGroupIdentifier
        ) != nil
        let guideLabel = UILabel()
        guideLabel.numberOfLines = 0
        guideLabel.font = .systemFont(ofSize: 13)
        guideLabel.textColor = .secondaryLabel
        let groupBadge = groupReady ? "App Group 共享已就绪" : "App Group 未连通（回退独立沙盒）"
        guideLabel.text = "启用系统键盘：系统设置 → 通用 → 键盘 → 键盘 → 添加新键盘 → 选择「青简」并开启「允许完全访问」。\n状态：\(groupBadge)。右上角「设置」可调整全部布局、主题、双拼/五笔、模糊音与通讯录。"

        let openSettingsButton = UIButton(type: .system)
        openSettingsButton.setTitle("系统设置", for: .normal)
        openSettingsButton.addTarget(self, action: #selector(openSystemSettings), for: .touchUpInside)

        statusLabel.font = .monospacedSystemFont(ofSize: 12, weight: .medium)
        statusLabel.textColor = .label
        statusLabel.text = String(format: "宿主内存: %.1f MB · 就绪", MemoryProbe.physFootprintMB())

        textView.font = .systemFont(ofSize: 17)
        textView.layer.cornerRadius = 10
        textView.backgroundColor = .secondarySystemGroupedBackground
        textView.textContainerInset = UIEdgeInsets(top: 10, left: 10, bottom: 10, right: 10)
        textView.text = ""
        textView.delegate = self

        if let idx = quickThemeIds.firstIndex(of: SharedStore.themeId) {
            themeControl.selectedSegmentIndex = idx
        } else {
            themeControl.selectedSegmentIndex = UISegmentedControl.noSegment
        }
        themeControl.addTarget(self, action: #selector(themeChanged), for: .valueChanged)

        let tradLabel = UILabel()
        tradLabel.text = "繁体"
        tradLabel.font = .systemFont(ofSize: 14)
        traditionalSwitch.isOn = SharedStore.traditional
        traditionalSwitch.addTarget(self, action: #selector(traditionalChanged), for: .valueChanged)

        let controlsRow = UIStackView(arrangedSubviews: [themeControl, tradLabel, traditionalSwitch])
        controlsRow.axis = .horizontal
        controlsRow.spacing = 10
        controlsRow.alignment = .center

        let headerRow = UIStackView(arrangedSubviews: [statusLabel, openSettingsButton])
        headerRow.axis = .horizontal
        headerRow.alignment = .center

        let stack = UIStackView(arrangedSubviews: [guideLabel, headerRow, controlsRow, textView])
        stack.axis = .vertical
        stack.spacing = 10
        stack.translatesAutoresizingMaskIntoConstraints = false
        view.addSubview(stack)

        embeddedKeyboard.translatesAutoresizingMaskIntoConstraints = false
        embeddedKeyboard.delegate = self
        view.addSubview(embeddedKeyboard)

        currentHeightPercent = SharedStore.heightPercent
        let initialHeight = SharedStore.keyboardHeightPt(
            heightPercent: currentHeightPercent,
            includeHud: QingjianKeyboardView.hasDebugHud,
            compactHeight: isCompactHeight
        )
        let heightConstraint = embeddedKeyboard.heightAnchor.constraint(equalToConstant: initialHeight)
        embeddedHeightConstraint = heightConstraint

        let minTextHeight = textView.heightAnchor.constraint(greaterThanOrEqualToConstant: 44)
        minTextHeight.priority = .defaultHigh

        NSLayoutConstraint.activate([
            stack.topAnchor.constraint(equalTo: view.safeAreaLayoutGuide.topAnchor, constant: 12),
            stack.leadingAnchor.constraint(equalTo: view.safeAreaLayoutGuide.leadingAnchor, constant: 14),
            stack.trailingAnchor.constraint(equalTo: view.safeAreaLayoutGuide.trailingAnchor, constant: -14),
            stack.bottomAnchor.constraint(equalTo: embeddedKeyboard.topAnchor, constant: -10),
            minTextHeight,

            embeddedKeyboard.leadingAnchor.constraint(equalTo: view.safeAreaLayoutGuide.leadingAnchor),
            embeddedKeyboard.trailingAnchor.constraint(equalTo: view.safeAreaLayoutGuide.trailingAnchor),
            embeddedKeyboard.bottomAnchor.constraint(equalTo: view.safeAreaLayoutGuide.bottomAnchor),
            heightConstraint,
        ])
    }

    func syncPreferencesToEmbedded() {
        currentHeightPercent = SharedStore.heightPercent
        if let idx = quickThemeIds.firstIndex(of: SharedStore.themeId) {
            themeControl.selectedSegmentIndex = idx
        } else {
            themeControl.selectedSegmentIndex = UISegmentedControl.noSegment
        }
        traditionalSwitch.isOn = SharedStore.traditional
        updateEmbeddedHeight(percent: currentHeightPercent)
        embeddedKeyboard.configure(
            needsGlobeKey: true,
            themeId: SharedStore.themeId,
            traditional: SharedStore.traditional
        )
    }

    func updateEmbeddedHeight(percent: Int) {
        currentHeightPercent = percent
        let next = SharedStore.keyboardHeightPt(
            heightPercent: percent,
            includeHud: QingjianKeyboardView.hasDebugHud,
            compactHeight: isCompactHeight
        ) + extraTopHeightPt
        embeddedHeightConstraint?.constant = next
        view.layoutIfNeeded()
    }

    func clearEditSelectionTracking() {
        editSelectionAnchor = nil
        editSelectionFocus = nil
    }

    func textBefore(position: UITextPosition) -> String {
        guard let range = textView.textRange(from: textView.beginningOfDocument, to: position) else {
            return ""
        }
        return textView.text(in: range) ?? ""
    }

    func textAfter(position: UITextPosition) -> String {
        guard let range = textView.textRange(from: position, to: textView.endOfDocument) else {
            return ""
        }
        return textView.text(in: range) ?? ""
    }

    func textBeforeCursorInTextView() -> String {
        guard let selected = textView.selectedTextRange else {
            return textView.text ?? ""
        }
        return textBefore(position: selected.start)
    }

    func textAfterCursorInTextView() -> String {
        guard let selected = textView.selectedTextRange else {
            return ""
        }
        return textAfter(position: selected.end)
    }

    func utf16Delta(from position: UITextPosition, byCharacters delta: Int) -> Int {
        guard delta != 0 else { return 0 }
        if delta < 0 {
            let before = textBefore(position: position)
            return -before.suffix(-delta).utf16.count
        } else {
            let after = textAfter(position: position)
            return after.prefix(delta).utf16.count
        }
    }

    @objc private func openSystemSettings() {
        if let url = URL(string: UIApplication.openSettingsURLString) {
            UIApplication.shared.open(url)
        }
    }

    @objc private func themeChanged() {
        let idx = themeControl.selectedSegmentIndex
        guard idx >= 0, idx < quickThemeIds.count else { return }
        let id = quickThemeIds[idx]
        SharedStore.themeId = id
        embeddedKeyboard.setAppearance(
            themeId: id,
            dark: traitCollection.userInterfaceStyle == .dark
        )
    }

    @objc private func traditionalChanged() {
        SharedStore.traditional = traditionalSwitch.isOn
        embeddedKeyboard.setTraditional(traditionalSwitch.isOn)
    }

    // MARK: - UITextViewDelegate

    func textViewDidChangeSelection(_ textView: UITextView) {
        if !updatingSelectionProgrammatically {
            clearEditSelectionTracking()
        }
        let hasSelection = textView.selectedRange.length > 0
        embeddedKeyboard.setHasSelection(hasSelection)
        if !hasSelection && !suppressingCompletions {
            let before = String(textBeforeCursorInTextView().suffix(64))
            embeddedKeyboard.refreshCompletions(beforeCursor: before)
        }
    }
}
