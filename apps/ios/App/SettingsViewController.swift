import Contacts
import UIKit

/// 青简 iOS 宿主应用全量设置页：覆盖布局/双拼/五笔、10 套内置主题、字号与高度、输入选项、手势与反馈、剪贴板与通讯录同步。
final class SettingsViewController: UITableViewController {
    var onSettingsChanged: (() -> Void)?

    private enum Section: Int, CaseIterable {
        case services
        case dataManage
        case layout
        case appearance
        case input
        case gestures
        case clipboardContacts
        case diagnostics

        var title: String {
            switch self {
            case .services: return "云服务、语音与同步"
            case .dataManage: return "词库、生词本与数据"
            case .layout: return "键盘布局与输入方案"
            case .appearance: return "外观与尺寸"
            case .input: return "输入与候选选项"
            case .gestures: return "手势与触觉反馈"
            case .clipboardContacts: return "剪贴板与通讯录"
            case .diagnostics: return "诊断与日志"
            }
        }
    }

    private enum Row {
        case picker(title: String, detail: () -> String, options: [(key: String, name: String)], current: () -> String, apply: (String) -> Void)
        case toggle(title: String, get: () -> Bool, set: (Bool) -> Void)
        case action(title: String, detail: () -> String, destructive: Bool, handler: () -> Void)
        case fuzzyRules
        case syncContacts
        case exportLogs
        case clearLogs
    }

    private var rowsBySection: [[Row]] = []

    init() {
        super.init(style: .insetGrouped)
    }

    required init?(coder: NSCoder) {
        super.init(style: .insetGrouped)
    }

    override func viewDidLoad() {
        super.viewDidLoad()
        title = "键盘设置"
        rebuildRows()
    }

    override func viewWillAppear(_ animated: Bool) {
        super.viewWillAppear(animated)
        tableView.reloadData()
    }

    private func notifyChanged(reloadTable: Bool = true) {
        onSettingsChanged?()
        if reloadTable {
            tableView.reloadData()
        }
    }

