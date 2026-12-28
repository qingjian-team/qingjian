import Combine
import Contacts
import SwiftUI
import UniformTypeIdentifiers

/// 「词库」管理页。
struct DictionariesSwiftUIView: View {
    @EnvironmentObject private var store: AppStore

    private struct DictEntry: Decodable, Identifiable {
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

    private struct DownloadItem: Decodable, Identifiable {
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
        var contribute_url: String? = nil
    }

    @State private var dictPage = DictPage(domains: [], imported: [], message: "")
    @State private var downloadPage = DownloadPage(status: "idle", error: "", items: [], installed: [], busy: false)
    @State private var showingImporter = false
    @State private var statusMessage: String?
    @State private var contactsStatus: String?

    private let pollTimer = Timer.publish(every: 0.35, on: .main, in: .common).autoconnect()

    private var downloadableDicts: [DownloadItem] {
        downloadPage.items.filter { !$0.glossary }
    }

    private var downloadableGlossaries: [DownloadItem] {
        downloadPage.items.filter { $0.glossary }
    }

    var body: some View {
        let _ = store.revision
        Form {
            if let msg = statusMessage, !msg.isEmpty {
                Section {
                    Text(msg)
                        .font(.subheadline)
                        .foregroundStyle(AppTheme.brand)
                }
            }

            Section("领域词库") {
                if dictPage.domains.isEmpty {
                    Text("随包未附带额外领域词库")
                        .foregroundStyle(AppTheme.secondaryText)
                } else {
                    ForEach(dictPage.domains) { entry in
                        Toggle(isOn: Binding(
                            get: { SharedStore.enabledDomains.contains(entry.id) },
                            set: { on in
                                var list = SharedStore.enabledDomains
                                if on {
                                    if !list.contains(entry.id) { list.append(entry.id) }
                                } else {
                                    list.removeAll { $0 == entry.id }
                                }
                                SharedStore.enabledDomains = list
                                store.notifyChanged()
                            }
                        )) {
                            VStack(alignment: .leading, spacing: 2) {
                                Text(entry.name)
                                Text("\(entry.entries) 条")
                                    .font(.caption)
                                    .foregroundStyle(AppTheme.secondaryText)
                            }
                        }
                    }
                }
            }

            Section {
                ForEach(dictPage.imported) { entry in
                    HStack {
                        VStack(alignment: .leading, spacing: 2) {
                            Text(entry.name)
                            Text("\(entry.entries) 条 · \(entry.downloaded ? "在线下载" : "本地导入")\(entry.license.isEmpty ? "" : " · \(entry.license)")")
                                .font(.caption)
                                .foregroundStyle(AppTheme.secondaryText)
                        }
                        Spacer()
                        Toggle("", isOn: Binding(
                            get: { !SharedStore.disabledDictionaries.contains(entry.id) },
                            set: { on in
                                var disabled = SharedStore.disabledDictionaries
                                if on {
                                    disabled.removeAll { $0 == entry.id }
                                } else if !disabled.contains(entry.id) {
                                    disabled.append(entry.id)
                                }
                                SharedStore.disabledDictionaries = disabled
                                store.notifyChanged()
                            }
                        ))
                        .labelsHidden()
                    }
                    .swipeActions(edge: .trailing) {
                        Button("删除", role: .destructive) {
                            removeLocalDict(id: entry.id)
                        }
                    }
                }

                Button {
                    showingImporter = true
                } label: {
                    Label("导入本地词库（.qj / .tsv / .dict.yaml）", systemImage: "square.and.arrow.down")
                }
            } header: {
                Text("我的词库")
            } footer: {
                Text("支持青简 TSV、Rime .dict.yaml、.qj 或纯词表（无读音时自动按随包词库派生拼音），左滑可删除。")
            }

            downloadSection(title: "可下载的词库", items: downloadableDicts, emptyHint: "暂无可下载的附加词库")
            if let url = downloadPage.contribute_url.flatMap(URL.init(string:)) {
                Section {
                    Link("贡献词条", destination: url)
                }
            }
            downloadSection(title: "可下载的释义表", items: downloadableGlossaries, emptyHint: "暂无可下载的释义表")

            Section {
                Toggle("通讯录里的名字", isOn: Binding(
                    get: { SharedStore.contactsEnabled },
                    set: { enabled in
                        SharedStore.contactsEnabled = enabled
                        if enabled {
                            syncContacts()
                        } else {
                            SharedStore.saveContactsJson(nil)
                            contactsStatus = "已清除通讯录缓存"
                        }
                        store.notifyChanged()
                    }
                ))
                if SharedStore.contactsEnabled {
                    Toggle("上屏名字后给出电话、邮箱", isOn: Binding(
                        get: { SharedStore.contactDetails },
                        set: { v in
                            SharedStore.contactDetails = v
                            store.notifyChanged()
                        }
                    ))
                    Button("立即重新同步系统通讯录") {
                        syncContacts()
                    }
                }
            } header: {
                Text("通讯录")
            } footer: {
                Text(contactsStatus ?? "联系人姓名与联系方式仅缓存在本机 App Group 供键盘离线联想，绝不上传。")
            }
        }
        .navigationTitle("词库")
        .navigationBarTitleDisplayMode(.inline)
        .onAppear {
            reloadLocal(requestJSON: "{}")
            requestDownloads(requestJSON: "{\"fetch\":true}")
        }
        .onReceive(pollTimer) { _ in
            if downloadPage.busy {
                requestDownloads(requestJSON: "{}")
            }
        }
        .fileImporter(
            isPresented: $showingImporter,
            allowedContentTypes: [.data, .plainText, .item],
            allowsMultipleSelection: false
        ) { result in
            switch result {
            case .success(let urls):
                guard let url = urls.first else { return }
                importFile(url: url)
            case .failure(let error):
                statusMessage = "选择文件失败：\(error.localizedDescription)"
            }
        }
    }

