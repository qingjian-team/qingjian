import UIKit
import UniformTypeIdentifiers

/// 词库与释义表管理页（随包领域词库、本地导入 `.qj/.tsv/.dict.yaml`、在线词库与释义下载中心）。
final class DictionariesViewController: UITableViewController, UIDocumentPickerDelegate {
    private enum Section: Int, CaseIterable {
        case domains
        case mine
        case downloads
    }

    private struct DictEntry: Decodable {
        let id: String
        let name: String
        let license: String
        let entries: Int
        let downloaded: Bool
    }

    private struct DictPage: Decodable {
        let domains: [DictEntry]
        let imported: [DictEntry]
        let message: String
    }

    private struct DownloadItem: Decodable {
        let id: String
        let name: String
        let glossary: Bool
        let language: String
        let description: String
        let author: String
        let license: String
        let bytes: UInt64
        let state: String
        let done: UInt64
        let total: UInt64
        let error: String
    }

    private struct DownloadPage: Decodable {
        let status: String
        let error: String
        let items: [DownloadItem]
        let installed: [String]
        let busy: Bool
    }

    private var dictPage = DictPage(domains: [], imported: [], message: "")
    private var downloadPage = DownloadPage(status: "idle", error: "", items: [], installed: [], busy: false)
    private var pollTimer: Timer?
    private var statusMessage: String?

    init() {
        super.init(style: .insetGrouped)
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) {
        fatalError("init(coder:) has not been implemented")
    }

    override func viewDidLoad() {
        super.viewDidLoad()
        title = "词库与释义表"
        navigationItem.rightBarButtonItem = UIBarButtonItem(
            title: "导入词库",
            style: .plain,
            target: self,
            action: #selector(pickDictionaryFile)
        )
    }

    override func viewWillAppear(_ animated: Bool) {
        super.viewWillAppear(animated)
        reloadLocalDictionaries(requestJSON: "{}")
        requestDownloads(requestJSON: "{\"fetch\":true}")
    }

    override func viewWillDisappear(_ animated: Bool) {
        super.viewWillDisappear(animated)
        pollTimer?.invalidate()
        pollTimer = nil
    }

    private func reloadLocalDictionaries(requestJSON: String) {
        guard let dataDir = SharedStore.bundledDataDirectory()?.path,
              let userDir = SharedStore.userDataDirectory()?.path
        else { return }
        let ptr: UnsafeMutablePointer<CChar>? = dataDir.withCString { dPtr in
            userDir.withCString { uPtr in
                requestJSON.withCString { rPtr in
                    qj_host_dictionaries_json(dPtr, uPtr, rPtr)
                }
            }
        }
        guard let ptr else { return }
        defer { qj_host_string_free(ptr) }
        let raw = String(cString: ptr)
        if let data = raw.data(using: .utf8),
           let decoded = try? JSONDecoder().decode(DictPage.self, from: data) {
            dictPage = decoded
            if !decoded.message.isEmpty {
                statusMessage = decoded.message
            }
        }
        tableView.reloadData()
    }

    private func requestDownloads(requestJSON: String) {
        guard let userDir = SharedStore.userDataDirectory()?.path else { return }
        let ptr: UnsafeMutablePointer<CChar>? = userDir.withCString { uPtr in
            requestJSON.withCString { rPtr in
                qj_host_downloads_json(uPtr, rPtr)
            }
        }
        guard let ptr else { return }
        defer { qj_host_string_free(ptr) }
        let raw = String(cString: ptr)
        if let data = raw.data(using: .utf8),
           let decoded = try? JSONDecoder().decode(DownloadPage.self, from: data) {
            downloadPage = decoded
            if !decoded.installed.isEmpty {
                statusMessage = "已安装 \(decoded.installed.count) 个词库/释义表，返回键盘后自动生效"
                reloadLocalDictionaries(requestJSON: "{}")
            }
            updatePollTimer(busy: decoded.busy)
        }
        tableView.reloadData()
    }

    private func updatePollTimer(busy: Bool) {
        if busy {
            if pollTimer == nil {
                pollTimer = Timer.scheduledTimer(withTimeInterval: 0.35, repeats: true) { [weak self] _ in
                    self?.requestDownloads(requestJSON: "{}")
                }
            }
        } else {
            pollTimer?.invalidate()
            pollTimer = nil
        }
    }

