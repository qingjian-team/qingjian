import SwiftUI
import UIKit

/// 「数据与日志」页（ZIP 导出学习数据、分项清空、详细日志与日志打包）。
struct DataSettingsView: View {
    @EnvironmentObject private var store: AppStore

    @State private var shareURL: URL?
    @State private var alertMessage: String?
    @State private var showingClearSheet = false
    @State private var clearHabits = true
    @State private var clearVocab = true
    @State private var showingClearConfirm = false
    @State private var showingClearLogsConfirm = false

    var body: some View {
        let _ = store.revision
        Form {
            Section {
                Button("导出学习数据备份（ZIP）") {
                    exportLearningBackup()
                }
                Button("清空学习数据", role: .destructive) {
                    clearHabits = true
                    clearVocab = true
                    showingClearSheet = true
                }
            } header: {
                Text("学习数据")
            } footer: {
                Text("备份包含个人词频、生词本、输入统计、常用语与个人释义表；不含剪贴板历史、导入词库与密钥。")
            }

            Section {
                Toggle("详细诊断日志（排查误触/上屏时开启）", isOn: verboseLogBinding)
                Button {
                    if let url = DiagnosticsLog.exportDiagnosticsFile() {
                        shareURL = url
                    } else {
                        alertMessage = "当前没有可导出的日志文件。"
                    }
                } label: {
                    HStack {
                        Text("打包导出诊断日志")
                        Spacer()
                        Text(DiagnosticsLog.totalLogSizeText())
                            .font(.subheadline)
                            .foregroundStyle(AppTheme.secondaryText)
                    }
                }
                Button("清空本地日志", role: .destructive) {
                    showingClearLogsConfirm = true
                }
            } header: {
                Text("诊断与日志")
            } footer: {
                Text("日志仅保存在本机并自动保留 7 天，默认不记录输入文字；密码与私密输入框在任何模式下均不记录。排查完毕请关闭「详细诊断日志」。")
            }

            #if DEBUG
            Section("开发工具") {
                NavigationLink("内置键盘试打区") {
                    PlaygroundView()
                }
            }
            #endif
        }
        .navigationTitle("数据与日志")
        .navigationBarTitleDisplayMode(.inline)
        .sheet(isPresented: Binding(get: { shareURL != nil }, set: { if !$0 { shareURL = nil } })) {
            if let url = shareURL {
                ShareSheetRepresentable(items: [url])
            }
        }
        .sheet(isPresented: $showingClearSheet) {
            clearLearningSheetContent
        }
        .alert("确认清空？", isPresented: $showingClearConfirm) {
            Button("清空", role: .destructive) {
                performClearLearning()
            }
            Button("取消", role: .cancel) {}
        } message: {
            Text("清空所选学习数据后无法恢复，确定继续？")
        }
        .alert("清空本地日志？", isPresented: $showingClearLogsConfirm) {
            Button("清空", role: .destructive) {
                DiagnosticsLog.clearLogs()
                store.notifyChanged()
            }
            Button("取消", role: .cancel) {}
        }
        .alert("提示", isPresented: Binding(get: { alertMessage != nil }, set: { if !$0 { alertMessage = nil } })) {
            Button("知道了", role: .cancel) {}
        } message: {
            Text(alertMessage ?? "")
        }
    }

    private var verboseLogBinding: Binding<Bool> {
        Binding(
            get: { SharedStore.verboseLog },
            set: { on in
                SharedStore.verboseLog = on
                DiagnosticsLog.info("verbose log toggled=\(on ? 1 : 0)")
                store.notifyChanged()
            }
        )
    }