    private func rebuildRows() {
        let heightOptions: [(key: String, name: String)] = stride(from: 70, through: 150, by: 10).map {
            ("\($0)", "\($0)%")
        }
        let countOptions: [(key: String, name: String)] = (0...3).map {
            ("\($0)", $0 == 0 ? "关闭" : "\($0) 个")
        }
        let clipLimitOptions: [(key: String, name: String)] = [20, 50, 100, 200, 500].map {
            ("\($0)", "\($0) 条")
        }
        let englishMaxOptions: [(key: String, name: String)] = (1...4).map {
            ("\($0)", "最多 \($0) 个")
        }
        let englishMinPosOptions: [(key: String, name: String)] = (1...9).map {
            ("\($0)", "第 \($0) 位起")
        }
        let textSizePickerOptions: [(key: String, name: String)] = SharedStore.textSizeOptions.map {
            ($0.key, $0.name)
        }
        let themePickerOptions: [(key: String, name: String)] = SharedStore.builtInThemes.map {
            ($0.id, $0.name)
        }

        rowsBySection = [
            // Section 0: 云服务、语音与同步
            [
                .action(
                    title: "云端大模型（翻译 / 云联想 / 释义）",
                    detail: {
                        if !SecretStore.hasCloudApiKey { return "未配置" }
                        return SharedStore.cloudPredict ? "云联想已开" : "翻译已就绪"
                    },
                    destructive: false,
                    handler: { [weak self] in
                        self?.navigationController?.pushViewController(CloudSettingsViewController(), animated: true)
                    }
                ),
                .action(
                    title: "语音识别",
                    detail: {
                        SharedStore.voiceProvider == "volcengine" ? "火山引擎豆包" : "系统语音"
                    },
                    destructive: false,
                    handler: { [weak self] in
                        self?.navigationController?.pushViewController(VoiceSettingsViewController(), animated: true)
                    }
                ),
                .action(
                    title: "局域网剪贴板同步",
                    detail: {
                        SharedStore.clipboardSyncEnabled ? "已开启" : "未开启"
                    },
                    destructive: false,
                    handler: { [weak self] in
                        self?.navigationController?.pushViewController(ClipboardSyncViewController(), animated: true)
                    }
                ),
            ],
            // Section 1: 词库、生词本与数据
            [
                .action(
                    title: "词库与释义表（导入 / 下载）",
                    detail: { "管理" },
                    destructive: false,
                    handler: { [weak self] in
                        self?.navigationController?.pushViewController(DictionariesViewController(), animated: true)
                    }
                ),
                .action(
                    title: "生词本",
                    detail: { SharedStore.learningLanguage == "off" ? "已关闭" : SharedStore.learningLanguage.uppercased() },
                    destructive: false,
                    handler: { [weak self] in
                        self?.navigationController?.pushViewController(VocabularyViewController(), animated: true)
                    }
                ),
                .action(
                    title: "输入统计",
                    detail: { "详情" },
                    destructive: false,
                    handler: { [weak self] in
                        self?.navigationController?.pushViewController(StatsViewController(), animated: true)
                    }
                ),
                .action(
                    title: "导出学习数据备份（ZIP）",
                    detail: { "备份" },
                    destructive: false,
                    handler: { [weak self] in
                        self?.exportLearningBackup()
                    }
                ),
                .action(
                    title: "清空学习数据",
                    detail: { "" },
                    destructive: true,
                    handler: { [weak self] in
                        self?.confirmClearLearning()
                    }
                ),
            ],
            // Section 2: 布局与方案
            [
                .picker(
                    title: "主键盘布局",
                    detail: { SharedStore.layoutOptions.first(where: { $0.key == SharedStore.keyboardLayout })?.name ?? SharedStore.keyboardLayout },
                    options: SharedStore.layoutOptions,
                    current: { SharedStore.keyboardLayout },
                    apply: { SharedStore.keyboardLayout = $0 }
                ),
                .picker(
                    title: "默认输入语言",
                    detail: { SharedStore.languageOptions.first(where: { $0.key == SharedStore.language })?.name ?? SharedStore.language },
                    options: SharedStore.languageOptions,
                    current: { SharedStore.language },
                    apply: { SharedStore.language = $0 }
                ),
                .picker(
                    title: "配对切换语言",
                    detail: { SharedStore.languageOptions.first(where: { $0.key == SharedStore.languagePartner })?.name ?? SharedStore.languagePartner },
                    options: SharedStore.languageOptions,
                    current: { SharedStore.languagePartner },
                    apply: { SharedStore.languagePartner = $0 }
                ),
                .toggle(title: "切换语言时保留中文", get: { SharedStore.keepChinese }, set: { SharedStore.keepChinese = $0 }),
                .picker(
                    title: "双拼方案",
                    detail: { SharedStore.shuangpinSchemes.first(where: { $0.key == SharedStore.shuangpinScheme })?.name ?? SharedStore.shuangpinScheme },
                    options: SharedStore.shuangpinSchemes,
                    current: { SharedStore.shuangpinScheme },
                    apply: { SharedStore.shuangpinScheme = $0 }
                ),
                .toggle(title: "双拼显示键帽提示", get: { SharedStore.shuangpinHints }, set: { SharedStore.shuangpinHints = $0 }),
                .toggle(title: "双拼显示原始编码", get: { SharedStore.shuangpinRawPreedit }, set: { SharedStore.shuangpinRawPreedit = $0 }),
                .toggle(title: "五笔拼音混输", get: { SharedStore.wubiMixed }, set: { SharedStore.wubiMixed = $0 }),
                .toggle(title: "五笔空码自动清屏", get: { SharedStore.wubiClearOnEmpty }, set: { SharedStore.wubiClearOnEmpty = $0 }),
            ],
            // Section 1: 外观与尺寸
            [
                .picker(
                    title: "键盘主题",
                    detail: { SharedStore.builtInThemes.first(where: { $0.id == SharedStore.themeId })?.name ?? SharedStore.themeId },
                    options: themePickerOptions,
                    current: { SharedStore.themeId },
                    apply: { SharedStore.themeId = $0 }
                ),
                .picker(
                    title: "候选文字大小",
                    detail: { SharedStore.textSizeOptions.first(where: { $0.key == SharedStore.textSize })?.name ?? "标准" },
                    options: textSizePickerOptions,
                    current: { SharedStore.textSize },
                    apply: { SharedStore.textSize = $0 }
                ),
                .picker(
                    title: "键面文字大小",
                    detail: { SharedStore.textSizeOptions.first(where: { $0.key == SharedStore.keyTextSize })?.name ?? "标准" },
                    options: textSizePickerOptions,
                    current: { SharedStore.keyTextSize },
                    apply: { SharedStore.keyTextSize = $0 }
                ),
                .picker(
                    title: "键盘高度",
                    detail: { "\(SharedStore.heightPercent)%" },
                    options: heightOptions,
                    current: { "\(SharedStore.heightPercent)" },
                    apply: { if let v = Int($0) { SharedStore.heightPercent = v } }
                ),
                .picker(
                    title: "常用手布局",
                    detail: { SharedStore.arrangementOptions.first(where: { $0.key == SharedStore.arrangement })?.name ?? "默认" },
                    options: SharedStore.arrangementOptions,
                    current: { SharedStore.arrangement },
                    apply: { SharedStore.arrangement = $0 }
                ),
            ],
            // Section 2: 输入与候选
            [
                .toggle(title: "繁体输出", get: { SharedStore.traditional }, set: { SharedStore.traditional = $0 }),
                .picker(
                    title: "繁体地区字形",
                    detail: { SharedStore.traditionalVariantOptions.first(where: { $0.key == SharedStore.traditionalVariant })?.name ?? "台湾正体" },
                    options: SharedStore.traditionalVariantOptions,
                    current: { SharedStore.traditionalVariant },
                    apply: { SharedStore.traditionalVariant = $0 }
                ),
                .toggle(title: "中文全角标点", get: { SharedStore.fullWidthPunct }, set: { SharedStore.fullWidthPunct = $0 }),
                .toggle(title: "中文成对标点补全", get: { SharedStore.pairPunctuation }, set: { SharedStore.pairPunctuation = $0 }),
                .toggle(title: "英文成对标点补全", get: { SharedStore.englishPairPunctuation }, set: { SharedStore.englishPairPunctuation = $0 }),
                .picker(
                    title: "候选学习释义语言",
                    detail: { SharedStore.learningLanguageOptions.first(where: { $0.key == SharedStore.learningLanguage })?.name ?? "英语" },
                    options: SharedStore.learningLanguageOptions,
                    current: { SharedStore.learningLanguage },
                    apply: { SharedStore.learningLanguage = $0 }
                ),
                .fuzzyRules,
                .toggle(title: "拼音混出英文词", get: { SharedStore.englishInChinese }, set: { SharedStore.englishInChinese = $0 }),
                .picker(
                    title: "中文下英文候选上限",
                    detail: { "最多 \(SharedStore.englishMaxInChinese) 个" },
                    options: englishMaxOptions,
                    current: { "\(SharedStore.englishMaxInChinese)" },
                    apply: { if let v = Int($0) { SharedStore.englishMaxInChinese = v } }
                ),
                .picker(
                    title: "英文候选最高排位",
                    detail: { "第 \(SharedStore.englishMinPosition) 位起" },
                    options: englishMinPosOptions,
                    current: { "\(SharedStore.englishMinPosition)" },
                    apply: { if let v = Int($0) { SharedStore.englishMinPosition = v } }
                ),
                .toggle(title: "英文模式显示候选", get: { SharedStore.englishCandidates }, set: { SharedStore.englishCandidates = $0 }),
                .toggle(title: "中文候选优先于英文", get: { SharedStore.chineseFirst }, set: { SharedStore.chineseFirst = $0 }),
                .toggle(title: "拼写纠错", get: { SharedStore.spellingCorrection }, set: { SharedStore.spellingCorrection = $0 }),
                .toggle(title: "常见错音容错", get: { SharedStore.misreadingCorrection }, set: { SharedStore.misreadingCorrection = $0 }),
                .toggle(title: "零声母简写", get: { SharedStore.zeroInitialAbbreviation }, set: { SharedStore.zeroInitialAbbreviation = $0 }),
                .toggle(title: "分次选词先留在组句", get: { SharedStore.holdSelections }, set: { SharedStore.holdSelections = $0 }),
                .toggle(title: "中文上屏后下一词联想", get: { SharedStore.followUps }, set: { SharedStore.followUps = $0 }),
                .toggle(title: "长候选差异字高亮", get: { SharedStore.candidateDiffHighlight }, set: { SharedStore.candidateDiffHighlight = $0 }),
                .toggle(title: "学习个人输入习惯", get: { SharedStore.learning }, set: { SharedStore.learning = $0 }),
                .toggle(title: "记录生词本", get: { SharedStore.vocabulary }, set: { SharedStore.vocabulary = $0 }),
                .picker(
                    title: "候选 Emoji 数量",
                    detail: { SharedStore.emojiCount == 0 ? "关闭" : "\(SharedStore.emojiCount) 个" },
                    options: countOptions,
                    current: { "\(SharedStore.emojiCount)" },
                    apply: { if let v = Int($0) { SharedStore.emojiCount = v } }
                ),
                .picker(
                    title: "候选颜文字数量",
                    detail: { SharedStore.kaomojiCount == 0 ? "关闭" : "\(SharedStore.kaomojiCount) 个" },
                    options: countOptions,
                    current: { "\(SharedStore.kaomojiCount)" },
                    apply: { if let v = Int($0) { SharedStore.kaomojiCount = v } }
                ),
                .picker(
                    title: "候选符号数量",
                    detail: { SharedStore.symbolsCount == 0 ? "关闭" : "\(SharedStore.symbolsCount) 个" },
                    options: countOptions,
                    current: { "\(SharedStore.symbolsCount)" },
                    apply: { if let v = Int($0) { SharedStore.symbolsCount = v } }
                ),
            ],
            // Section 3: 手势与反馈
            [
                .toggle(title: "按键触觉反馈", get: { SharedStore.haptic }, set: { SharedStore.haptic = $0 }),
                .toggle(title: "按键弹出气泡", get: { SharedStore.keyPopup }, set: { SharedStore.keyPopup = $0 }),
                .toggle(title: "上滑输入角标符号/数字", get: { SharedStore.flickSymbols }, set: { SharedStore.flickSymbols = $0 }),
                .toggle(title: "下滑快捷编辑 (z/x/c/v)", get: { SharedStore.flickDownEdit }, set: { SharedStore.flickDownEdit = $0 }),
                .toggle(title: "删除键上滑清空", get: { SharedStore.flickClear }, set: { SharedStore.flickClear = $0 }),
                .toggle(title: "下滑删除整行", get: { SharedStore.flickDeleteLine }, set: { SharedStore.flickDeleteLine = $0 }),
                .toggle(title: "左划删除一个词", get: { SharedStore.flickDeleteWord }, set: { SharedStore.flickDeleteWord = $0 }),
                .toggle(title: "拖删时中文逐字", get: { SharedStore.flickDeleteByCharChinese }, set: { SharedStore.flickDeleteByCharChinese = $0 }),
                .toggle(title: "拖删时英文逐字", get: { SharedStore.flickDeleteByCharEnglish }, set: { SharedStore.flickDeleteByCharEnglish = $0 }),
                .toggle(title: "空格横滑移动光标", get: { SharedStore.spaceCursor }, set: { SharedStore.spaceCursor = $0 }),
                .toggle(title: "空格旁显示句号键", get: { SharedStore.showPeriodKey }, set: { SharedStore.showPeriodKey = $0 }),
                .toggle(title: "固定常用符号顺序", get: { SharedStore.pinCommonSymbols }, set: { SharedStore.pinCommonSymbols = $0 }),
                .toggle(title: "长按字母默认出大写", get: { SharedStore.longPressUpper }, set: { SharedStore.longPressUpper = $0 }),
            ],
            // Section 4: 剪贴板与通讯录
            [
                .picker(
                    title: "剪贴板保留上限",
                    detail: { "\(SharedStore.clipboardLimit) 条" },
                    options: clipLimitOptions,
                    current: { "\(SharedStore.clipboardLimit)" },
                    apply: { if let v = Int($0) { SharedStore.clipboardLimit = v } }
                ),
                .toggle(title: "剪贴板代码语法高亮", get: { SharedStore.codeHighlight }, set: { SharedStore.codeHighlight = $0 }),
                .toggle(title: "通讯录人名联想", get: { SharedStore.contactsEnabled }, set: { [weak self] enabled in
                    SharedStore.contactsEnabled = enabled
                    if enabled {
                        self?.syncContactsFromStore()
                    } else {
                        SharedStore.saveContactsJson(nil)
                    }
                }),
                .toggle(title: "选人名后补全电话/邮箱", get: { SharedStore.contactDetails }, set: { SharedStore.contactDetails = $0 }),
                .syncContacts,
            ],
            [
                .toggle(title: "详细诊断日志（排查误触/上屏时开启）", get: { SharedStore.verboseLog }, set: { on in
                    SharedStore.verboseLog = on
                    DiagnosticsLog.info("verbose log toggled=\(on ? 1 : 0)")
                }),
                .exportLogs,
                .clearLogs,
            ],
        ]
    }

