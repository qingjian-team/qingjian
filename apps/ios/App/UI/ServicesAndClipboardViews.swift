import Combine
import SwiftUI

/// 「剪贴板」设置页。
struct ClipboardSettingsView: View {
    @EnvironmentObject private var store: AppStore
    private let limits = [20, 50, 100, 200, 500]

    var body: some View {
        let _ = store.revision
        Form {
            Section {
                Toggle("记录剪贴板", isOn: binding(get: { SharedStore.recordClipboard }, set: { SharedStore.recordClipboard = $0 }))
                Picker("最多保存", selection: binding(get: { SharedStore.clipboardLimit }, set: { SharedStore.clipboardLimit = $0 })) {
                    ForEach(limits, id: \.self) { n in
                        Text("\(n) 条").tag(n)
                    }
                }
                .disabled(!SharedStore.recordClipboard)
                Toggle("代码高亮", isOn: binding(get: { SharedStore.codeHighlight }, set: { SharedStore.codeHighlight = $0 }))
                    .disabled(!SharedStore.recordClipboard)
            } footer: {
                Text("为避免 iOS 16+ 频繁弹出系统粘贴授权横幅，键盘只在你主动点击粘贴或复制时记录系统剪贴板。")
            }

            Section {
                Toggle("剪贴板验证码", isOn: binding(get: { SharedStore.verificationClipboard }, set: { SharedStore.verificationClipboard = $0 }))
            } header: {
                Text("验证码")
            } footer: {
                Text("复制短信或应用验证码后，切到非密码输入框会在键盘顶部显示一键填入提示（2 分钟后自动失效）；带短信上下文的验证码不会写入剪贴板历史。")
            }

            Section {
                NavigationLink {
                    ClipboardSyncSwiftUIView()
                } label: {
                    HStack {
                        Text("局域网同步")
                        Spacer()
                        Text(SharedStore.clipboardSyncEnabled ? "开" : "关")
                            .foregroundStyle(AppTheme.secondaryText)
                    }
                }
            }
        }
        .navigationTitle("剪贴板")
        .navigationBarTitleDisplayMode(.inline)
    }

    private func binding<T>(get: @escaping () -> T, set: @escaping (T) -> Void) -> Binding<T> {
        Binding(get: get, set: { val in
            set(val)
            store.notifyChanged()
        })
    }
}

/// 「局域网同步」设置与配对页。
struct ClipboardSyncSwiftUIView: View {
    @EnvironmentObject private var store: AppStore

    @State private var enabled = SharedStore.clipboardSyncEnabled
    @State private var deviceName = ClipboardSyncManager.shared.effectiveDeviceName()
    @State private var snapshot = ClipboardSyncManager.DevicesSnapshot(peers: [], nearby: [])
    @State private var statusBanner: String?
    @State private var pairingCode: String?
    @State private var joinTargetName: String?
    @State private var joinAddress = ""
    @State private var joinCode = ""
    @State private var showingJoinAlert = false
    @State private var unpairPeer: ClipboardSyncManager.PeerInfo?

    private let refreshTimer = Timer.publish(every: 2.0, on: .main, in: .common).autoconnect()

