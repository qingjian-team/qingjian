import UIKit

/// 云端大模型设置页（OpenAI 兼容接口：供快捷翻译、云联想与释义兜底共用；密钥存入 App Group Keychain）。
final class CloudSettingsViewController: UITableViewController {
    private enum Section: Int, CaseIterable {
        case endpoint
        case features
    }

    private var testing = false
    private var testStatusText: String?

    init() {
        super.init(style: .insetGrouped)
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) {
        fatalError("init(coder:) has not been implemented")
    }

    override func viewDidLoad() {
        super.viewDidLoad()
        title = "云端大模型"
        tableView.register(UITableViewCell.self, forCellReuseIdentifier: "cell")
    }

    override func numberOfSections(in tableView: UITableView) -> Int {
        Section.allCases.count
    }

    override func tableView(_ tableView: UITableView, numberOfRowsInSection section: Int) -> Int {
        switch Section(rawValue: section)! {
        case .endpoint: return 4
        case .features: return 3
        }
    }

    override func tableView(_ tableView: UITableView, titleForHeaderInSection section: Int) -> String? {
        switch Section(rawValue: section)! {
        case .endpoint: return "OpenAI 兼容接口"
        case .features: return "功能开关"
        }
    }

    override func tableView(_ tableView: UITableView, titleForFooterInSection section: Int) -> String? {
        switch Section(rawValue: section)! {
        case .endpoint:
            if let status = testStatusText {
                return status
            }
            return "密钥加密存于 iOS Keychain 共享组，不写日志、不进云备份。配置后即可使用键盘内联快捷翻译。"
        case .features:
            return "关闭「云联想」时，平时打字绝不向外发送拼音或上下文，仅在主动使用快捷翻译或释义兜底时联网。键盘扩展联网需在系统设置开启「允许完全访问」。"
        }
    }

    override func tableView(_ tableView: UITableView, cellForRowAt indexPath: IndexPath) -> UITableViewCell {
        let cell = UITableViewCell(style: .value1, reuseIdentifier: nil)
        cell.accessoryView = nil
        cell.accessoryType = .none
        cell.textLabel?.textColor = .label
        cell.detailTextLabel?.textColor = .secondaryLabel

        switch Section(rawValue: indexPath.section)! {
        case .endpoint:
            switch indexPath.row {
            case 0:
                cell.textLabel?.text = "接口地址"
                cell.detailTextLabel?.text = SharedStore.cloudBaseUrl
                cell.accessoryType = .disclosureIndicator
            case 1:
                cell.textLabel?.text = "模型名"
                cell.detailTextLabel?.text = SharedStore.cloudModel
                cell.accessoryType = .disclosureIndicator
            case 2:
                cell.textLabel?.text = "API Key"
                cell.detailTextLabel?.text = SecretStore.maskedPreview(SecretStore.cloudApiKey)
                cell.accessoryType = .disclosureIndicator
            default:
                cell.textLabel?.text = testing ? "正在测试连接…" : "测试连接"
                cell.textLabel?.textColor = testing ? .secondaryLabel : .systemBlue
                cell.selectionStyle = testing ? .none : .default
            }
        case .features:
            switch indexPath.row {
            case 0:
                configureSwitchCell(cell, title: "云联想与整句补全", isOn: SharedStore.cloudPredict, tag: 1)
            case 1:
                configureSwitchCell(cell, title: "仅在 Wi-Fi 下启用云联想", isOn: SharedStore.cloudWifiOnly, tag: 2)
            default:
                configureSwitchCell(cell, title: "云端释义兜底", isOn: SharedStore.glossFill, tag: 3)
            }
        }
        return cell
    }

    private func configureSwitchCell(_ cell: UITableViewCell, title: String, isOn: Bool, tag: Int) {
        cell.textLabel?.text = title
        cell.selectionStyle = .none
        let sw = UISwitch()
        sw.isOn = isOn
        sw.tag = tag
        sw.addTarget(self, action: #selector(switchChanged(_:)), for: .valueChanged)
        cell.accessoryView = sw
    }

    @objc private func switchChanged(_ sender: UISwitch) {
        switch sender.tag {
        case 1: SharedStore.cloudPredict = sender.isOn
        case 2: SharedStore.cloudWifiOnly = sender.isOn
        case 3: SharedStore.glossFill = sender.isOn
        default: break
        }
    }

    override func tableView(_ tableView: UITableView, didSelectRowAt indexPath: IndexPath) {
        tableView.deselectRow(at: indexPath, animated: true)
        guard Section(rawValue: indexPath.section) == .endpoint else { return }
        switch indexPath.row {
        case 0:
            promptText(
                title: "接口地址",
                message: "OpenAI 兼容接口地址（默认 https://api.deepseek.com）",
                current: SharedStore.cloudBaseUrl,
                placeholder: "https://api.deepseek.com",
                isSecure: false
            ) { value in
                SharedStore.cloudBaseUrl = value.isEmpty ? "https://api.deepseek.com" : value
                self.tableView.reloadData()
            }
        case 1:
            promptText(
                title: "模型名",
                message: "例如 deepseek-flash、deepseek-chat、gpt-4o-mini",
                current: SharedStore.cloudModel,
                placeholder: "deepseek-flash",
                isSecure: false
            ) { value in
                SharedStore.cloudModel = value.isEmpty ? "deepseek-flash" : value
                self.tableView.reloadData()
            }
        case 2:
            promptText(
                title: "API Key",
                message: "留空并确定可清除当前密钥",
                current: "",
                placeholder: SecretStore.hasCloudApiKey ? "已设置，输入新密钥覆盖" : "sk-...",
                isSecure: true
            ) { value in
                SecretStore.cloudApiKey = value
                self.tableView.reloadData()
            }
        default:
            runConnectionTest()
        }
    }

    private func promptText(
        title: String,
        message: String,
        current: String,
        placeholder: String,
        isSecure: Bool,
        onSave: @escaping (String) -> Void
    ) {
        let alert = UIAlertController(title: title, message: message, preferredStyle: .alert)
        alert.addTextField { field in
            field.text = current
            field.placeholder = placeholder
            field.isSecureTextEntry = isSecure
            field.autocorrectionType = .no
            field.autocapitalizationType = .none
            field.clearButtonMode = .whileEditing
        }
        alert.addAction(UIAlertAction(title: "取消", style: .cancel))
        alert.addAction(UIAlertAction(title: "确定", style: .default) { _ in
            onSave(alert.textFields?.first?.text ?? "")
        })
        present(alert, animated: true)
    }

    private func runConnectionTest() {
        guard !testing else { return }
        testing = true
        testStatusText = "正在测试连接…"
        tableView.reloadSections(IndexSet(integer: Section.endpoint.rawValue), with: .none)

        CloudService.shared.testConnection(config: CloudService.currentConfig()) { [weak self] result in
            guard let self else { return }
            self.testing = false
            switch result {
            case .success(let message):
                self.testStatusText = "测试成功：\(message)"
            case .failure(let error):
                self.testStatusText = "测试失败：\(error.localizedDescription)"
            }
            self.tableView.reloadSections(IndexSet(integer: Section.endpoint.rawValue), with: .none)
        }
    }
}