    @ViewBuilder
    private func downloadSection(title: String, items: [DownloadItem], emptyHint: String) -> some View {
        Section {
            if items.isEmpty {
                if downloadPage.status == "loading" {
                    HStack(spacing: 8) {
                        ProgressView()
                        Text("正在拉取清单…")
                            .foregroundStyle(AppTheme.secondaryText)
                    }
                } else if downloadPage.status == "failed" {
                    Button("清单加载失败（\(downloadPage.error)），点此重试") {
                        requestDownloads(requestJSON: "{\"fetch\":true}")
                    }
                } else {
                    Button("\(emptyHint)（点此刷新）") {
                        requestDownloads(requestJSON: "{\"fetch\":true}")
                    }
                    .foregroundStyle(AppTheme.secondaryText)
                }
            } else {
                ForEach(items) { item in
                    VStack(alignment: .leading, spacing: 6) {
                        HStack(alignment: .top, spacing: 8) {
                            VStack(alignment: .leading, spacing: 2) {
                                Text(item.name)
                                    .font(.body.weight(.medium))
                                if !item.description.isEmpty {
                                    Text(item.description)
                                        .font(.caption)
                                        .foregroundStyle(AppTheme.secondaryText)
                                }
                                let sizeMB = String(format: "%.1f MB", Double(item.bytes) / 1_048_576.0)
                                Text("\(item.author) · \(sizeMB)\(item.license.isEmpty ? "" : " · \(item.license)")")
                                    .font(.caption2)
                                    .foregroundStyle(AppTheme.faintText)
                            }
                            Spacer(minLength: 8)
                            downloadActionButton(item)
                        }
                        if item.state == "downloading", item.total > 0 {
                            ProgressView(value: Double(item.done), total: Double(item.total))
                                .tint(AppTheme.brand)
                        } else if item.state == "installing" {
                            ProgressView()
                                .controlSize(.small)
                        }
                    }
                    .padding(.vertical, 2)
                }
            }
        } header: {
            Text(title)
        }
    }