    var body: some View {
        Form {
            Section {
                Toggle("局域网同步", isOn: $enabled)
                    .onChange(of: enabled) { on in
                        SharedStore.clipboardSyncEnabled = on
                        if on {
                            let ok = ClipboardSyncManager.shared.start()
                            ClipboardSyncManager.shared.setWatching(true)
                            statusBanner = ok ? "同步服务已启动（端口 \(ClipboardSyncManager.shared.ownPort)）" : "同步服务启动失败"
                        } else {
                            ClipboardSyncManager.shared.stop()
                            statusBanner = nil
                        }
                        store.notifyChanged()
                        reloadDevices()
                    }
                Toggle("同步时显示霓虹灯", isOn: Binding(
                    get: { SharedStore.clipboardSyncNeon },
                    set: { v in
                        SharedStore.clipboardSyncNeon = v
                        store.notifyChanged()
                    }
                ))
                .disabled(!enabled)
            } footer: {
                Text(statusBanner ?? "收到内容时键盘边缘亮一圈流动光效，成功转绿、失败转红后收起。不经过任何服务器，使用 SPAKE2 6 位码配对与 Noise XX 端到端加密，与 Mac / Windows / Linux / Android 青简互通。")
            }

            if enabled {
                Section("这台设备") {
                    HStack {
                        Text("设备名")
                        Spacer()
                        TextField("设备名称", text: $deviceName)
                            .multilineTextAlignment(.trailing)
                            .submitLabel(.done)
                            .onSubmit {
                                SharedStore.clipboardSyncDeviceName = deviceName
                                _ = ClipboardSyncManager.shared.start()
                                ClipboardSyncManager.shared.setWatching(true)
                                reloadDevices()
                            }
                    }
                    if ClipboardSyncManager.shared.ownPort > 0 {
                        HStack {
                            Text("监听端口")
                            Spacer()
                            Text("\(ClipboardSyncManager.shared.ownPort)")
                                .foregroundStyle(AppTheme.secondaryText)
                                .monospacedDigit()
                        }
                    }
                }

                Section("配对与同步") {
                    Button("显示 6 位配对码") {
                        if let code = ClipboardSyncManager.shared.beginPairing() {
                            pairingCode = code
                        } else {
                            statusBanner = "同步服务尚未就绪"
                        }
                    }
                    Button("手动输入地址与配对码") {
                        joinTargetName = nil
                        joinAddress = ""
                        joinCode = ""
                        showingJoinAlert = true
                    }
                    Button("同步当前系统剪贴板") {
                        if let text = UIPasteboard.general.string, !text.isEmpty,
                           let h = SharedRustKeyboardStore.shared.activeHandleIfAvailable() {
                            text.withCString { _ = qj_mobile_record_clipboard(h, $0) }
                        }
                        ClipboardSyncManager.shared.notifyLocalChanged()
                        statusBanner = "已触发向已配对设备同步"
                    }
                }

                Section("已配对（点按可解除）") {
                    if snapshot.peers.isEmpty {
                        Text("暂无已配对设备")
                            .foregroundStyle(AppTheme.secondaryText)
                    } else {
                        ForEach(snapshot.peers, id: \.id) { peer in
                            Button {
                                unpairPeer = peer
                            } label: {
                                HStack {
                                    VStack(alignment: .leading, spacing: 2) {
                                        Text(peer.name)
                                            .foregroundStyle(AppTheme.primaryText)
                                        Text(peerStatusText(peer.status))
                                            .font(.caption)
                                            .foregroundStyle(peer.status == "connected" ? AppTheme.brand : AppTheme.secondaryText)
                                    }
                                    Spacer()
                                    Text(String(peer.id.prefix(8)))
                                        .font(.caption.monospaced())
                                        .foregroundStyle(AppTheme.faintText)
                                }
                            }
                        }
                    }
                }

                Section("附近的设备（点按配对）") {
                    if snapshot.nearby.isEmpty {
                        HStack(spacing: 8) {
                            ProgressView()
                            Text("正在扫描同网段的青简设备…")
                                .foregroundStyle(AppTheme.secondaryText)
                        }
                    } else {
                        ForEach(snapshot.nearby, id: \.id) { dev in
                            Button {
                                joinTargetName = dev.name
                                joinAddress = dev.address
                                joinCode = ""
                                showingJoinAlert = true
                            } label: {
                                HStack {
                                    VStack(alignment: .leading, spacing: 2) {
                                        Text(dev.name)
                                            .foregroundStyle(AppTheme.primaryText)
                                        Text("\(dev.model) · \(dev.address)")
                                            .font(.caption)
                                            .foregroundStyle(AppTheme.secondaryText)
                                    }
                                    Spacer()
                                    Image(systemName: "chevron.right")
                                        .font(.caption)
                                        .foregroundStyle(AppTheme.faintText)
                                }
                            }
                        }
                    }
                }
            }
        }
        .navigationTitle("局域网同步")
        .navigationBarTitleDisplayMode(.inline)
        .onAppear {
            enabled = SharedStore.clipboardSyncEnabled
            deviceName = ClipboardSyncManager.shared.effectiveDeviceName()
            ClipboardSyncManager.shared.startIfEnabled()
            ClipboardSyncManager.shared.setWatching(true)
            reloadDevices()
        }
        .onDisappear {
            ClipboardSyncManager.shared.setWatching(false)
        }
        .onReceive(refreshTimer) { _ in
            if enabled { reloadDevices() }
        }
        .onReceive(NotificationCenter.default.publisher(for: ClipboardSyncManager.didReceiveEventNotification)) { note in
            guard let info = note.userInfo, let type = info["type"] as? String else { return }
            switch type {
            case "paired":
                pairingCode = nil
                let name = (info["name"] as? String) ?? "对方设备"
                statusBanner = "已与「\(name)」配对成功"
            case "pair_failed":
                statusBanner = "配对失败：配对码错误或连接超时"
            case "finished":
                statusBanner = "同步完成，最新内容已写入共享剪贴板"
            case "failed":
                statusBanner = "同步失败，请确认两台设备在同一局域网"
            default:
                break
            }
            reloadDevices()
        }
        .alert(
            "配对码：\(formattedCode(pairingCode ?? ""))",
            isPresented: Binding(get: { pairingCode != nil }, set: { if !$0 { pairingCode = nil; ClipboardSyncManager.shared.cancelPairing() } })
        ) {
            Button("取消配对", role: .cancel) {
                ClipboardSyncManager.shared.cancelPairing()
                pairingCode = nil
            }
        } message: {
            Text("在另一台青简设备上选择本机并输入此 6 位码（端口 \(ClipboardSyncManager.shared.ownPort)）。")
        }
        .alert(joinTargetName.map { "配对「\($0)」" } ?? "手动连接设备", isPresented: $showingJoinAlert) {
            TextField("地址（如 192.168.1.10:54321）", text: $joinAddress)
                .keyboardType(.URL)
            TextField("6 位数字配对码", text: $joinCode)
                .keyboardType(.numberPad)
            Button("开始配对") {
                let addr = joinAddress.trimmingCharacters(in: .whitespacesAndNewlines)
                let code = joinCode.replacingOccurrences(of: " ", with: "")
                let ok = ClipboardSyncManager.shared.join(address: addr, code: code)
                statusBanner = ok ? "正在握手配对…" : "地址格式不正确（需为 IP:端口）"
            }
            Button("取消", role: .cancel) {}
        } message: {
            Text("请输入对方设备上显示的 6 位配对码。")
        }
        .confirmationDialog(
            "解除与「\(unpairPeer?.name ?? "")」配对？",
            isPresented: Binding(get: { unpairPeer != nil }, set: { if !$0 { unpairPeer = nil } }),
            titleVisibility: .visible
        ) {
            Button("解除配对", role: .destructive) {
                if let id = unpairPeer?.id {
                    ClipboardSyncManager.shared.unpair(deviceId: id)
                    reloadDevices()
                }
            }
            Button("取消", role: .cancel) {}
        }
    }