    private var clearLearningSheetContent: some View {
        NavigationStack {
            Form {
                Section {
                    Toggle("输入习惯（词频、个人词、个人 n-gram）", isOn: $clearHabits)
                    Toggle("生词本与词汇记录", isOn: $clearVocab)
                } footer: {
                    Text("不会影响设置、常用语、剪贴板与词库文件。")
                }
            }
            .navigationTitle("清空学习数据")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("取消") { showingClearSheet = false }
                }
                ToolbarItem(placement: .confirmationAction) {
                    Button("下一步", role: .destructive) {
                        showingClearSheet = false
                        if clearHabits || clearVocab {
                            showingClearConfirm = true
                        }
                    }
                    .disabled(!clearHabits && !clearVocab)
                }
            }
        }
        .presentationDetents([.medium])
    }

    private func exportLearningBackup() {
        guard let userDir = SharedStore.userDataDirectory()?.path else {
            alertMessage = "未找到共享数据目录。"
            return
        }
        if let h = SharedRustKeyboardStore.shared.activeHandleIfAvailable() {
            qj_mobile_reset(h)
        }
        guard let ptr = userDir.withCString({ qj_host_learning_export_files_json($0) }) else {
            alertMessage = "当前目录尚未生成可导出的学习数据。"
            return
        }
        defer { qj_host_string_free(ptr) }
        let raw = String(cString: ptr)
        guard let data = raw.data(using: .utf8),
              let items = try? JSONSerialization.jsonObject(with: data) as? [[String: String]],
              !items.isEmpty
        else {
            alertMessage = "当前目录尚未生成学习数据文件。"
            return
        }

        let fmt = DateFormatter()
        fmt.dateFormat = "yyyy-MM-dd"
        let folderName = "qingjian-data-\(fmt.string(from: Date()))"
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
            alertMessage = "打包失败：\(error.localizedDescription)"
            return
        }

        let coordinator = NSFileCoordinator()
        var coordErr: NSError?
        var zipOut: URL?
        coordinator.coordinate(readingItemAt: stagingDir, options: .forUploading, error: &coordErr) { zipURL in
            let dst = FileManager.default.temporaryDirectory.appendingPathComponent("\(folderName).zip")
            try? FileManager.default.removeItem(at: dst)
            if (try? FileManager.default.copyItem(at: zipURL, to: dst)) != nil {
                zipOut = dst
            }
        }
        try? FileManager.default.removeItem(at: stagingDir)
        if let zipOut {
            shareURL = zipOut
        } else {
            alertMessage = "打包失败：\(coordErr?.localizedDescription ?? "无法创建压缩包")"
        }
    }

    private func performClearLearning() {
        guard let userDir = SharedStore.userDataDirectory()?.path else { return }
        let removed = SharedRustKeyboardStore.shared.clearLearning {
            userDir.withCString { ptr in
                qj_host_clear_learning(ptr, clearHabits ? 1 : 0, clearVocab ? 1 : 0)
            }
        }
        store.notifyChanged()
        alertMessage = "已清空 \(removed) 个学习数据文件。"
    }
}

/// 「关于青简」页。
struct AboutView: View {
    private var versionString: String {
        let info = Bundle.main.infoDictionary ?? [:]
        let parts = ["CFBundleShortVersionString", "CFBundleVersion", "QJSourceRevision"].map { info[$0] as? String ?? "" }
        return "版本 \(parts[0]) (\(parts[1])) · \(parts[2])"
    }

    var body: some View {
        ZStack {
            AppTheme.background.ignoresSafeArea()
            ScrollView {
                VStack(spacing: 24) {
                    VStack(spacing: 10) {
                        QJBrandBadge(size: 72)
                        Text("青简")
                            .font(.title2.weight(.bold))
                            .foregroundStyle(AppTheme.primaryText)
                        Text(versionString)
                            .font(.footnote)
                            .foregroundStyle(AppTheme.secondaryText)
                    }
                    .padding(.top, 28)

                    QJCard(padding: 0) {
                        VStack(alignment: .leading, spacing: 0) {
                            VStack(alignment: .leading, spacing: 4) {
                                Text("全部在本机")
                                    .font(.body.weight(.medium))
                                    .foregroundStyle(AppTheme.primaryText)
                                Text("打字、词库、个人词频、生词本与剪贴板历史全部留在这台手机本地。只有你主动配置并开启云端大模型或火山引擎语音时，才会向你填写的服务商发请求。用系统语音识别说话时，录音可能由苹果处理。")
                                    .font(.caption)
                                    .foregroundStyle(AppTheme.secondaryText)
                            }
                            .padding(16)

                            Divider().padding(.leading, 16)

                            HStack {
                                Text("开源许可")
                                    .font(.body)
                                    .foregroundStyle(AppTheme.primaryText)
                                Spacer()
                                Text("GPL-3.0-or-later")
                                    .font(.subheadline)
                                    .foregroundStyle(AppTheme.secondaryText)
                            }
                            .padding(16)
                        }
                    }
                }
                .padding(.horizontal, 16)
            }
        }
        .navigationTitle("关于")
        .navigationBarTitleDisplayMode(.inline)
    }
}

struct ShareSheetRepresentable: UIViewControllerRepresentable {
    let items: [Any]

    func makeUIViewController(context: Context) -> UIActivityViewController {
        UIActivityViewController(activityItems: items, applicationActivities: nil)
    }

    func updateUIViewController(_ uiViewController: UIActivityViewController, context: Context) {}
}
