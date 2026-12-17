import UIKit

/// 键盘顶部内联快捷翻译浮条（零 `UITextField`，直接复用下方 Rust 自绘键盘输入）。
///
/// - 支持 6 语种（中/英/日/西/越/德）与 `⇄` 一键互换；
/// - 每次输入后 450 ms 防抖发往 `CloudService.shared.translate`，译文实时通过 `onLiveTranslation` 写入宿主输入框 `markedText`；
/// - 点击「✓」确认上屏译文，点击「×」取消并清空 `markedText`，退出即释放零常驻内存。
final class TranslateBarOverlay: UIView {
    static let barHeight: CGFloat = 54.0

    var onLiveTranslation: ((String) -> Void)?
    var onCommit: ((String) -> Void)?
    var onCancel: (() -> Void)?
    var onSourceChanged: (() -> Void)?
    var onNotice: ((String) -> Void)?

    private var sourceLang: String
    private var targetLang: String
    private var sourceChars: [Character] = []
    private var cursorIndex: Int = 0
    private var composingPreedit: String = ""
    private var lastTranslation: String = ""
    private var isTranslating = false
    private var debounceWork: DispatchWorkItem?

    private let sourceLangButton = UIButton(type: .system)
    private let swapButton = UIButton(type: .system)
    private let targetLangButton = UIButton(type: .system)
    private let textLabel = UILabel()
    private let statusLabel = UILabel()
    private let clearButton = UIButton(type: .system)
    private let cancelButton = UIButton(type: .system)
    private let confirmButton = UIButton(type: .system)
    private let topBorder = UIView()
    private let bottomBorder = UIView()

    init(isDark: Bool) {
        self.sourceLang = SharedStore.translateSourceLang
        self.targetLang = SharedStore.translateTargetLang
        if self.sourceLang == self.targetLang {
            self.targetLang = (self.sourceLang == "zh") ? "en" : "zh"
        }
        super.init(frame: .zero)
        setupViews(isDark: isDark)
        refreshUI()
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) {
        fatalError("init(coder:) has not been implemented")
    }

    deinit {
        debounceWork?.cancel()
        CloudService.shared.cancelTranslate()
    }

    var hasContent: Bool {
        !sourceChars.isEmpty || !composingPreedit.isEmpty
    }

    func applyTheme(isDark: Bool) {
        backgroundColor = isDark
            ? UIColor(white: 0.14, alpha: 1.0)
            : UIColor(red: 0.96, green: 0.97, blue: 0.96, alpha: 1.0)
        let border = isDark ? UIColor(white: 0.28, alpha: 1.0) : UIColor(white: 0.84, alpha: 1.0)
        topBorder.backgroundColor = border
        bottomBorder.backgroundColor = border
        let pillBg = isDark ? UIColor(white: 0.24, alpha: 1.0) : UIColor(white: 0.89, alpha: 1.0)
        sourceLangButton.backgroundColor = pillBg
        targetLangButton.backgroundColor = pillBg
        sourceLangButton.setTitleColor(isDark ? .white : .label, for: .normal)
        targetLangButton.setTitleColor(isDark ? .white : .label, for: .normal)
        swapButton.tintColor = isDark ? .lightGray : .secondaryLabel
        textLabel.textColor = isDark ? .white : .label
        statusLabel.textColor = isDark ? UIColor(white: 0.68, alpha: 1.0) : .secondaryLabel
        clearButton.tintColor = isDark ? .lightGray : .secondaryLabel
        cancelButton.setTitleColor(isDark ? .lightGray : .secondaryLabel, for: .normal)
        confirmButton.backgroundColor = UIColor(red: 0.14, green: 0.56, blue: 0.44, alpha: 1.0)
        confirmButton.setTitleColor(.white, for: .normal)
    }

