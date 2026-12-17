import UIKit

/// 语音识别设置页（支持免配置系统语音识别 + 火山引擎豆包流式，与 Android `VoiceSettingsActivity` 对齐）。
final class VoiceSettingsViewController: UITableViewController {
    private enum Section: Int, CaseIterable {
        case provider
        case volcengine
    }

    private var testing = false
    private var testStatus: String?

    init() {
        super.init(style: .insetGrouped)
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) {
        fatalError("init(coder:) has not been implemented")
    }

    override func viewDidLoad() {
        super.viewDidLoad()
        title = "语音识别"
    }

    override func numberOfSections(in tableView: UITableView) -> Int {
        SharedStore.voiceProvider == "volcengine" ? 2 : 1
    }

    override func tableView(_ tableView: UITableView, numberOfRowsInSection section: Int) -> Int {
        switch Section(rawValue: section)! {
        case .provider: return SharedStore.voiceProviderOptions.count
        case .volcengine: return 3
        }
    }

    override func tableView(_ tableView: UITableView, titleForHeaderInSection section: Int) -> String? {
        switch Section(rawValue: section)! {
        case .provider: return "识别服务"
        case .volcengine: return "火山引擎豆包配置"
        }
    }

    override func tableView(_ tableView: UITableView, titleForFooterInSection section: Int) -> String? {
        switch Section(rawValue: section)! {
        case .provider:
            return "系统语音识别无需 API Key 即可开箱使用；如需更强的中文标点与方言识别可切换火山引擎豆包流式。"
        case .volcengine:
            return testStatus ?? "密钥加密存于 iOS Keychain 共享组，不写日志。"
        }
    }

    override func tableView(_ tableView: UITableView, cellForRowAt indexPath: IndexPath) -> UITableViewCell {
        let cell = UITableViewCell(style: .value1, reuseIdentifier: nil)
        cell.textLabel?.textColor = .label
        cell.detailTextLabel?.textColor = .secondaryLabel
        switch Section(rawValue: indexPath.section)! {
        case .provider:
            let item = SharedStore.voiceProviderOptions[indexPath.row]
            cell.textLabel?.text = item.label
            cell.accessoryType = (SharedStore.voiceProvider == item.id) ? .checkmark : .none
        case .volcengine:
            switch indexPath.row {
            case 0:
                cell.textLabel?.text = "计费资源"
                let label = SharedStore.voiceResourceOptions.first(where: { $0.id == SharedStore.voiceResourceId })?.label ?? SharedStore.voiceResourceId
                cell.detailTextLabel?.text = label
                cell.accessoryType = .disclosureIndicator
            case 1:
                cell.textLabel?.text = "API Key"
                cell.detailTextLabel?.text = SecretStore.maskedPreview(SecretStore.voiceApiKey)
                cell.accessoryType = .disclosureIndicator
            default:
                cell.textLabel?.text = testing ? "正在测试连接…" : "测试连接"
                cell.textLabel?.textColor = testing ? .secondaryLabel : .systemBlue
                cell.selectionStyle = testing ? .none : .default
            }
        }
        return cell
    }

    override func tableView(_ tableView: UITableView, didSelectRowAt indexPath: IndexPath) {
        tableView.deselectRow(at: indexPath, animated: true)
        switch Section(rawValue: indexPath.section)! {
        case .provider:
            SharedStore.voiceProvider = SharedStore.voiceProviderOptions[indexPath.row].id
            tableView.reloadData()
        case .volcengine:
            switch indexPath.row {
            case 0:
                let sheet = UIAlertController(title: "选择火山引擎计费资源", message: nil, preferredStyle: .actionSheet)
                for opt in SharedStore.voiceResourceOptions {
                    sheet.addAction(UIAlertAction(title: opt.label, style: .default) { _ in
                        SharedStore.voiceResourceId = opt.id
                        self.tableView.reloadData()
                    })
                }
                sheet.addAction(UIAlertAction(title: "取消", style: .cancel))
                sheet.popoverPresentationController?.sourceView = view
                present(sheet, animated: true)
            case 1:
                let alert = UIAlertController(
                    title: "火山引擎 API Key",
                    message: "留空并确定可清除当前密钥",
                    preferredStyle: .alert
                )
                alert.addTextField { field in
                    field.isSecureTextEntry = true
                    field.placeholder = SecretStore.hasVoiceApiKey ? "已设置，输入新密钥覆盖" : "填写 API Key"
                }
                alert.addAction(UIAlertAction(title: "取消", style: .cancel))
                alert.addAction(UIAlertAction(title: "确定", style: .default) { _ in
                    SecretStore.voiceApiKey = alert.textFields?.first?.text ?? ""
                    self.tableView.reloadData()
                })
                present(alert, animated: true)
            default:
                guard !testing else { return }
                testing = true
                testStatus = "正在发送静音测试包验证连通性…"
                tableView.reloadSections(IndexSet(integer: Section.volcengine.rawValue), with: .none)
                VoiceInputManager.testVolcengineConnection { [weak self] ok, msg in
                    guard let self else { return }
                    self.testing = false
                    self.testStatus = ok ? "测试成功：\(msg)" : "测试失败：\(msg)"
                    self.tableView.reloadSections(IndexSet(integer: Section.volcengine.rawValue), with: .none)
                }
            }
        }
    }
}