    @ViewBuilder
    private func downloadActionButton(_ item: DownloadItem) -> some View {
        switch item.state {
        case "available", "update", "failed":
            Button(item.state == "update" ? "更新" : (item.state == "failed" ? "重试" : "下载")) {
                sendDownloadRequest(["download": item.id])
            }
            .font(.caption.weight(.semibold))
            .foregroundStyle(.white)
            .padding(.horizontal, 12)
            .padding(.vertical, 6)
            .background(Capsule().fill(AppTheme.brand))
            .buttonStyle(.plain)
        case "queued", "downloading":
            let pct = item.total > 0 ? Int(Double(item.done) / Double(item.total) * 100) : 0
            Button(item.state == "queued" ? "排队中" : "\(pct)%") {
                sendDownloadRequest(["cancel": item.id])
            }
            .font(.caption.weight(.semibold))
            .foregroundStyle(AppTheme.brand)
            .padding(.horizontal, 10)
            .padding(.vertical, 5)
            .background(Capsule().fill(AppTheme.brandSoft))
            .buttonStyle(.plain)
        case "installing":
            Text("安装中")
                .font(.caption)
                .foregroundStyle(AppTheme.secondaryText)
        case "installed":
            Button("删除") {
                sendDownloadRequest(["remove": item.id])
                reloadLocal(requestJSON: "{}")
                store.refreshSummary()
            }
            .font(.caption.weight(.medium))
            .foregroundStyle(AppTheme.danger)
            .buttonStyle(.plain)
        case "needs_app":
            Text("需升级")
                .font(.caption)
                .foregroundStyle(AppTheme.secondaryText)
        default:
            EmptyView()
        }
    }

    private func reloadLocal(requestJSON: String) {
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
    }

    private func removeLocalDict(id: String) {
        if let data = try? JSONSerialization.data(withJSONObject: ["remove": id]),
           let json = String(data: data, encoding: .utf8) {
            reloadLocal(requestJSON: json)
            requestDownloads(requestJSON: "{}")
            store.refreshSummary()
        }
    }

    private func importFile(url: URL) {
        let secured = url.startAccessingSecurityScopedResource()
        defer { if secured { url.stopAccessingSecurityScopedResource() } }
        let tempURL = FileManager.default.temporaryDirectory.appendingPathComponent(url.lastPathComponent)
        try? FileManager.default.removeItem(at: tempURL)
        do {
            try FileManager.default.copyItem(at: url, to: tempURL)
        } catch {
            statusMessage = "读取文件失败：\(error.localizedDescription)"
            return
        }
        defer { try? FileManager.default.removeItem(at: tempURL) }
        if let data = try? JSONSerialization.data(withJSONObject: ["import": tempURL.path]),
           let json = String(data: data, encoding: .utf8) {
            reloadLocal(requestJSON: json)
            store.notifyChanged()
        }
    }

    private func sendDownloadRequest(_ dict: [String: Any]) {
        if let data = try? JSONSerialization.data(withJSONObject: dict),
           let json = String(data: data, encoding: .utf8) {
            requestDownloads(requestJSON: json)
        }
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
                statusMessage = "已安装 \(decoded.installed.count) 项，返回键盘即可生效"
                reloadLocal(requestJSON: "{}")
                store.refreshSummary()
            }
        }
    }

    private func syncContacts() {
        ContactsSyncBridge.requestAndSync { result in
            switch result {
            case .denied:
                SharedStore.contactsEnabled = false
                SharedStore.saveContactsJson(nil)
                contactsStatus = "未获得通讯录权限，请在系统设置开启"
                store.notifyChanged()
            case .synced(let count):
                contactsStatus = "已同步 \(count) 位联系人"
                store.notifyChanged()
            }
        }
    }
}

