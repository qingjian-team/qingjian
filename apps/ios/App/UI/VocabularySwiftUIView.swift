import SwiftUI

/// 「生词本」页（搜索、四档筛选、等级胶囊、切换语种与标熟/删除）。
struct VocabularySwiftUIView: View {
    @EnvironmentObject private var store: AppStore

    private struct VocabWord: Decodable, Identifiable {
        var id: String { word }
        let word: String
        let source: String
        let example: String
        let seen: UInt32
        let committed: UInt32
        let used: UInt32
        let last: String
        let known: Bool
        let fresh: Bool
        let level: String
    }

    private struct VocabPage: Decodable {
        let seen: UInt64
        let familiar: UInt64
        let new_this_week: UInt64
        let levels: [String]
        let matched: UInt64
        let words: [VocabWord]
    }

    private let filterOptions: [(key: String, title: String)] = [
        ("all", "全部"),
        ("fresh", "生词"),
        ("week", "近 7 天"),
        ("known", "认识了"),
    ]

    @State private var searchText = ""
    @State private var filterKey = "all"
    @State private var selectedLevel = ""
    @State private var page = VocabPage(seen: 0, familiar: 0, new_this_week: 0, levels: [], matched: 0, words: [])
    @State private var selectedWord: VocabWord?
    @State private var showingLangPicker = false

    var body: some View {
        let _ = store.revision
        ZStack {
            AppTheme.background.ignoresSafeArea()
            ScrollView {
                VStack(spacing: 14) {
                    if SharedStore.learningLanguage != "off" {
                        QJCard {
                            Toggle(
                                isOn: Binding(
                                    get: { SharedStore.vocabulary },
                                    set: {
                                        SharedStore.vocabulary = $0
                                        store.notifyChanged()
                                    }
                                )
                            ) {
                                VStack(alignment: .leading, spacing: 2) {
                                    Text("记录生词本")
                                        .font(.subheadline.weight(.medium))
                                    Text("把见过的译词和例句记在这台手机上；关掉后译词仍随候选显示")
                                        .font(.caption)
                                        .foregroundStyle(AppTheme.secondaryText)
                                }
                            }
                            .tint(AppTheme.brand)
                        }

                        Picker("筛选", selection: $filterKey) {
                            ForEach(filterOptions, id: \.key) { opt in
                                Text(opt.title).tag(opt.key)
                            }
                        }
                        .pickerStyle(.segmented)
                        .onChange(of: filterKey) { _ in reload(change: nil) }

                        if !page.levels.isEmpty {
                            ScrollView(.horizontal, showsIndicators: false) {
                                HStack(spacing: 8) {
                                    levelChip(title: "全部等级", value: "")
                                    ForEach(page.levels, id: \.self) { lv in
                                        levelChip(title: lv, value: lv)
                                    }
                                }
                            }
                        }
                    }

                    HStack {
                        if SharedStore.learningLanguage == "off" {
                            Text("已关闭学习语言，不会自动记录生词")
                                .font(.subheadline)
                                .foregroundStyle(AppTheme.secondaryText)
                        } else {
                            Text("\(page.matched) 个词 · 已熟 \(page.familiar) · 近 7 天新见 \(page.new_this_week)")
                                .font(.footnote)
                                .foregroundStyle(AppTheme.secondaryText)
                        }
                        Spacer()
                        Button {
                            showingLangPicker = true
                        } label: {
                            HStack(spacing: 3) {
                                Text(store.currentLearningLanguageName)
                                Image(systemName: "chevron.down")
                                    .font(.caption2.weight(.semibold))
                            }
                            .font(.subheadline.weight(.semibold))
                            .foregroundStyle(AppTheme.brand)
                        }
                        .buttonStyle(.plain)
                    }
                    .padding(.horizontal, 4)

                    if page.words.isEmpty {
                        QJCard {
                            VStack(alignment: .leading, spacing: 6) {
                                Text(SharedStore.learningLanguage == "off" ? "未开启学习语言" : "暂无匹配的词")
                                    .font(.headline)
                                    .foregroundStyle(AppTheme.primaryText)
                                Text(SharedStore.learningLanguage == "off"
                                     ? "点右上角选择一门学习语言，日常打中文时就会在候选词下方附带外语译词并沉淀到生词本。"
                                     : "平时用青简打字看到或选中的外语译词会自动积累到这里。")
                                    .font(.subheadline)
                                    .foregroundStyle(AppTheme.secondaryText)
                            }
                        }
                    } else {
                        QJCard(padding: 0) {
                            VStack(spacing: 0) {
                                ForEach(Array(page.words.enumerated()), id: \.element.id) { idx, item in
                                    if idx > 0 {
                                        Divider().padding(.leading, 16)
                                    }
                                    Button {
                                        selectedWord = item
                                    } label: {
                                        wordRow(item)
                                    }
                                    .buttonStyle(.plain)
                                }
                            }
                        }
                        if page.matched > UInt64(page.words.count) {
                            Text("仅显示最近 \(page.words.count) 条，可用顶部搜索框快速定位")
                                .font(.caption)
                                .foregroundStyle(AppTheme.secondaryText)
                        }
                    }
                }
                .padding(16)
            }
        }
        .navigationTitle("生词本")
        .navigationBarTitleDisplayMode(.inline)
        .searchable(text: $searchText, prompt: "搜索词、中文或例句")
        .onChange(of: searchText) { _ in reload(change: nil) }
        .onAppear { reload(change: nil) }
        .confirmationDialog("切换学习语言", isPresented: $showingLangPicker, titleVisibility: .visible) {
            ForEach(SharedStore.learningLanguageOptions, id: \.key) { opt in
                Button(opt.key == SharedStore.learningLanguage ? "✓ \(opt.name)" : opt.name) {
                    SharedStore.learningLanguage = opt.key
                    selectedLevel = ""
                    store.notifyChanged()
                    reload(change: nil)
                }
            }
            Button("取消", role: .cancel) {}
        }
        .confirmationDialog(
            selectedWord?.word ?? "",
            isPresented: Binding(get: { selectedWord != nil }, set: { if !$0 { selectedWord = nil } }),
            titleVisibility: .visible
        ) {
            if let item = selectedWord {
                Button(item.known ? "标为「还不熟」" : "标为「认识了」") {
                    reload(change: ["action": "known", "word": item.word, "known": !item.known])
                    store.refreshSummary()
                }
                Button("从生词本删除", role: .destructive) {
                    reload(change: ["action": "remove", "word": item.word])
                    store.refreshSummary()
                }
            }
            Button("取消", role: .cancel) {}
        } message: {
            if let item = selectedWord {
                Text("\(item.source)\n看到 \(item.seen) 次 · 上屏 \(item.committed) 次 · 直接打出 \(item.used) 次 · 最近 \(item.last)\(item.example.isEmpty ? "" : "\n例句：\(item.example)")")
            }
        }
    }

