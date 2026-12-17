import UIKit

/// 局域网剪贴板同步设置与配对页。
final class ClipboardSyncViewController: UITableViewController {
    private enum Section: Int, CaseIterable {
        case control
        case actions
        case peers
        case nearby
    }

    private var snapshot = ClipboardSyncManager.DevicesSnapshot(peers: [], nearby: [])
    private var statusMessage: String?
    private weak var pairingAlert: UIAlertController?
    private var refreshTimer: Timer?

    init() {
        super.init(style: .insetGrouped)
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) {
        fatalError("init(coder:) has not been implemented")
    }

    override func viewDidLoad() {
        super.viewDidLoad()
        title = "局域网剪贴板同步"
        NotificationCenter.default.addObserver(
            self,
            selector: #selector(handleSyncUpdate),
            name: ClipboardSyncManager.didUpdateNotification,
            object: nil
        )
        NotificationCenter.default.addObserver(
            self,
            selector: #selector(handleSyncEvent(_:)),
            name: ClipboardSyncManager.didReceiveEventNotification,
            object: nil
        )
    }

    override func viewWillAppear(_ animated: Bool) {
        super.viewWillAppear(animated)
        ClipboardSyncManager.shared.startIfEnabled()
        ClipboardSyncManager.shared.setWatching(true)
        reloadDevices()
        refreshTimer = Timer.scheduledTimer(withTimeInterval: 2.0, repeats: true) { [weak self] _ in
            self?.reloadDevices()
        }
    }

    override func viewWillDisappear(_ animated: Bool) {
        super.viewWillDisappear(animated)
        refreshTimer?.invalidate()
        refreshTimer = nil
        ClipboardSyncManager.shared.setWatching(false)
    }

    deinit {
        NotificationCenter.default.removeObserver(self)
    }

    @objc private func handleSyncUpdate() {
        reloadDevices()
    }

    @objc private func handleSyncEvent(_ note: Notification) {
        guard let info = note.userInfo, let type = info["type"] as? String else { return }
        switch type {
        case "paired":
            pairingAlert?.dismiss(animated: true)
            let name = (info["name"] as? String) ?? "对方设备"
            statusMessage = "已成功与「\(name)」配对"
        case "pair_failed":
            statusMessage = "配对失败：配对码错误或连接超时"
        case "started":
            statusMessage = "正在同步剪贴板…"
        case "finished":
            statusMessage = "同步完成，最新内容已写入共享剪贴板"
        case "failed":
            statusMessage = "同步连接失败，请确认两台设备在同一局域网"
        default:
            break
        }
        reloadDevices()
    }

    private func reloadDevices() {
        snapshot = ClipboardSyncManager.shared.devices()
        tableView.reloadData()
    }

    override func numberOfSections(in tableView: UITableView) -> Int {
        SharedStore.clipboardSyncEnabled ? Section.allCases.count : 1
    }

    override func tableView(_ tableView: UITableView, numberOfRowsInSection section: Int) -> Int {
        switch Section(rawValue: section)! {
        case .control: return SharedStore.clipboardSyncEnabled ? 2 : 1
        case .actions: return 3
        case .peers: return max(1, snapshot.peers.count)
        case .nearby: return max(1, snapshot.nearby.count)
        }
    }

    override func tableView(_ tableView: UITableView, titleForHeaderInSection section: Int) -> String? {
        switch Section(rawValue: section)! {
        case .control: return "同步服务"
        case .actions: return "配对与同步"
        case .peers: return "已配对设备（点按可解除配对）"
        case .nearby: return "同网段附近设备（点按输入配对码）"
        }
    }

    override func tableView(_ tableView: UITableView, titleForFooterInSection section: Int) -> String? {
        switch Section(rawValue: section)! {
        case .control:
            if let statusMessage {
                return statusMessage
            }
            return "不经过任何服务器，使用 SPAKE2 6 位码配对与 Noise XX 端到端加密，与 Mac / Windows / Linux / Android 青简互通。受 iOS 后台策略限制，同步在宿主 App 前台时实时进行，历史写入 App Group 后系统键盘立即可用。"
        default:
            return nil
        }
    }