/// iOS 系统通讯录同步工具（输出 `[{"name":…,"details":[电话…,邮箱…]}]`）。
enum ContactsSyncBridge {
    enum SyncResult {
        case denied
        case synced(Int)
    }

    private static var lastAutoSyncAt: CFTimeInterval = 0

    static var isAuthorizedOrLimited: Bool {
        let status = CNContactStore.authorizationStatus(for: .contacts)
        if status == .authorized { return true }
        if #available(iOS 18.0, *), status == .limited { return true }
        return false
    }

    /// 宿主 App 进入前台时按需静默刷新（仅在开关已开且已获权时触发，至少间隔 10 秒）。
    static func refreshSilentlyIfEnabled() {
        guard SharedStore.contactsEnabled, isAuthorizedOrLimited else { return }
        let now = CACurrentMediaTime()
        guard now - lastAutoSyncAt >= 10.0 else { return }
        lastAutoSyncAt = now
        DispatchQueue.global(qos: .utility).async {
            let (json, _) = fetchContactsJson()
            SharedStore.saveContactsJson(json)
        }
    }

    static func requestAndSync(completion: @escaping (SyncResult) -> Void) {
        let cnStore = CNContactStore()
        cnStore.requestAccess(for: .contacts) { granted, _ in
            guard granted else {
                DispatchQueue.main.async { completion(.denied) }
                return
            }
            let (json, count) = fetchContactsJson(store: cnStore)
            DispatchQueue.main.async {
                lastAutoSyncAt = CACurrentMediaTime()
                SharedStore.saveContactsJson(json)
                completion(.synced(count))
            }
        }
    }

    private static func fetchContactsJson(store: CNContactStore = CNContactStore()) -> (String, Int) {
        let keys: [CNKeyDescriptor] = [
            CNContactFamilyNameKey as CNKeyDescriptor,
            CNContactMiddleNameKey as CNKeyDescriptor,
            CNContactGivenNameKey as CNKeyDescriptor,
            CNContactNicknameKey as CNKeyDescriptor,
            CNContactOrganizationNameKey as CNKeyDescriptor,
            CNContactPhoneNumbersKey as CNKeyDescriptor,
            CNContactEmailAddressesKey as CNKeyDescriptor,
        ]
        var entries: [[String: Any]] = []
        let req = CNContactFetchRequest(keysToFetch: keys)
        let stripSet = CharacterSet(charactersIn: " -()\u{00A0}")
        try? store.enumerateContacts(with: req) { contact, _ in
            let fullName = "\(contact.familyName)\(contact.middleName)\(contact.givenName)"
                .trimmingCharacters(in: .whitespacesAndNewlines)
            let nickname = contact.nickname.trimmingCharacters(in: .whitespacesAndNewlines)
            let org = contact.organizationName.trimmingCharacters(in: .whitespacesAndNewlines)
            let primary = !fullName.isEmpty ? fullName : (!nickname.isEmpty ? nickname : org)
            guard !primary.isEmpty else { return }

            var details: [String] = []
            var seen = Set<String>()
            for phone in contact.phoneNumbers {
                let cleaned = phone.value.stringValue
                    .components(separatedBy: stripSet)
                    .joined()
                    .trimmingCharacters(in: .whitespacesAndNewlines)
                if !cleaned.isEmpty, seen.insert(cleaned).inserted {
                    details.append(cleaned)
                }
            }
            for email in contact.emailAddresses {
                let cleaned = (email.value as String).trimmingCharacters(in: .whitespacesAndNewlines)
                if !cleaned.isEmpty, seen.insert(cleaned).inserted {
                    details.append(cleaned)
                }
            }
            entries.append(["name": primary, "details": details])
            if !nickname.isEmpty, nickname != primary {
                entries.append(["name": nickname, "details": details])
            }
        }
        let json = (try? JSONSerialization.data(withJSONObject: entries))
            .flatMap { String(data: $0, encoding: .utf8) } ?? "[]"
        return (json, entries.count)
    }
}
