import ImageIO
import UIKit

/// 键盘内联剪贴板 / 常用语轻量编辑浮条：
/// 直接承接下方 Rust 键盘的文字提交、组句预览（marked text）、空格移光标、编辑板与退格，
/// 彻底规避 iOS 键盘扩展内无法拉起第二套 `UITextField` 响应者的系统限制，且关闭即销毁零常驻内存。
final class InlineEditorOverlay: UIView {
    /// 与 `crates/qingjian-learning` `MAX_CODE_CHARS` 对齐的常用语输入码最大长度。
    private static let maxCodeChars = 32

    enum Mode {
        case clip(index: UInt32)
        case phrase(indexPlusOne: UInt32, groups: [String])
    }

    enum Field: Int {
        case text = 0
        case group = 1
        case code = 2
    }

    let mode: Mode
    var onBeforeFieldChange: (() -> Void)?
    var onBeforeSave: (() -> Void)?
    var onCodeModeChanged: ((Bool) -> Void)?
    var onSaveClip: ((UInt32, String) -> Void)?
    var onSavePhrase: ((UInt32, String, String, String) -> Void)?
    var onCancel: (() -> Void)?

    private(set) var activeField: Field = .text
    private var textChars: [Character] = []
    private var textCursor: Int = 0
    private var groupChars: [Character] = []
    private var groupCursor: Int = 0
    private var codeChars: [Character] = []
    private var codeCursor: Int = 0
    private var markedText: String = ""
    private var availableGroups: [String] = []

    private let cancelButton = UIButton(type: .system)
    private let saveButton = UIButton(type: .system)
    private let textFieldBox = UIControl()
    private let textFieldLabel = UILabel()
    private let groupFieldBox = UIControl()
    private let groupFieldLabel = UILabel()
    private let groupCycleButton = UIButton(type: .system)
    private let codeFieldBox = UIControl()
    private let codeFieldLabel = UILabel()

    var preferredHeightPt: CGFloat {
        switch mode {
        case .clip:
            return 48.0
        case .phrase:
            return 84.0
        }
    }

    init(clipIndex: UInt32, initialText: String) {
        self.mode = .clip(index: clipIndex)
        super.init(frame: .zero)
        self.textChars = Array(initialText)
        self.textCursor = self.textChars.count
        setupUI()
        refreshLabels()
    }

    init(
        phraseIndexPlusOne: UInt32,
        initialText: String,
        initialGroup: String,
        initialCode: String,
        groups: [String]
    ) {
        self.mode = .phrase(indexPlusOne: phraseIndexPlusOne, groups: groups)
        self.availableGroups = groups.isEmpty ? ["默认"] : groups
        super.init(frame: .zero)
        self.textChars = Array(initialText)
        self.textCursor = self.textChars.count
        let resolvedGroup = initialGroup.isEmpty ? (self.availableGroups.first ?? "默认") : initialGroup
        self.groupChars = Array(resolvedGroup)
        self.groupCursor = self.groupChars.count
        self.codeChars = Array(initialCode.lowercased().filter { $0.isASCII && $0.isLetter }.prefix(Self.maxCodeChars))
        self.codeCursor = self.codeChars.count
        setupUI()
        refreshLabels()
    }

    required init?(coder: NSCoder) {
        fatalError("init(coder:) has not been implemented")
    }