    // MARK: - UITableViewDataSource

    override func numberOfSections(in tableView: UITableView) -> Int {
        Section.allCases.count
    }

    override func tableView(_ tableView: UITableView, titleForHeaderInSection section: Int) -> String? {
        Section(rawValue: section)?.title
    }

    override func tableView(_ tableView: UITableView, titleForFooterInSection section: Int) -> String? {
        if Section(rawValue: section) == .diagnostics {
            return "运行日志仅保存在本机并自动保留 7 天，默认不记录输入文字；密码与私密输入框在任何模式下均不记录。反馈问题时可导出诊断日志发送给开发者，排查完毕请关闭「详细诊断日志」。"
        }
        return nil
    }

    override func tableView(_ tableView: UITableView, numberOfRowsInSection section: Int) -> Int {
        rowsBySection[section].count
    }

    override func tableView(_ tableView: UITableView, cellForRowAt indexPath: IndexPath) -> UITableViewCell {
        let row = rowsBySection[indexPath.section][indexPath.row]
        switch row {
        case let .picker(title, detail, _, _, _):
            let cell = tableView.dequeueReusableCell(withIdentifier: "valueCell")
                ?? UITableViewCell(style: .value1, reuseIdentifier: "valueCell")
            cell.textLabel?.text = title
            cell.textLabel?.textColor = .label
            cell.detailTextLabel?.text = detail()
            cell.accessoryView = nil
            cell.accessoryType = .disclosureIndicator
            cell.selectionStyle = .default
            return cell
        case let .toggle(title, get, _):
            let cell = tableView.dequeueReusableCell(withIdentifier: "toggleCell")
                ?? UITableViewCell(style: .default, reuseIdentifier: "toggleCell")
            cell.textLabel?.text = title
            cell.textLabel?.textColor = .label
            cell.accessoryType = .none
            cell.selectionStyle = .none
            let sw: UISwitch
            if let existing = cell.accessoryView as? UISwitch {
                sw = existing
            } else {
                let created = UISwitch()
                created.addTarget(self, action: #selector(handleSwitchChanged(_:)), for: .valueChanged)
                cell.accessoryView = created
                sw = created
            }
            sw.isOn = get()
            sw.tag = (indexPath.section << 16) | indexPath.row
            return cell
        case let .action(title, detail, destructive, _):
            let cell = tableView.dequeueReusableCell(withIdentifier: "valueCell")
                ?? UITableViewCell(style: .value1, reuseIdentifier: "valueCell")
            cell.textLabel?.text = title
            cell.textLabel?.textColor = destructive ? .systemRed : .label
            cell.detailTextLabel?.text = detail()
            cell.accessoryView = nil
            cell.accessoryType = destructive ? .none : .disclosureIndicator
            cell.selectionStyle = .default
            return cell
        case .fuzzyRules:
            let cell = tableView.dequeueReusableCell(withIdentifier: "valueCell")
                ?? UITableViewCell(style: .value1, reuseIdentifier: "valueCell")
            cell.textLabel?.text = "模糊音规则"
            cell.textLabel?.textColor = .label
            let count = SharedStore.fuzzyRules.count
            cell.detailTextLabel?.text = count == 0 ? "未开启" : "已开 \(count) 项"
            cell.accessoryView = nil
            cell.accessoryType = .disclosureIndicator
            cell.selectionStyle = .default
            return cell
        case .syncContacts:
            let cell = tableView.dequeueReusableCell(withIdentifier: "valueCell")
                ?? UITableViewCell(style: .value1, reuseIdentifier: "valueCell")
            cell.textLabel?.text = "立即同步系统通讯录"
            cell.textLabel?.textColor = view.tintColor
            let hasCache = SharedStore.loadContactsJson() != nil
            cell.detailTextLabel?.text = hasCache ? "已缓存" : "未同步"
            cell.accessoryView = nil
            cell.accessoryType = .none
            cell.selectionStyle = .default
            return cell
        case .exportLogs:
            let cell = tableView.dequeueReusableCell(withIdentifier: "valueCell")
                ?? UITableViewCell(style: .value1, reuseIdentifier: "valueCell")
            cell.textLabel?.text = "导出诊断日志"
            cell.textLabel?.textColor = view.tintColor
            cell.detailTextLabel?.text = DiagnosticsLog.totalLogSizeText()
            cell.accessoryView = nil
            cell.accessoryType = .none
            cell.selectionStyle = .default
            return cell
        case .clearLogs:
            let cell = tableView.dequeueReusableCell(withIdentifier: "valueCell")
                ?? UITableViewCell(style: .value1, reuseIdentifier: "valueCell")
            cell.textLabel?.text = "清空本地日志"
            cell.textLabel?.textColor = .systemRed
            cell.detailTextLabel?.text = ""
            cell.accessoryView = nil
            cell.accessoryType = .none
            cell.selectionStyle = .default
            return cell
        }
    }

    override func tableView(_ tableView: UITableView, didSelectRowAt indexPath: IndexPath) {
        tableView.deselectRow(at: indexPath, animated: true)
        let row = rowsBySection[indexPath.section][indexPath.row]
        switch row {
        case let .picker(title, _, options, current, apply):
            let picker = OptionPickerViewController(
                title: title,
                options: options,
                selectedKey: current()
            ) { [weak self] chosen in
                apply(chosen)
                self?.notifyChanged()
            }
            navigationController?.pushViewController(picker, animated: true)
        case let .action(_, _, _, handler):
            handler()
        case .fuzzyRules:
            let vc = FuzzyRulesViewController { [weak self] in
                self?.notifyChanged()
            }
            navigationController?.pushViewController(vc, animated: true)
        case .syncContacts:
            SharedStore.contactsEnabled = true
            syncContactsFromStore()
        case .exportLogs:
            exportDiagnosticsReport(sourceCell: tableView.cellForRow(at: indexPath))
        case .clearLogs:
            confirmClearLogs()
        case .toggle:
            break
        }
    }

    private func exportLearningBackup() {
        guard let userDir = SharedStore.userDataDirectory()?.path else {
            presentSimpleAlert(title: "无法导出", message: "未找到共享数据目录。")
            return
        }
        if let h = SharedRustKeyboardStore.shared.activeHandleIfAvailable() {
            qj_mobile_reset(h)
        }
        guard let ptr = userDir.withCString({ qj_host_learning_export_files_json($0) }) else {
            presentSimpleAlert(title: "没有可导出的学习数据", message: "当前目录中尚未生成个人词频、生词本或常用语文件。")
            return
        }
        defer { qj_host_string_free(ptr) }
        let raw = String(cString: ptr)
        guard let data = raw.data(using: .utf8),
              let items = try? JSONSerialization.jsonObject(with: data) as? [[String: String]],
              !items.isEmpty
        else {
            presentSimpleAlert(title: "没有可导出的学习数据", message: "当前目录中尚未生成学习数据文件。")
            return
        }

        let formatter = DateFormatter()
        formatter.dateFormat = "yyyy-MM-dd"
        let folderName = "qingjian-data-\(formatter.string(from: Date()))"
        let stagingDir = FileManager.default.temporaryDirectory.appendingPathComponent(folderName, isDirectory: true)
        try? FileManager.default.removeItem(at: stagingDir)
        do {
            try FileManager.default.createDirectory(at: stagingDir, withIntermediateDirectories: true)
            for item in items {
                guard let name = item["name"], let src = item["path"] else { continue }
                try? FileManager.default.copyItem(
                    at: URL(fileURLWithPath: src),
                    to: stagingDir.appendingPathComponent(name)
                )
            }
        } catch {
            presentSimpleAlert(title: "打包失败", message: error.localizedDescription)
            return
        }

        let coordinator = NSFileCoordinator()
        var coordError: NSError?
        var exportedZip: URL?
        coordinator.coordinate(readingItemAt: stagingDir, options: .forUploading, error: &coordError) { zipURL in
            let dst = FileManager.default.temporaryDirectory.appendingPathComponent("\(folderName).zip")
            try? FileManager.default.removeItem(at: dst)
            if (try? FileManager.default.copyItem(at: zipURL, to: dst)) != nil {
                exportedZip = dst
            }
        }
        try? FileManager.default.removeItem(at: stagingDir)
        guard let zipURL = exportedZip else {
            presentSimpleAlert(title: "打包失败", message: coordError?.localizedDescription ?? "无法生成 ZIP 压缩包")
            return
        }
        let activity = UIActivityViewController(activityItems: [zipURL], applicationActivities: nil)
        activity.popoverPresentationController?.sourceView = view
        present(activity, animated: true)
    }

    private func confirmClearLearning() {
        let sheet = UIAlertController(
            title: "清空学习数据",
            message: "不会影响设置、常用语、剪贴板与词库文件。",
            preferredStyle: .actionSheet
        )
        sheet.addAction(UIAlertAction(title: "仅清空输入习惯（词频 / 个人词 / n-gram）", style: .destructive) { [weak self] _ in
            self?.performClearLearning(habits: true, vocabulary: false)
        })
        sheet.addAction(UIAlertAction(title: "仅清空生词本", style: .destructive) { [weak self] _ in
            self?.performClearLearning(habits: false, vocabulary: true)
        })
        sheet.addAction(UIAlertAction(title: "清空全部学习数据", style: .destructive) { [weak self] _ in
            self?.performClearLearning(habits: true, vocabulary: true)
        })
        sheet.addAction(UIAlertAction(title: "取消", style: .cancel))
        sheet.popoverPresentationController?.sourceView = view
        present(sheet, animated: true)
    }

    private func performClearLearning(habits: Bool, vocabulary: Bool) {
        guard let userDir = SharedStore.userDataDirectory()?.path else { return }
        let removed = SharedRustKeyboardStore.shared.clearLearning {
            userDir.withCString { ptr in
                qj_host_clear_learning(ptr, habits ? 1 : 0, vocabulary ? 1 : 0)
            }
        }
        notifyChanged()
        presentSimpleAlert(title: "已清空", message: "共移除 \(removed) 个学习数据文件。")
    }

    @objc private func handleSwitchChanged(_ sender: UISwitch) {
        let section = sender.tag >> 16
        let rowIdx = sender.tag & 0xFFFF
        guard section < rowsBySection.count, rowIdx < rowsBySection[section].count else { return }
        if case let .toggle(_, _, set) = rowsBySection[section][rowIdx] {
            set(sender.isOn)
            // 开关切换不整表 reload，避免打断 UISwitch 滑动动画
            notifyChanged(reloadTable: false)
        }
    }

    private func syncContactsFromStore() {
        ContactsSyncBridge.requestAndSync { [weak self] result in
            switch result {
            case .denied:
                SharedStore.contactsEnabled = false
                SharedStore.saveContactsJson(nil)
                self?.notifyChanged(reloadTable: true)
                self?.presentSimpleAlert(
                    title: "未获得通讯录权限",
                    message: "请在系统设置中为「青简」开启通讯录访问权限后再同步。"
                )
            case .synced(let count):
                self?.notifyChanged()
                self?.presentSimpleAlert(
                    title: "通讯录同步完成",
                    message: "已写入 \(count) 条联系人到共享容器，键盘扩展将自动生效。"
                )
            }
        }
    }

    private func exportDiagnosticsReport(sourceCell: UITableViewCell?) {
        guard let url = DiagnosticsLog.exportDiagnosticsFile() else {
            presentSimpleAlert(title: "导出失败", message: "未能生成诊断日志文件，请稍后重试。")
            return
        }
        let activity = UIActivityViewController(activityItems: [url], applicationActivities: nil)
        if let pop = activity.popoverPresentationController {
            pop.sourceView = sourceCell ?? view
            pop.sourceRect = sourceCell?.bounds ?? CGRect(x: view.bounds.midX, y: view.bounds.midY, width: 1, height: 1)
        }
        present(activity, animated: true)
    }

    private func confirmClearLogs() {
        let alert = UIAlertController(
            title: "清空本地日志？",
            message: "将删除本机保留的全部运行日志，不影响词库与个人学习数据。",
            preferredStyle: .alert
        )
        alert.addAction(UIAlertAction(title: "取消", style: .cancel))
        alert.addAction(UIAlertAction(title: "清空", style: .destructive) { [weak self] _ in
            DiagnosticsLog.clearLogs()
            self?.tableView.reloadData()
        })
        present(alert, animated: true)
    }

    private func presentSimpleAlert(title: String, message: String) {
        let alert = UIAlertController(title: title, message: message, preferredStyle: .alert)
        alert.addAction(UIAlertAction(title: "知道了", style: .default))
        present(alert, animated: true)
    }
}

private final class OptionPickerViewController: UITableViewController {
    private let options: [(key: String, name: String)]
    private var selectedKey: String
    private let onPick: (String) -> Void