    override func tableView(_ tableView: UITableView, cellForRowAt indexPath: IndexPath) -> UITableViewCell {
        let cell = UITableViewCell(style: .subtitle, reuseIdentifier: nil)
        cell.accessoryType = .none
        cell.accessoryView = nil
        cell.textLabel?.textColor = .label
        cell.detailTextLabel?.textColor = .secondaryLabel

        switch Section(rawValue: indexPath.section)! {
        case .control:
            if indexPath.row == 0 {
                cell.textLabel?.text = "开启局域网剪贴板同步"
                cell.detailTextLabel?.text = ClipboardSyncManager.shared.isRunning
                    ? "监听端口 \(ClipboardSyncManager.shared.ownPort)"
                    : "已关闭"
                cell.selectionStyle = .none
                let sw = UISwitch()
                sw.isOn = SharedStore.clipboardSyncEnabled
                sw.addTarget(self, action: #selector(toggleSync(_:)), for: .valueChanged)
                cell.accessoryView = sw
            } else {
                cell.textLabel?.text = "本机名称"
                cell.detailTextLabel?.text = ClipboardSyncManager.shared.effectiveDeviceName()
                cell.accessoryType = .disclosureIndicator
            }
        case .actions:
            switch indexPath.row {
            case 0:
                cell.textLabel?.text = "显示 6 位配对码"
                cell.detailTextLabel?.text = "在另一台青简设备上输入本机配对码"
                cell.textLabel?.textColor = .systemBlue
            case 1:
                cell.textLabel?.text = "手动输入地址与配对码"
                cell.detailTextLabel?.text = "访客 Wi-Fi 屏蔽组播时可直接填写 IP:端口"
                cell.textLabel?.textColor = .systemBlue
            default:
                cell.textLabel?.text = "同步当前系统剪贴板"
                cell.detailTextLabel?.text = "读取本机剪贴板并推送给已配对设备"
                cell.textLabel?.textColor = .systemBlue
            }
        case .peers:
            if snapshot.peers.isEmpty {
                cell.textLabel?.text = "暂无已配对设备"
                cell.textLabel?.textColor = .secondaryLabel
                cell.selectionStyle = .none
            } else {
                let peer = snapshot.peers[indexPath.row]
                cell.textLabel?.text = peer.name
                let statusText: String
                switch peer.status {
                case "connected": statusText = "已连接"
                case "connecting": statusText = "连接中…"
                default: statusText = "未在线"
                }
                cell.detailTextLabel?.text = "\(statusText) · \(peer.id.prefix(8))"
            }
        case .nearby:
            if snapshot.nearby.isEmpty {
                cell.textLabel?.text = "正在扫描局域网中的青简设备…"
                cell.textLabel?.textColor = .secondaryLabel
                cell.selectionStyle = .none
            } else {
                let dev = snapshot.nearby[indexPath.row]
                cell.textLabel?.text = dev.name
                cell.detailTextLabel?.text = "\(dev.model) · \(dev.address)"
                cell.accessoryType = .disclosureIndicator
            }
        }
        return cell
    }

    @objc private func toggleSync(_ sender: UISwitch) {
        SharedStore.clipboardSyncEnabled = sender.isOn
        if sender.isOn {
            let ok = ClipboardSyncManager.shared.start()
            statusMessage = ok ? "同步服务已启动" : "同步服务启动失败"
            ClipboardSyncManager.shared.setWatching(true)
        } else {
            ClipboardSyncManager.shared.stop()
            statusMessage = nil
        }
        reloadDevices()
    }

    override func tableView(_ tableView: UITableView, didSelectRowAt indexPath: IndexPath) {
        tableView.deselectRow(at: indexPath, animated: true)
        switch Section(rawValue: indexPath.section)! {
        case .control:
            if indexPath.row == 1 {
                editDeviceName()
            }
        case .actions:
            switch indexPath.row {
            case 0: showPairingCode()
            case 1: promptJoin(defaultAddress: "")
            default: pullSystemClipboardAndNotify()
            }
        case .peers:
            guard indexPath.row < snapshot.peers.count else { return }
            let peer = snapshot.peers[indexPath.row]
            let alert = UIAlertController(
                title: "解除与「\(peer.name)」配对？",
                message: "解除后两台设备将不再同步剪贴板。",
                preferredStyle: .alert
            )
            alert.addAction(UIAlertAction(title: "取消", style: .cancel))
            alert.addAction(UIAlertAction(title: "解除配对", style: .destructive) { _ in
                ClipboardSyncManager.shared.unpair(deviceId: peer.id)
                self.reloadDevices()
            })
            present(alert, animated: true)
        case .nearby:
            guard indexPath.row < snapshot.nearby.count else { return }
            let dev = snapshot.nearby[indexPath.row]
            promptJoin(defaultAddress: dev.address, deviceName: dev.name)
        }
    }

    private func editDeviceName() {
        let alert = UIAlertController(title: "本机名称", message: "局域网中向其他设备显示的名称", preferredStyle: .alert)
        alert.addTextField { field in
            field.text = ClipboardSyncManager.shared.effectiveDeviceName()
            field.clearButtonMode = .whileEditing
        }
        alert.addAction(UIAlertAction(title: "取消", style: .cancel))
        alert.addAction(UIAlertAction(title: "确定", style: .default) { _ in
            SharedStore.clipboardSyncDeviceName = alert.textFields?.first?.text ?? ""
            if SharedStore.clipboardSyncEnabled {
                _ = ClipboardSyncManager.shared.start()
                ClipboardSyncManager.shared.setWatching(true)
            }
            self.reloadDevices()
        })
        present(alert, animated: true)
    }

    private func showPairingCode() {
        guard let code = ClipboardSyncManager.shared.beginPairing() else {
            statusMessage = "请先开启局域网剪贴板同步"
            tableView.reloadData()
            return
        }
        let formatted = code.count == 6 ? "\(code.prefix(3)) \(code.suffix(3))" : code
        let alert = UIAlertController(
            title: "配对码：\(formatted)",
            message: "请在另一台青简设备上选择本机并输入此 6 位配对码（端口 \(ClipboardSyncManager.shared.ownPort)）。",
            preferredStyle: .alert
        )
        alert.addAction(UIAlertAction(title: "取消配对", style: .cancel) { _ in
            ClipboardSyncManager.shared.cancelPairing()
        })
        pairingAlert = alert
        present(alert, animated: true)
    }

    private func promptJoin(defaultAddress: String, deviceName: String? = nil) {
        let title = deviceName.map { "配对「\($0)」" } ?? "手动连接设备"
        let alert = UIAlertController(title: title, message: "输入对方的地址与 6 位配对码", preferredStyle: .alert)
        alert.addTextField { field in
            field.placeholder = "例如 192.168.1.10:54321"
            field.text = defaultAddress
            field.keyboardType = .URL
        }
        alert.addTextField { field in
            field.placeholder = "6 位数字配对码"
            field.keyboardType = .numberPad
        }
        alert.addAction(UIAlertAction(title: "取消", style: .cancel))
        alert.addAction(UIAlertAction(title: "开始配对", style: .default) { _ in
            let addr = alert.textFields?[0].text?.trimmingCharacters(in: .whitespacesAndNewlines) ?? ""
            let code = (alert.textFields?[1].text ?? "").replacingOccurrences(of: " ", with: "")
            let ok = ClipboardSyncManager.shared.join(address: addr, code: code)
            self.statusMessage = ok ? "正在握手配对…" : "地址格式不正确（需为 IP:端口）"
            self.tableView.reloadData()
        })
        present(alert, animated: true)
    }

    private func pullSystemClipboardAndNotify() {
        if let text = UIPasteboard.general.string, !text.isEmpty,
           let handle = SharedRustKeyboardStore.shared.activeHandleIfAvailable() {
            text.withCString { _ = qj_mobile_record_clipboard(handle, $0) }
            ClipboardSyncManager.shared.notifyLocalChanged()
            statusMessage = "已写入共享历史并通知同步"
        } else if let text = UIPasteboard.general.string, !text.isEmpty {
            ClipboardSyncManager.shared.notifyLocalChanged()
            statusMessage = "已触发同步（当前剪贴板 \(text.count) 字）"
        } else {
            ClipboardSyncManager.shared.notifyLocalChanged()
            statusMessage = "已通知局域网设备拉取同步"
        }
        tableView.reloadData()
    }
}