    private func setupUI() {
        backgroundColor = UIColor { trait in
            trait.userInterfaceStyle == .dark
                ? UIColor(red: 0x1E / 255.0, green: 0x20 / 255.0, blue: 0x24 / 255.0, alpha: 1.0)
                : UIColor(red: 0xF1 / 255.0, green: 0xF3 / 255.0, blue: 0xF4 / 255.0, alpha: 1.0)
        }

        let fieldBg = UIColor { trait in
            trait.userInterfaceStyle == .dark
                ? UIColor(red: 0x2C / 255.0, green: 0x2F / 255.0, blue: 0x35 / 255.0, alpha: 1.0)
                : UIColor.white
        }
        let accent = UIColor(red: 0x2F / 255.0, green: 0x8F / 255.0, blue: 0x62 / 255.0, alpha: 1.0)

        cancelButton.setTitle("取消", for: .normal)
        cancelButton.titleLabel?.font = .systemFont(ofSize: 14, weight: .medium)
        cancelButton.tintColor = UIColor { trait in
            trait.userInterfaceStyle == .dark
                ? UIColor(white: 0.78, alpha: 1.0)
                : UIColor(white: 0.35, alpha: 1.0)
        }
        cancelButton.addTarget(self, action: #selector(handleCancel), for: .touchUpInside)
        addSubview(cancelButton)

        saveButton.setTitle("保存", for: .normal)
        saveButton.titleLabel?.font = .systemFont(ofSize: 14, weight: .semibold)
        saveButton.tintColor = accent
        saveButton.addTarget(self, action: #selector(handleSave), for: .touchUpInside)
        addSubview(saveButton)

        configureBox(textFieldBox, label: textFieldLabel, bg: fieldBg, tag: Field.text.rawValue)
        addSubview(textFieldBox)

        if case .phrase = mode {
            configureBox(groupFieldBox, label: groupFieldLabel, bg: fieldBg, tag: Field.group.rawValue)
            addSubview(groupFieldBox)

            groupCycleButton.setTitle("换组", for: .normal)
            groupCycleButton.titleLabel?.font = .systemFont(ofSize: 12, weight: .medium)
            groupCycleButton.tintColor = accent
            groupCycleButton.addTarget(self, action: #selector(handleCycleGroup), for: .touchUpInside)
            addSubview(groupCycleButton)

            configureBox(codeFieldBox, label: codeFieldLabel, bg: fieldBg, tag: Field.code.rawValue)
            addSubview(codeFieldBox)
        }
    }

    private func configureBox(_ box: UIControl, label: UILabel, bg: UIColor, tag: Int) {
        box.backgroundColor = bg
        box.layer.cornerRadius = 8.0
        box.layer.borderWidth = 1.0
        box.tag = tag
        box.addTarget(self, action: #selector(handleSelectField(_:)), for: .touchUpInside)

        label.font = .systemFont(ofSize: 14)
        label.lineBreakMode = .byTruncatingHead
        label.isUserInteractionEnabled = false
        box.addSubview(label)
    }

    override func traitCollectionDidChange(_ previousTraitCollection: UITraitCollection?) {
        super.traitCollectionDidChange(previousTraitCollection)
        if previousTraitCollection?.userInterfaceStyle != traitCollection.userInterfaceStyle {
            refreshLabels()
        }
    }

    override func layoutSubviews() {
        super.layoutSubviews()
        let pad: CGFloat = 8.0
        let btnW: CGFloat = 46.0
        let rowH: CGFloat = 34.0
        let y1: CGFloat = 7.0

        cancelButton.frame = CGRect(x: pad, y: y1, width: btnW, height: rowH)
        saveButton.frame = CGRect(x: bounds.width - pad - btnW, y: y1, width: btnW, height: rowH)
        let textX = pad + btnW + 6.0
        let textW = max(60.0, bounds.width - textX - pad - btnW - 6.0)
        textFieldBox.frame = CGRect(x: textX, y: y1, width: textW, height: rowH)
        textFieldLabel.frame = textFieldBox.bounds.insetBy(dx: 8.0, dy: 0.0)

        if case .phrase = mode {
            let y2: CGFloat = y1 + rowH + 6.0
            let row2H: CGFloat = 30.0
            let cycleW: CGFloat = 42.0
            let gap: CGFloat = 6.0
            let avail = max(120.0, bounds.width - pad * 2.0 - cycleW - gap * 2.0)
            let groupW = (avail * 0.5).rounded()
            let codeW = max(60.0, avail - groupW)
            groupFieldBox.frame = CGRect(x: pad, y: y2, width: groupW, height: row2H)
            groupFieldLabel.frame = groupFieldBox.bounds.insetBy(dx: 8.0, dy: 0.0)
            groupCycleButton.frame = CGRect(x: groupFieldBox.frame.maxX + gap, y: y2, width: cycleW, height: row2H)
            codeFieldBox.frame = CGRect(x: groupCycleButton.frame.maxX + gap, y: y2, width: codeW, height: row2H)
            codeFieldLabel.frame = codeFieldBox.bounds.insetBy(dx: 8.0, dy: 0.0)
        }
    }

    @objc private func handleSelectField(_ sender: UIControl) {
        guard let next = Field(rawValue: sender.tag), next != activeField else { return }
        // 切换字段前先通知键盘重置 Rust 组句会话，防止候选条残留上一字段的拼音/候选串进新字段
        markedText = ""
        onBeforeFieldChange?()
        let wasCode = (activeField == .code)
        activeField = next
        let isCode = (activeField == .code)
        if wasCode != isCode {
            onCodeModeChanged?(isCode)
        }
        refreshLabels()
    }

    @objc private func handleCycleGroup() {
        guard !availableGroups.isEmpty else { return }
        if activeField == .group {
            markedText = ""
            onBeforeFieldChange?()
        }
        let cur = String(groupChars)
        let nextIdx: Int
        if let idx = availableGroups.firstIndex(of: cur) {
            nextIdx = (idx + 1) % availableGroups.count
        } else {
            nextIdx = 0
        }
        groupChars = Array(availableGroups[nextIdx])
        groupCursor = groupChars.count
        refreshLabels()
    }

    @objc private func handleCancel() {
        if activeField == .code {
            onCodeModeChanged?(false)
        }
        onCancel?()
    }

    @objc private func handleSave() {
        // 先由 Rust `settle_session()` 正确收尾当前组句（如注音首候选 / 拼音去分词符），再持久化
        onBeforeSave?()
        markedText = ""
        if activeField == .code {
            onCodeModeChanged?(false)
        }
        switch mode {
        case let .clip(index):
            onSaveClip?(index, String(textChars))
        case let .phrase(indexPlusOne, _):
            onSavePhrase?(indexPlusOne, String(textChars), String(groupChars), String(codeChars))
        }
    }

    // MARK: - 文本缓冲操作（直连 Rust 键盘输出）

    func insertText(_ text: String) {
        markedText = ""
        let filtered: String
        if activeField == .code {
            let remaining = max(0, Self.maxCodeChars - codeChars.count)
            filtered = String(text.lowercased().filter { $0.isASCII && $0.isLetter }.prefix(remaining))
        } else {
            filtered = text
        }
        guard !filtered.isEmpty else {
            refreshLabels()
            return
        }
        mutateActive { chars, cursor in
            let inserted = Array(filtered)
            let clamped = max(0, min(cursor, chars.count))
            chars.insert(contentsOf: inserted, at: clamped)
            cursor = clamped + inserted.count
        }
        refreshLabels()
    }

    func insertPair(_ text: String, back: Int) {
        insertText(text)
        if back > 0 {
            moveCursor(-back)
        }
    }

    func skipCloser(_ closer: String) {
        let closerChars = Array(closer)
        var skipped = false
        mutateActive { chars, cursor in
            let clamped = max(0, min(cursor, chars.count))
            if clamped + closerChars.count <= chars.count &&
                Array(chars[clamped..<(clamped + closerChars.count)]) == closerChars {
                cursor = clamped + closerChars.count
                skipped = true
            }
        }
        if !skipped {
            insertText(closer)
        } else {
            refreshLabels()
        }
    }

    func deleteBackward(_ count: Int) {
        markedText = ""
        let n = max(1, count)
        mutateActive { chars, cursor in
            let clamped = max(0, min(cursor, chars.count))
            let removeCount = min(n, clamped)
            if removeCount > 0 {
                chars.removeSubrange((clamped - removeCount)..<clamped)
                cursor = clamped - removeCount
            }
        }
        refreshLabels()
    }

    func deletePair(open: String, close: String) {
        markedText = ""
        let openChars = Array(open)
        let closeChars = Array(close)
        var deletedPair = false
        mutateActive { chars, cursor in
            let clamped = max(0, min(cursor, chars.count))
            if clamped >= openChars.count &&
                clamped + closeChars.count <= chars.count &&
                Array(chars[(clamped - openChars.count)..<clamped]) == openChars &&
                Array(chars[clamped..<(clamped + closeChars.count)]) == closeChars {
                chars.removeSubrange((clamped - openChars.count)..<(clamped + closeChars.count))
                cursor = clamped - openChars.count
                deletedPair = true
            }
        }
        if !deletedPair {
            deleteBackward(1)
        } else {
            refreshLabels()
        }
    }

    func moveCursor(_ delta: Int) {
        mutateActive { chars, cursor in
            cursor = max(0, min(chars.count, cursor + delta))
        }
        refreshLabels()
    }

    /// 拦截编辑板动作作用到当前浮条字段，避免误改背后宿主 App 输入框。
    func performEditAction(op: UInt8) {
        switch op {
        case 0, 4: // Up / Line start
            mutateActive { _, cursor in cursor = 0 }
            refreshLabels()
        case 1, 5: // Down / Line end
            mutateActive { chars, cursor in cursor = chars.count }
            refreshLabels()
        case 2: // Left
            moveCursor(-1)
        case 3: // Right
            moveCursor(1)
        default:
            break
        }
    }

    func textBeforeCursor() -> String {
        var result = ""
        mutateActive { chars, cursor in
            let clamped = max(0, min(cursor, chars.count))
            if clamped > 0 {
                result = String(chars[0..<clamped])
            }
        }
        return result
    }

    func clearBeforeCursor() -> String {
        markedText = ""
        var removed = ""
        mutateActive { chars, cursor in
            let clamped = max(0, min(cursor, chars.count))
            if clamped > 0 {
                removed = String(chars[0..<clamped])
                chars.removeSubrange(0..<clamped)
                cursor = 0
            }
        }
        refreshLabels()
        return removed
    }

    func insertNewline() {
        if activeField == .text, case .clip = mode {
            insertText("\n")
        } else {
            handleSave()
        }
    }

    func setMarkedText(_ text: String) {
        markedText = text
        refreshLabels()
    }

    func clearMarkedText() {
        guard !markedText.isEmpty else { return }
        markedText = ""
        refreshLabels()
    }

    private func mutateActive(_ body: (inout [Character], inout Int) -> Void) {
        switch activeField {
        case .text:
            body(&textChars, &textCursor)
        case .group:
            body(&groupChars, &groupCursor)
        case .code:
            body(&codeChars, &codeCursor)
        }
    }

    private func refreshLabels() {
        let dark = traitCollection.userInterfaceStyle == .dark
        let activeBorder = UIColor(red: 0x2F / 255.0, green: 0x8F / 255.0, blue: 0x62 / 255.0, alpha: 1.0).cgColor
        let idleBorder = (dark ? UIColor(white: 0.35, alpha: 0.7) : UIColor(white: 0.80, alpha: 1.0)).cgColor

        textFieldBox.layer.borderColor = (activeField == .text) ? activeBorder : idleBorder
        textFieldLabel.attributedText = renderFieldText(
            prefix: "",
            placeholder: modePlaceholder,
            chars: textChars,
            cursor: textCursor,
            isActive: activeField == .text,
            dark: dark
        )

        if case .phrase = mode {
            groupFieldBox.layer.borderColor = (activeField == .group) ? activeBorder : idleBorder
            groupFieldLabel.attributedText = renderFieldText(
                prefix: "分组: ",
                placeholder: "默认",
                chars: groupChars,
                cursor: groupCursor,
                isActive: activeField == .group,
                dark: dark
            )

            codeFieldBox.layer.borderColor = (activeField == .code) ? activeBorder : idleBorder
            codeFieldLabel.attributedText = renderFieldText(
                prefix: "输入码: ",
                placeholder: "选填英文字母",
                chars: codeChars,
                cursor: codeCursor,
                isActive: activeField == .code,
                dark: dark
            )
        }
    }

    private var modePlaceholder: String {
        switch mode {
        case .clip:
            return "编辑剪贴板内容"
        case .phrase:
            return "输入常用语正文"
        }
    }

    private func renderFieldText(
        prefix: String,
        placeholder: String,
        chars: [Character],
        cursor: Int,
        isActive: Bool,
        dark: Bool
    ) -> NSAttributedString {
        let primaryColor = dark ? UIColor(white: 0.94, alpha: 1.0) : UIColor(white: 0.12, alpha: 1.0)
        let secondaryColor = dark ? UIColor(white: 0.56, alpha: 1.0) : UIColor(white: 0.52, alpha: 1.0)
        let accentColor = UIColor(red: 0x2F / 255.0, green: 0x8F / 255.0, blue: 0x62 / 255.0, alpha: 1.0)

        let out = NSMutableAttributedString()
        if !prefix.isEmpty {
            out.append(NSAttributedString(string: prefix, attributes: [.foregroundColor: secondaryColor]))
        }
        let clamped = max(0, min(cursor, chars.count))
        let before = String(chars[0..<clamped]).replacingOccurrences(of: "\n", with: "↵")
        let after = String(chars[clamped..<chars.count]).replacingOccurrences(of: "\n", with: "↵")

        if chars.isEmpty && (!isActive || markedText.isEmpty) {
            if isActive {
                out.append(NSAttributedString(string: "|", attributes: [.foregroundColor: accentColor]))
            }
            out.append(NSAttributedString(string: placeholder, attributes: [.foregroundColor: secondaryColor]))
            return out
        }

        if !before.isEmpty {
            out.append(NSAttributedString(string: before, attributes: [.foregroundColor: primaryColor]))
        }
        if isActive {
            if !markedText.isEmpty {
                out.append(NSAttributedString(
                    string: markedText,
                    attributes: [
                        .foregroundColor: primaryColor,
                        .underlineStyle: NSUnderlineStyle.single.rawValue,
                        .underlineColor: accentColor,
                    ]
                ))
            }
            out.append(NSAttributedString(string: "|", attributes: [.foregroundColor: accentColor]))
        }
        if !after.isEmpty {
            out.append(NSAttributedString(string: after, attributes: [.foregroundColor: primaryColor]))
        }
        return out
    }
}

/// 剪贴板图片长按全键盘预览浮层（ImageIO 低内存降采样，关闭即释放）。
final class ImagePreviewOverlay: UIView {
    let imagePath: String
    var onClose: (() -> Void)?
    var onSave: ((String) -> Void)?
    var onCopy: ((String) -> Void)?

    private let imageView = UIImageView()
    private let backButton = UIButton(type: .system)
    private let saveButton = UIButton(type: .system)
    private let copyButton = UIButton(type: .system)

    init(path: String, maxPixelSize: Int) {
        self.imagePath = path
        super.init(frame: .zero)
        backgroundColor = UIColor(white: 0.06, alpha: 0.94)

        imageView.contentMode = .scaleAspectFit
        imageView.image = Self.decodeThumbnail(path: path, maxPixelSize: maxPixelSize)
        addSubview(imageView)

        configureButton(backButton, title: "返回", bg: UIColor(white: 0.22, alpha: 0.95), action: #selector(handleClose))
        configureButton(saveButton, title: "保存相册", bg: UIColor(white: 0.22, alpha: 0.95), action: #selector(handleSave))
        configureButton(copyButton, title: "复制图片", bg: UIColor(red: 0x2F / 255.0, green: 0x8F / 255.0, blue: 0x62 / 255.0, alpha: 1.0), action: #selector(handleCopy))
        addSubview(backButton)
        addSubview(saveButton)
        addSubview(copyButton)
    }

    required init?(coder: NSCoder) {
        fatalError("init(coder:) has not been implemented")
    }

    private func configureButton(_ button: UIButton, title: String, bg: UIColor, action: Selector) {
        button.setTitle(title, for: .normal)
        button.setTitleColor(.white, for: .normal)
        button.titleLabel?.font = .systemFont(ofSize: 13, weight: .semibold)
        button.backgroundColor = bg
        button.layer.cornerRadius = 8.0
        button.addTarget(self, action: action, for: .touchUpInside)
    }

    override func layoutSubviews() {
        super.layoutSubviews()
        let barH: CGFloat = 44.0
        let pad: CGFloat = 10.0
        imageView.frame = CGRect(
            x: pad,
            y: pad,
            width: max(1.0, bounds.width - pad * 2.0),
            height: max(1.0, bounds.height - barH - pad * 2.0)
        )
        let btnY = bounds.height - barH + 5.0
        let btnH: CGFloat = 34.0
        let gap: CGFloat = 10.0
        let btnW = max(64.0, (bounds.width - pad * 2.0 - gap * 2.0) / 3.0)
        backButton.frame = CGRect(x: pad, y: btnY, width: btnW, height: btnH)
        saveButton.frame = CGRect(x: pad + btnW + gap, y: btnY, width: btnW, height: btnH)
        copyButton.frame = CGRect(x: pad + (btnW + gap) * 2.0, y: btnY, width: btnW, height: btnH)
    }

    @objc private func handleClose() {
        onClose?()
    }

    @objc private func handleSave() {
        onSave?(imagePath)
    }

    @objc private func handleCopy() {
        onCopy?(imagePath)
    }

    static func decodeThumbnail(path: String, maxPixelSize: Int) -> UIImage? {
        let url = URL(fileURLWithPath: path) as CFURL
        guard let source = CGImageSourceCreateWithURL(url, nil) else { return nil }
        let options: [CFString: Any] = [
            kCGImageSourceCreateThumbnailFromImageAlways: true,
            kCGImageSourceCreateThumbnailWithTransform: true,
            kCGImageSourceShouldCacheImmediately: true,
            kCGImageSourceThumbnailMaxPixelSize: max(64, maxPixelSize),
        ]
        guard let cg = CGImageSourceCreateThumbnailAtIndex(source, 0, options as CFDictionary) else {
            return nil
        }
        return UIImage(cgImage: cg)
    }
}