    init(title: String, options: [(key: String, name: String)], selectedKey: String, onPick: @escaping (String) -> Void) {
        self.options = options
        self.selectedKey = selectedKey
        self.onPick = onPick
        super.init(style: .insetGrouped)
        self.title = title
    }

    required init?(coder: NSCoder) {
        fatalError("init(coder:) has not been implemented")
    }

    override func tableView(_ tableView: UITableView, numberOfRowsInSection section: Int) -> Int {
        options.count
    }

    override func tableView(_ tableView: UITableView, cellForRowAt indexPath: IndexPath) -> UITableViewCell {
        let cell = UITableViewCell(style: .default, reuseIdentifier: nil)
        let opt = options[indexPath.row]
        cell.textLabel?.text = opt.name
        cell.accessoryType = (opt.key == selectedKey) ? .checkmark : .none
        return cell
    }

    override func tableView(_ tableView: UITableView, didSelectRowAt indexPath: IndexPath) {
        let opt = options[indexPath.row]
        selectedKey = opt.key
        onPick(opt.key)
        navigationController?.popViewController(animated: true)
    }
}

private final class FuzzyRulesViewController: UITableViewController {
    private var enabledSet: Set<String>
    private let onChanged: () -> Void

    init(onChanged: @escaping () -> Void) {
        self.enabledSet = Set(SharedStore.fuzzyRules)
        self.onChanged = onChanged
        super.init(style: .insetGrouped)
        self.title = "模糊音规则"
    }

    required init?(coder: NSCoder) {
        fatalError("init(coder:) has not been implemented")
    }

    override func tableView(_ tableView: UITableView, numberOfRowsInSection section: Int) -> Int {
        SharedStore.fuzzyRuleOptions.count
    }

    override func tableView(_ tableView: UITableView, cellForRowAt indexPath: IndexPath) -> UITableViewCell {
        let cell = UITableViewCell(style: .default, reuseIdentifier: nil)
        let opt = SharedStore.fuzzyRuleOptions[indexPath.row]
        cell.textLabel?.text = opt.name
        cell.accessoryType = enabledSet.contains(opt.key) ? .checkmark : .none
        return cell
    }

    override func tableView(_ tableView: UITableView, didSelectRowAt indexPath: IndexPath) {
        tableView.deselectRow(at: indexPath, animated: true)
        let key = SharedStore.fuzzyRuleOptions[indexPath.row].key
        if enabledSet.contains(key) {
            enabledSet.remove(key)
        } else {
            enabledSet.insert(key)
        }
        SharedStore.fuzzyRules = SharedStore.fuzzyRuleOptions.map(\.key).filter { enabledSet.contains($0) }
        onChanged()
        tableView.reloadRows(at: [indexPath], with: .automatic)
    }
}