    private func reloadDevices() {
        snapshot = ClipboardSyncManager.shared.devices()
    }

    private func peerStatusText(_ status: String) -> String {
        switch status {
        case "connected": return "已连接"
        case "connecting": return "正在连接…"
        default: return "未在线"
        }
    }

    private func formattedCode(_ code: String) -> String {
        code.count == 6 ? "\(code.prefix(3)) \(code.suffix(3))" : code
    }
}

/// 「云端大模型」设置页。
struct CloudSettingsSwiftUIView: View {
    @EnvironmentObject private var store: AppStore

    @State private var baseUrl = SharedStore.cloudBaseUrl
    @State private var model = SharedStore.cloudModel
    @State private var apiKey = SecretStore.cloudApiKey
    @State private var testing = false
    @State private var testStatus: String?

    private var isReady: Bool {
        !baseUrl.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
            && !model.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
            && !apiKey.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
    }

    var body: some View {
        let _ = store.revision
        Form {
            Section {
                HStack {
                    Text("接口地址")
                    Spacer()
                    TextField("https://api.deepseek.com", text: $baseUrl)
                        .multilineTextAlignment(.trailing)
                        .textInputAutocapitalization(.never)
                        .autocorrectionDisabled()
                        .keyboardType(.URL)
                        .onChange(of: baseUrl) { v in
                            SharedStore.cloudBaseUrl = v
                            store.notifyChanged()
                        }
                }
                HStack {
                    Text("模型")
                    Spacer()
                    TextField("deepseek-flash", text: $model)
                        .multilineTextAlignment(.trailing)
                        .textInputAutocapitalization(.never)
                        .autocorrectionDisabled()
                        .onChange(of: model) { v in
                            SharedStore.cloudModel = v
                            store.notifyChanged()
                        }
                }
                HStack {
                    Text("密钥")
                    Spacer()
                    SecureField("sk-...", text: $apiKey)
                        .multilineTextAlignment(.trailing)
                        .textInputAutocapitalization(.never)
                        .autocorrectionDisabled()
                        .onChange(of: apiKey) { v in
                            SecretStore.cloudApiKey = v
                            store.notifyChanged()
                        }
                }
                HStack {
                    Button {
                        runTest()
                    } label: {
                        HStack(spacing: 6) {
                            if testing { ProgressView() }
                            Text(testing ? "测试中…" : "测试连接")
                        }
                    }
                    .disabled(testing || !isReady)
                    // 列表里同一行放两个按钮时，缺省样式点一下会把整行的按钮都触发
                    .buttonStyle(.borderless)

                    Spacer()

                    if !apiKey.isEmpty {
                        Button("清除密钥", role: .destructive) {
                            apiKey = ""
                            SecretStore.cloudApiKey = ""
                            testStatus = nil
                            store.notifyChanged()
                        }
                        .buttonStyle(.borderless)
                    }
                }
            } header: {
                Text("服务")
            } footer: {
                Text(testStatus ?? "填你自己的 OpenAI 兼容大模型服务；密钥加密存在 iOS Keychain 共享组，不写日志、不进云备份。")
            }

            Section {
                if !isReady {
                    Text("填好接口地址、模型和密钥后可开启云联想与补充译词。")
                        .font(.subheadline)
                        .foregroundStyle(AppTheme.secondaryText)
                } else {
                    Toggle("云联想与整句补全", isOn: binding(get: { SharedStore.cloudPredict }, set: { SharedStore.cloudPredict = $0 }))
                    if SharedStore.cloudPredict {
                        Toggle("只在 Wi-Fi 下使用", isOn: binding(get: { SharedStore.cloudWifiOnly }, set: { SharedStore.cloudWifiOnly = $0 }))
                    }
                    Toggle("补充译词（释义兜底）", isOn: binding(get: { SharedStore.glossFill }, set: { SharedStore.glossFill = $0 }))
                }
            } header: {
                Text("用在哪里")
            } footer: {
                Text("键盘顶部内联快捷翻译也使用这里的服务。关闭「云联想」时平时打字不联网。")
            }
        }
        .navigationTitle("云端大模型")
        .navigationBarTitleDisplayMode(.inline)
    }