    private func setupViews(isDark: Bool) {
        for btn in [sourceLangButton, targetLangButton] {
            btn.titleLabel?.font = .systemFont(ofSize: 13, weight: .semibold)
            btn.layer.cornerRadius = 6
            btn.clipsToBounds = true
            addSubview(btn)
        }
        sourceLangButton.addTarget(self, action: #selector(cycleSourceLang), for: .touchUpInside)
        targetLangButton.addTarget(self, action: #selector(cycleTargetLang), for: .touchUpInside)

        swapButton.setTitle("⇄", for: .normal)
        swapButton.titleLabel?.font = .systemFont(ofSize: 14, weight: .medium)
        swapButton.addTarget(self, action: #selector(swapLanguages), for: .touchUpInside)
        addSubview(swapButton)

        textLabel.font = .systemFont(ofSize: 14)
        textLabel.lineBreakMode = .byTruncatingHead
        textLabel.numberOfLines = 1
        addSubview(textLabel)

        statusLabel.font = .systemFont(ofSize: 11)
        statusLabel.lineBreakMode = .byTruncatingTail
        statusLabel.numberOfLines = 1
        addSubview(statusLabel)

        clearButton.setTitle("⌫", for: .normal)
        clearButton.titleLabel?.font = .systemFont(ofSize: 13)
        clearButton.addTarget(self, action: #selector(clearAll), for: .touchUpInside)
        addSubview(clearButton)

        cancelButton.setTitle("取消", for: .normal)
        cancelButton.titleLabel?.font = .systemFont(ofSize: 13, weight: .medium)
        cancelButton.addTarget(self, action: #selector(didTapCancel), for: .touchUpInside)
        addSubview(cancelButton)

        confirmButton.setTitle("上屏", for: .normal)
        confirmButton.titleLabel?.font = .systemFont(ofSize: 13, weight: .semibold)
        confirmButton.layer.cornerRadius = 7
        confirmButton.clipsToBounds = true
        confirmButton.addTarget(self, action: #selector(didTapConfirm), for: .touchUpInside)
        addSubview(confirmButton)

        addSubview(topBorder)
        addSubview(bottomBorder)
        applyTheme(isDark: isDark)
    }

    override func layoutSubviews() {
        super.layoutSubviews()
        let w = bounds.width
        let h = bounds.height
        let px: CGFloat = 1 / UIScreen.main.scale
        topBorder.frame = CGRect(x: 0, y: 0, width: w, height: px)
        bottomBorder.frame = CGRect(x: 0, y: h - px, width: w, height: px)

        let pad: CGFloat = 8
        let pillW: CGFloat = 28
        let pillH: CGFloat = 26
        let midY = (h - pillH) * 0.5
        sourceLangButton.frame = CGRect(x: pad, y: midY, width: pillW, height: pillH)
        swapButton.frame = CGRect(x: sourceLangButton.frame.maxX + 2, y: midY, width: 22, height: pillH)
        targetLangButton.frame = CGRect(x: swapButton.frame.maxX + 2, y: midY, width: pillW, height: pillH)

        let confirmW: CGFloat = 46
        let cancelW: CGFloat = 36
        let clearW: CGFloat = sourceChars.isEmpty ? 0 : 24
        confirmButton.frame = CGRect(x: w - pad - confirmW, y: (h - 28) * 0.5, width: confirmW, height: 28)
        cancelButton.frame = CGRect(x: confirmButton.frame.minX - 4 - cancelW, y: (h - 28) * 0.5, width: cancelW, height: 28)
        clearButton.frame = CGRect(x: cancelButton.frame.minX - (clearW > 0 ? clearW + 2 : 0), y: (h - 28) * 0.5, width: clearW, height: 28)
        clearButton.isHidden = sourceChars.isEmpty

        let textX = targetLangButton.frame.maxX + 8
        let textW = max(40, (clearW > 0 ? clearButton.frame.minX : cancelButton.frame.minX) - textX - 4)
        textLabel.frame = CGRect(x: textX, y: 6, width: textW, height: 22)
        statusLabel.frame = CGRect(x: textX, y: 29, width: textW, height: 18)
    }

    // MARK: - 文本输入接口（与 InlineEditorOverlay 对齐）

    func insertText(_ text: String) {
        guard !text.isEmpty else { return }
        composingPreedit = ""
        let chars = Array(text)
        sourceChars.insert(contentsOf: chars, at: cursorIndex)
        cursorIndex += chars.count
        scheduleTranslate()
        refreshUI()
    }

    func insertPair(_ text: String, back: Int) {
        insertText(text)
        if back > 0 {
            moveCursor(-back)
        }
    }

    func skipCloser(_ closer: String) {
        let closerChars = Array(closer)
        if cursorIndex + closerChars.count <= sourceChars.count,
           Array(sourceChars[cursorIndex..<(cursorIndex + closerChars.count)]) == closerChars {
            cursorIndex += closerChars.count
            refreshUI()
        } else {
            insertText(closer)
        }
    }

    func deletePair(open: String, close: String) {
        let openChars = Array(open)
        let closeChars = Array(close)
        if cursorIndex >= openChars.count,
           cursorIndex + closeChars.count <= sourceChars.count,
           Array(sourceChars[(cursorIndex - openChars.count)..<cursorIndex]) == openChars,
           Array(sourceChars[cursorIndex..<(cursorIndex + closeChars.count)]) == closeChars {
            sourceChars.removeSubrange((cursorIndex - openChars.count)..<(cursorIndex + closeChars.count))
            cursorIndex -= openChars.count
            scheduleTranslate()
            refreshUI()
        } else {
            deleteBackward(1)
        }
    }

    func deleteBackward(_ count: Int) {
        guard count > 0, cursorIndex > 0 else { return }
        let n = min(count, cursorIndex)
        sourceChars.removeSubrange((cursorIndex - n)..<cursorIndex)
        cursorIndex -= n
        scheduleTranslate()
        refreshUI()
    }

    func moveCursor(_ delta: Int) {
        cursorIndex = max(0, min(sourceChars.count, cursorIndex + delta))
        refreshUI()
    }

    func textBeforeCursor() -> String {
        guard cursorIndex > 0 else { return "" }
        return String(sourceChars[0..<min(cursorIndex, sourceChars.count)])
    }

    func clearBeforeCursor() -> String {
        guard cursorIndex > 0 else { return "" }
        let removed = String(sourceChars[0..<cursorIndex])
        sourceChars.removeSubrange(0..<cursorIndex)
        cursorIndex = 0
        scheduleTranslate()
        refreshUI()
        return removed
    }

    func setMarkedPreedit(_ preedit: String) {
        composingPreedit = preedit
        refreshUI()
    }

    func commitCurrentOrNewline() {
        didTapConfirm()
    }

    // MARK: - 语种切换与翻译调度

    private static func shortLabel(for code: String) -> String {
        SharedStore.translateLanguageOptions.first(where: { $0.code == code })?.short ?? code.uppercased()
    }

    @objc private func cycleSourceLang() {
        let codes = SharedStore.translateLanguageOptions.map(\.code)
        let idx = codes.firstIndex(of: sourceLang) ?? 0
        var next = codes[(idx + 1) % codes.count]
        if next == targetLang {
            let nextIdx = (codes.firstIndex(of: next) ?? 0 + 1) % codes.count
            next = codes[nextIdx]
        }
        sourceLang = next
        SharedStore.translateSourceLang = sourceLang
        scheduleTranslate(immediate: true)
        refreshUI()
    }

    @objc private func cycleTargetLang() {
        let codes = SharedStore.translateLanguageOptions.map(\.code)
        let idx = codes.firstIndex(of: targetLang) ?? 0
        var next = codes[(idx + 1) % codes.count]
        if next == sourceLang {
            let nextIdx = (codes.firstIndex(of: next) ?? 0 + 1) % codes.count
            next = codes[nextIdx]
        }
        targetLang = next
        SharedStore.translateTargetLang = targetLang
        scheduleTranslate(immediate: true)
        refreshUI()
    }

    @objc private func swapLanguages() {
        let old = sourceLang
        sourceLang = targetLang
        targetLang = old
        SharedStore.translateSourceLang = sourceLang
        SharedStore.translateTargetLang = targetLang
        scheduleTranslate(immediate: true)
        refreshUI()
    }

    @objc private func clearAll() {
        sourceChars.removeAll()
        cursorIndex = 0
        composingPreedit = ""
        lastTranslation = ""
        debounceWork?.cancel()
        CloudService.shared.cancelTranslate()
        isTranslating = false
        onLiveTranslation?("")
        refreshUI()
    }

    @objc private func didTapCancel() {
        debounceWork?.cancel()
        CloudService.shared.cancelTranslate()
        onCancel?()
    }

    @objc private func didTapConfirm() {
        debounceWork?.cancel()
        let out = !lastTranslation.isEmpty ? lastTranslation : String(sourceChars)
        if out.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
            onCancel?()
        } else {
            onCommit?(out)
        }
    }

    private func scheduleTranslate(immediate: Bool = false) {
        debounceWork?.cancel()
        onSourceChanged?()
        let text = String(sourceChars).trimmingCharacters(in: .whitespacesAndNewlines)
        if text.isEmpty {
            lastTranslation = ""
            isTranslating = false
            CloudService.shared.cancelTranslate()
            onLiveTranslation?("")
            refreshUI()
            return
        }
        let work = DispatchWorkItem { [weak self] in
            self?.runTranslate(text: text)
        }
        debounceWork = work
        let delay: TimeInterval = immediate ? 0.05 : 0.45
        DispatchQueue.main.asyncAfter(deadline: .now() + delay, execute: work)
    }

    private func runTranslate(text: String) {
        isTranslating = true
        refreshUI()
        let src = sourceLang
        let tgt = targetLang
        CloudService.shared.translate(text: text, sourceLanguage: src, targetLanguage: tgt) { [weak self] result in
            guard let self else { return }
            self.isTranslating = false
            switch result {
            case .success(let translated):
                self.lastTranslation = translated
                self.onLiveTranslation?(translated)
            case .failure(let error):
                self.onNotice?(error.localizedDescription)
            }
            self.refreshUI()
        }
    }

    private func refreshUI() {
        sourceLangButton.setTitle(Self.shortLabel(for: sourceLang), for: .normal)
        targetLangButton.setTitle(Self.shortLabel(for: targetLang), for: .normal)

        let before = String(sourceChars[0..<cursorIndex])
        let after = String(sourceChars[cursorIndex...])
        if sourceChars.isEmpty && composingPreedit.isEmpty {
            textLabel.text = "输入待翻译文字…"
            textLabel.alpha = 0.55
        } else {
            textLabel.text = "\(before)\(composingPreedit)|\(after)"
            textLabel.alpha = 1.0
        }

        if isTranslating {
            statusLabel.text = "正在翻译…"
        } else if !lastTranslation.isEmpty {
            statusLabel.text = "→ \(lastTranslation)"
        } else {
            statusLabel.text = "边打边翻，译文实时预览到输入框"
        }
        setNeedsLayout()
    }
}