    private func levelChip(title: String, value: String) -> some View {
        let active = selectedLevel == value
        return Button {
            selectedLevel = value
            reload(change: nil)
        } label: {
            Text(title)
                .font(.caption.weight(active ? .semibold : .regular))
                .foregroundStyle(active ? .white : AppTheme.primaryText)
                .padding(.horizontal, 12)
                .padding(.vertical, 6)
                .background(
                    Capsule().fill(active ? AppTheme.brand : AppTheme.surface)
                )
        }
        .buttonStyle(.plain)
    }

    private func wordRow(_ item: VocabWord) -> some View {
        VStack(alignment: .leading, spacing: 4) {
            HStack(spacing: 6) {
                if item.fresh && !item.known {
                    Circle()
                        .fill(AppTheme.fresh)
                        .frame(width: 6, height: 6)
                }
                Text(item.word)
                    .font(.body.weight(.semibold))
                    .foregroundStyle(AppTheme.primaryText)
                Text(item.source)
                    .font(.subheadline)
                    .foregroundStyle(AppTheme.secondaryText)
                    .lineLimit(1)
                Spacer(minLength: 4)
                if !item.level.isEmpty {
                    Text(item.level)
                        .font(.caption2.weight(.medium))
                        .foregroundStyle(AppTheme.secondaryText)
                        .padding(.horizontal, 6)
                        .padding(.vertical, 2)
                        .background(Capsule().fill(AppTheme.fieldFill))
                }
                if item.known {
                    Text("认识")
                        .font(.caption2.weight(.semibold))
                        .foregroundStyle(AppTheme.brand)
                        .padding(.horizontal, 6)
                        .padding(.vertical, 2)
                        .background(Capsule().fill(AppTheme.brandSoft))
                }
                Text(shortDate(item.last))
                    .font(.caption2)
                    .foregroundStyle(AppTheme.faintText)
                    .monospacedDigit()
            }
            Text(item.example.isEmpty ? "看到 \(item.seen) 次 · 上屏 \(item.committed) 次" : item.example)
                .font(.caption)
                .foregroundStyle(AppTheme.secondaryText)
                .lineLimit(2)
        }
        .padding(.horizontal, 16)
        .padding(.vertical, 12)
        .contentShape(Rectangle())
    }

    private func shortDate(_ iso: String) -> String {
        let parts = iso.split(separator: "-")
        if parts.count == 3 {
            return "\(parts[1])-\(parts[2])"
        }
        return iso
    }

    private func reload(change: [String: Any]?) {
        let lang = SharedStore.learningLanguage
        guard lang != "off",
              let dataDir = SharedStore.bundledDataDirectory()?.path,
              let userDir = SharedStore.userDataDirectory()?.path
        else {
            page = VocabPage(seen: 0, familiar: 0, new_this_week: 0, levels: [], matched: 0, words: [])
            return
        }
        var req: [String: Any] = [
            "language": lang,
            "filter": filterKey,
            "level": selectedLevel,
            "search": searchText,
        ]
        if let change { req["change"] = change }
        guard let reqData = try? JSONSerialization.data(withJSONObject: req),
              let reqJSON = String(data: reqData, encoding: .utf8)
        else { return }

        let ptr: UnsafeMutablePointer<CChar>? = dataDir.withCString { dPtr in
            userDir.withCString { uPtr in
                reqJSON.withCString { rPtr in
                    qj_host_vocabulary_json(dPtr, uPtr, rPtr)
                }
            }
        }
        guard let ptr else { return }
        defer { qj_host_string_free(ptr) }
        let raw = String(cString: ptr)
        if let data = raw.data(using: .utf8),
           let decoded = try? JSONDecoder().decode(VocabPage.self, from: data) {
            page = decoded
        }
    }
}