    @objc private func pickDictionaryFile() {
        let picker = UIDocumentPickerViewController(forOpeningContentTypes: [.data, .plainText, .item])
        picker.allowsMultipleSelection = false
        picker.delegate = self
        present(picker, animated: true)
    }

    func documentPicker(_ controller: UIDocumentPickerViewController, didPickDocumentsAt urls: [URL]) {
        guard let url = urls.first else { return }
        let secured = url.startAccessingSecurityScopedResource()
        defer {
            if secured { url.stopAccessingSecurityScopedResource() }
        }
        let tempURL = FileManager.default.temporaryDirectory.appendingPathComponent(url.lastPathComponent)
        try? FileManager.default.removeItem(at: tempURL)
        do {
            try FileManager.default.copyItem(at: url, to: tempURL)
        } catch {
            statusMessage = "读取文件失败：\(error.localizedDescription)"
            tableView.reloadData()
            return
        }
        defer { try? FileManager.default.removeItem(at: tempURL) }
        if let data = try? JSONSerialization.data(withJSONObject: ["import": tempURL.path]),
           let json = String(data: data, encoding: .utf8) {
            reloadLocalDictionaries(requestJSON: json)
        }
    }

    override func numberOfSections(in tableView: UITableView) -> Int {
        Section.allCases.count
    }

    override func tableView(_ tableView: UITableView, numberOfRowsInSection section: Int) -> Int {
        switch Section(rawValue: section)! {
        case .domains: return max(1, dictPage.domains.count)
        case .mine: return max(1, dictPage.imported.count)
        case .downloads: return max(1, downloadPage.items.count)
        }
    }

    override func tableView(_ tableView: UITableView, titleForHeaderInSection section: Int) -> String? {
        switch Section(rawValue: section)! {
        case .domains: return "随包领域词库"
        case .mine: return "我的词库（左滑可删除）"
        case .downloads: return "在线词库与释义表"
        }
    }

    override func tableView(_ tableView: UITableView, titleForFooterInSection section: Int) -> String? {
        switch Section(rawValue: section)! {
        case .domains:
            return statusMessage
        case .mine:
            return "支持导入青简 `.qj`、`.tsv`、Rime `.dict.yaml` 或纯词表文件（无读音时自动按随包词库派生拼音）。"
        case .downloads:
            if downloadPage.status == "failed" {
                return "清单拉取失败（\(downloadPage.error)），点按可重试。"
            }
            return nil
        }
    }