    private func runTest() {
        testing = true
        testStatus = "正在测试连接…"
        let cfg = CloudService.Config(baseURL: baseUrl, model: model, apiKey: apiKey)
        CloudService.shared.testConnection(config: cfg) { result in
            testing = false
            switch result {
            case .success(let msg): testStatus = "测试成功：\(msg)"
            case .failure(let err): testStatus = "测试失败：\(err.localizedDescription)"
            }
        }
    }

    private func binding<T>(get: @escaping () -> T, set: @escaping (T) -> Void) -> Binding<T> {
        Binding(get: get, set: { val in
            set(val)
            store.notifyChanged()
        })
    }
}

/// 「语音识别」设置页（支持免配置系统语音识别 + 火山引擎豆包流式）。
struct VoiceSettingsSwiftUIView: View {
    @EnvironmentObject private var store: AppStore

    @State private var apiKey = SecretStore.voiceApiKey
    @State private var testing = false
    @State private var testStatus: String?
    @State private var relayArmed = VoiceRelayHost.shared.isArmed
    @State private var relayRemainingSec = VoiceRelayIPC.relayRemainingSeconds()
    @State private var relayError: String?
    @State private var showingVoiceTestSheet = false

    var body: some View {
        let _ = store.revision
        Form {
            Section {
                HStack {
                    VStack(alignment: .leading, spacing: 2) {
                        Text("免跳转连续语音")
                        Text(relayArmed
                             ? "已开启 · 剩余约 \(max(1, (relayRemainingSec + 59) / 60)) 分钟，可直接在键盘内说话"
                             : "开启后 5 分钟内可直接在键盘里点麦克风或长按空格说话，无需切回青简")
                            .font(.caption)
                            .foregroundStyle(relayArmed ? AppTheme.brand : AppTheme.secondaryText)
                    }
                    Spacer()
                    Toggle("", isOn: Binding(
                        get: { relayArmed },
                        set: { on in
                            if on {
                                VoiceRelayHost.shared.armBackgroundRelay { ok, err in
                                    relayArmed = ok
                                    relayRemainingSec = VoiceRelayIPC.relayRemainingSeconds()
                                    relayError = err
                                }
                            } else {
                                VoiceRelayHost.shared.disarmBackgroundRelay()
                                relayArmed = false
                                relayRemainingSec = 0
                                relayError = nil
                            }
                        }
                    ))
                    .labelsHidden()
                }
            } footer: {
                Text(relayError ?? "首次在其他应用里点麦克风也会自动激活此模式；5 分钟无语音会自动关闭以省电，也可随时手动关闭。")
            }

            Section {
                Picker("识别服务", selection: binding(get: { SharedStore.voiceProvider }, set: { SharedStore.voiceProvider = $0 })) {
                    ForEach(SharedStore.voiceProviderOptions, id: \.id) { opt in
                        Text(opt.label).tag(opt.id)
                    }
                }
            } footer: {
                Text("系统语音识别无需 API Key 开箱即用；切换到火山引擎豆包流式可获得更精准的中文标点与流式识别。")
            }

            if SharedStore.voiceProvider == "volcengine" {
                Section {
                    Picker("计费方式", selection: binding(get: { SharedStore.voiceResourceId }, set: { SharedStore.voiceResourceId = $0 })) {
                        ForEach(SharedStore.voiceResourceOptions, id: \.id) { opt in
                            Text(opt.label).tag(opt.id)
                        }
                    }
                    HStack {
                        Text("API Key")
                        Spacer()
                        SecureField("填写密钥", text: $apiKey)
                            .multilineTextAlignment(.trailing)
                            .textInputAutocapitalization(.never)
                            .autocorrectionDisabled()
                            .onChange(of: apiKey) { v in
                                SecretStore.voiceApiKey = v
                                store.notifyChanged()
                            }
                    }
                    HStack {
                        Button {
                            testing = true
                            testStatus = "正在发送静音测试包验证连通性…"
                            VoiceInputManager.testVolcengineConnection { ok, msg in
                                testing = false
                                testStatus = ok ? "测试成功：\(msg)" : "测试失败：\(msg)"
                            }
                        } label: {
                            HStack(spacing: 6) {
                                if testing { ProgressView() }
                                Text(testing ? "测试中…" : "测试连接")
                            }
                        }
                        .disabled(testing || apiKey.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
                        // 列表里同一行放两个按钮时，缺省样式点一下会把整行的按钮都触发
                        .buttonStyle(.borderless)

                        Spacer()

                        if !apiKey.isEmpty {
                            Button("清除密钥", role: .destructive) {
                                apiKey = ""
                                SecretStore.voiceApiKey = ""
                                testStatus = nil
                                store.notifyChanged()
                            }
                            .buttonStyle(.borderless)
                        }
                    }
                } header: {
                    Text("火山引擎 · 豆包语音")
                } footer: {
                    Text(testStatus ?? "密钥加密存在 iOS Keychain 共享组，不写日志。")
                }
            }

            Section {
                Button("立即试录一段语音") {
                    showingVoiceTestSheet = true
                }
            } footer: {
                Text("受 iOS 键盘扩展沙盒限制，在第三方 App 点麦克风会跳转青简完成录音转写，返回原 App 时自动上屏。")
            }
        }
        .navigationTitle("语音识别")
        .navigationBarTitleDisplayMode(.inline)
        .sheet(isPresented: $showingVoiceTestSheet) {
            VoiceSheetRepresentable(onCommitInline: nil)
        }
        .onReceive(NotificationCenter.default.publisher(for: VoiceRelayHost.statusChangedNotification)) { _ in
            relayArmed = VoiceRelayHost.shared.isArmed
            relayRemainingSec = VoiceRelayIPC.relayRemainingSeconds()
        }
    }

    private func binding<T>(get: @escaping () -> T, set: @escaping (T) -> Void) -> Binding<T> {
        Binding(get: get, set: { val in
            set(val)
            store.notifyChanged()
        })
    }
}