    override func tableView(_ tableView: UITableView, cellForRowAt indexPath: IndexPath) -> UITableViewCell {
        let cell = UITableViewCell(style: .subtitle, reuseIdentifier: nil)
        cell.accessoryView = nil
        cell.accessoryType = .none
        cell.textLabel?.textColor = .label
        cell.detailTextLabel?.textColor = .secondaryLabel
        cell.selectionStyle = .default

        switch Section(rawValue: indexPath.section)! {
        case .domains:
            if dictPage.domains.isEmpty {
                cell.textLabel?.text = "未随包额外领域词库"
                cell.textLabel?.textColor = .secondaryLabel
                cell.selectionStyle = .none
            } else {
                let entry = dictPage.domains[indexPath.row]
                cell.textLabel?.text = entry.name
                cell.detailTextLabel?.text = "\(entry.entries) 条"
                cell.selectionStyle = .none
                let sw = UISwitch()
                sw.isOn = SharedStore.enabledDomains.contains(entry.id)
                sw.tag = indexPath.row
                sw.addTarget(self, action: #selector(toggleDomain(_:)), for: .valueChanged)
                cell.accessoryView = sw
            }
        case .mine:
            if dictPage.imported.isEmpty {
                cell.textLabel?.text = "暂无导入或下载的词库"
                cell.textLabel?.textColor = .secondaryLabel
                cell.selectionStyle = .none
            } else {
                let entry = dictPage.imported[indexPath.row]
                cell.textLabel?.text = entry.name
                let tag = entry.downloaded ? "在线下载" : "本地导入"
                cell.detailTextLabel?.text = "\(entry.entries) 条 · \(tag)"
                cell.selectionStyle = .none
                let sw = UISwitch()
                sw.isOn = !SharedStore.disabledDictionaries.contains(entry.id)
                sw.tag = indexPath.row
                sw.addTarget(self, action: #selector(toggleUserDict(_:)), for: .valueChanged)
                cell.accessoryView = sw
            }
        case .downloads:
            if downloadPage.items.isEmpty {
                switch downloadPage.status {
                case "loading":
                    cell.textLabel?.text = "正在拉取在线词库与释义清单…"
                    cell.selectionStyle = .none
                case "failed":
                    cell.textLabel?.text = "清单加载失败，点击重试"
                    cell.textLabel?.textColor = .systemBlue
                default:
                    cell.textLabel?.text = "暂无可下载项，点击刷新"
                    cell.textLabel?.textColor = .systemBlue
                }
            } else {
                let item = downloadPage.items[indexPath.row]
                let kindTag = item.glossary ? "释义表" : "词库"
                let sizeMB = String(format: "%.1f MB", Double(item.bytes) / 1_048_576.0)
                cell.textLabel?.text = "\(item.name)（\(kindTag)）"
                cell.detailTextLabel?.text = "\(item.description.isEmpty ? item.author : item.description) · \(sizeMB) · \(stateLabel(item))"
            }
        }
        return cell
    }

    private func stateLabel(_ item: DownloadItem) -> String {
        switch item.state {
        case "available": return "点击下载"
        case "queued": return "排队中（点按取消）"
        case "downloading":
            let pct = item.total > 0 ? Int(Double(item.done) / Double(item.total) * 100.0) : 0
            return "下载中 \(pct)%（点按取消）"
        case "installing": return "校验安装中…"
        case "installed": return "已安装（点按删除）"
        case "update": return "有新版本（点按更新）"
        case "failed": return "失败(\(item.error))，点按重试"
        case "needs_app": return "需升级青简版本"
        default: return item.state
        }
    }

    @objc private func toggleDomain(_ sender: UISwitch) {
        guard sender.tag < dictPage.domains.count else { return }
        let id = dictPage.domains[sender.tag].id
        var list = SharedStore.enabledDomains
        if sender.isOn {
            if !list.contains(id) { list.append(id) }
        } else {
            list.removeAll { $0 == id }
        }
        SharedStore.enabledDomains = list
    }

    @objc private func toggleUserDict(_ sender: UISwitch) {
        guard sender.tag < dictPage.imported.count else { return }
        let id = dictPage.imported[sender.tag].id
        var disabled = SharedStore.disabledDictionaries
        if sender.isOn {
            disabled.removeAll { $0 == id }
        } else if !disabled.contains(id) {
            disabled.append(id)
        }
        SharedStore.disabledDictionaries = disabled
    }

    override func tableView(_ tableView: UITableView, canEditRowAt indexPath: IndexPath) -> Bool {
        Section(rawValue: indexPath.section) == .mine && !dictPage.imported.isEmpty
    }

    override func tableView(
        _ tableView: UITableView,
        commit editingStyle: UITableViewCell.EditingStyle,
        forRowAt indexPath: IndexPath
    ) {
        guard editingStyle == .delete,
              Section(rawValue: indexPath.section) == .mine,
              indexPath.row < dictPage.imported.count
        else { return }
        let id = dictPage.imported[indexPath.row].id
        if let data = try? JSONSerialization.data(withJSONObject: ["remove": id]),
           let json = String(data: data, encoding: .utf8) {
            reloadLocalDictionaries(requestJSON: json)
        }
    }

    override func tableView(_ tableView: UITableView, didSelectRowAt indexPath: IndexPath) {
        tableView.deselectRow(at: indexPath, animated: true)
        guard Section(rawValue: indexPath.section) == .downloads else { return }
        if downloadPage.items.isEmpty {
            requestDownloads(requestJSON: "{\"fetch\":true}")
            return
        }
        let item = downloadPage.items[indexPath.row]
        let payload: [String: Any]
        switch item.state {
        case "available", "update", "failed":
            payload = ["download": item.id]
        case "queued", "downloading":
            payload = ["cancel": item.id]
        case "installed":
            payload = ["remove": item.id]
        default:
            return
        }
        if let data = try? JSONSerialization.data(withJSONObject: payload),
           let json = String(data: data, encoding: .utf8) {
            requestDownloads(requestJSON: json)
            if item.state == "installed" {
                reloadLocalDictionaries(requestJSON: "{}")
            }
        }
    }
}
