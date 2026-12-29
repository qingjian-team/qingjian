import SwiftUI
import UniformTypeIdentifiers

/// 「输入」设置页。
struct InputSettingsView: View {
    @EnvironmentObject private var store: AppStore

    @State private var schemePage = SchemeStore.fallbackPage
    @State private var showingSchemeImporter = false
    @State private var schemeStatusMessage: String?
    @State private var pendingDeleteScheme: (id: String, label: String, isShuangpin: Bool)?

    private let layoutTiles: [(key: String, badge: String, title: String)] = [
        ("QWERTY", "QW", "全键盘"),
        ("FOURTEEN_KEY", "14", "14 键"),
        ("NINE_KEY", "9", "九宫格"),
        ("SHUANGPIN", "双", "双拼"),
        ("WUBI", "五", "五笔"),
        ("ZHUYIN", "ㄅ", "注音"),
        ("STROKE", "笔", "笔画"),
    ]

    var body: some View {
        let _ = store.revision
        Form {
            Section {
                LazyVGrid(columns: Array(repeating: GridItem(.flexible(), spacing: 8), count: 3), spacing: 8) {
                    ForEach(layoutTiles, id: \.key) { tile in
                        let selected = SharedStore.keyboardLayout == tile.key
                        Button {
                            SharedStore.keyboardLayout = tile.key
                            store.notifyChanged()
                        } label: {
                            VStack(spacing: 4) {
                                Text(tile.badge)
                                    .font(.system(size: 17, weight: .bold, design: .rounded))
                                    .foregroundStyle(selected ? .white : AppTheme.primaryText)
                                Text(tile.title)
                                    .font(.caption.weight(.medium))
                                    .foregroundStyle(selected ? .white.opacity(0.92) : AppTheme.secondaryText)
                            }
                            .frame(maxWidth: .infinity)
                            .padding(.vertical, 10)
                            .background(
                                RoundedRectangle(cornerRadius: 12, style: .continuous)
                                    .fill(selected ? AppTheme.brand : AppTheme.fieldFill)
                            )
                        }
                        .buttonStyle(.plain)
                    }
                }
                .padding(.vertical, 4)

                Picker("默认输入语言", selection: binding(get: { SharedStore.language }, set: { SharedStore.language = $0 })) {
                    ForEach(SharedStore.languageOptions, id: \.key) { opt in
                        Text(opt.name).tag(opt.key)
                    }
                }

                Picker("配对切换语言", selection: binding(get: { SharedStore.languagePartner }, set: { SharedStore.languagePartner = $0 })) {
                    ForEach(SharedStore.languageOptions, id: \.key) { opt in
                        Text(opt.name).tag(opt.key)
                    }
                }

                if SharedStore.keyboardLayout == "SHUANGPIN" {
                    Picker("双拼方案", selection: binding(get: { SharedStore.shuangpinScheme }, set: { SharedStore.shuangpinScheme = $0 })) {
                        ForEach(schemePage.shuangpin) { s in
                            Text(s.label).tag(s.id)
                        }
                    }
                    Toggle("输入时显示按键", isOn: binding(get: { SharedStore.shuangpinRawPreedit }, set: { SharedStore.shuangpinRawPreedit = $0 }))
                    Toggle("键上显示声韵母", isOn: binding(get: { SharedStore.shuangpinHints }, set: { SharedStore.shuangpinHints = $0 }))

                    ForEach(schemePage.shuangpin.filter(\.removable)) { item in
                        customSchemeRow(item, isShuangpin: true)
                    }
                    Button {
                        showingSchemeImporter = true
                    } label: {
                        Label("导入自定义双拼方案（.toml / .zip）", systemImage: "square.and.arrow.down")
                    }
                }

                if SharedStore.keyboardLayout == "WUBI" {
                    Picker("形码方案", selection: binding(get: { SharedStore.codeScheme }, set: { SharedStore.codeScheme = $0 })) {
                        ForEach(schemePage.code) { s in
                            Text(s.label).tag(s.id)
                        }
                    }
                    Toggle("形码拼音混输", isOn: binding(get: { SharedStore.wubiMixed }, set: { SharedStore.wubiMixed = $0 }))
                    Toggle("空码续输自动清码", isOn: binding(get: { SharedStore.wubiClearOnEmpty }, set: { SharedStore.wubiClearOnEmpty = $0 }))

                    ForEach(schemePage.code.filter(\.removable)) { item in
                        customSchemeRow(item, isShuangpin: false)
                    }
                    Button {
                        showingSchemeImporter = true
                    } label: {
                        Label("导入自定义形码方案（.zip / 文件夹）", systemImage: "square.and.arrow.down")
                    }
                }
            } header: {
                Text("中文输入方案")
            } footer: {
                if let msg = schemeStatusMessage, !msg.isEmpty {
                    Text(msg)
                        .foregroundStyle(msg.hasPrefix("导入失败") || msg.hasPrefix("删除失败") ? AppTheme.danger : AppTheme.brand)
                } else if SharedStore.keyboardLayout == "SHUANGPIN" {
                    Text("与桌面端共用 scheme.toml 格式，可导入单个 .toml 或包含它的 .zip 压缩包。")
                } else if SharedStore.keyboardLayout == "WUBI" {
                    Text("与桌面端共用方案目录格式，可导入含 scheme.toml 与码表（.tsv / .qj）的 .zip、文件夹或同时多选两个文件。")
                }
            }

            Section("拼音") {
                Toggle("拼写纠错", isOn: binding(get: { SharedStore.spellingCorrection }, set: { SharedStore.spellingCorrection = $0 }))
                Toggle("常见错音容错", isOn: binding(get: { SharedStore.misreadingCorrection }, set: { SharedStore.misreadingCorrection = $0 }))
                Toggle("零声母简写", isOn: binding(get: { SharedStore.zeroInitialAbbreviation }, set: { SharedStore.zeroInitialAbbreviation = $0 }))
                Toggle("整段确认后上屏", isOn: binding(get: { SharedStore.holdSelections }, set: { SharedStore.holdSelections = $0 }))
                NavigationLink {
                    FuzzyRulesSwiftUIView()
                } label: {
                    HStack {
                        Text("模糊音")
                        Spacer()
                        let n = SharedStore.fuzzyRules.count
                        Text(n == 0 ? "不用" : "开了 \(n) 条")
                            .foregroundStyle(AppTheme.secondaryText)
                    }
                }
            }

            Section("英文键盘") {
                Toggle("英文键盘给候选", isOn: binding(get: { SharedStore.englishCandidates }, set: { SharedStore.englishCandidates = $0 }))
            }

            Section("标点") {
                Toggle("中文用全角标点", isOn: binding(get: { SharedStore.fullWidthPunct }, set: { SharedStore.fullWidthPunct = $0 }))
                Toggle("成对符号自动补全", isOn: binding(get: { SharedStore.pairPunctuation }, set: { SharedStore.pairPunctuation = $0 }))
                Toggle("英文键盘也补全", isOn: binding(get: { SharedStore.englishPairPunctuation }, set: { SharedStore.englishPairPunctuation = $0 }))
                    .disabled(!SharedStore.pairPunctuation)
            }
        }
        .navigationTitle("输入")
        .navigationBarTitleDisplayMode(.inline)
        .onAppear {
            schemePage = SchemeStore.query()
        }
        .fileImporter(
            isPresented: $showingSchemeImporter,
            allowedContentTypes: [.item, .folder],
            allowsMultipleSelection: true
        ) { result in
            switch result {
            case .success(let urls):
                if let page = SchemeStore.importURLs(urls) {
                    schemePage = page
                    if !page.message.isEmpty {
                        schemeStatusMessage = page.message
                    }
                    if let importedId = page.imported_id {
                        if page.imported_kind == "shuangpin" {
                            SharedStore.shuangpinScheme = importedId
                        } else if page.imported_kind == "code" {
                            SharedStore.codeScheme = importedId
                        }
                    }
                    store.notifyChanged()
                } else {
                    schemeStatusMessage = "导入失败：无法读取或解压所选文件"
                }
            case .failure(let error):
                schemeStatusMessage = "选择文件失败：\(error.localizedDescription)"
            }
        }
        .confirmationDialog(
            "删除「\(pendingDeleteScheme?.label ?? "")」？",
            isPresented: Binding(
                get: { pendingDeleteScheme != nil },
                set: { if !$0 { pendingDeleteScheme = nil } }
            ),
            titleVisibility: .visible
        ) {
            Button("删除", role: .destructive) {
                guard let target = pendingDeleteScheme else { return }
                pendingDeleteScheme = nil
                if target.isShuangpin && SharedStore.shuangpinScheme == target.id {
                    SharedStore.shuangpinScheme = "xiaohe"
                } else if !target.isShuangpin && SharedStore.codeScheme == target.id {
                    SharedStore.codeScheme = "wubi86"
                }
                let page = SchemeStore.remove(id: target.id)
                schemePage = page
                if !page.message.isEmpty {
                    schemeStatusMessage = page.message
                }
                store.notifyChanged()
            }
            Button("取消", role: .cancel) {
                pendingDeleteScheme = nil
            }
        } message: {
            Text("删除后如正使用该方案，将切回默认方案。")
        }
    }

    @ViewBuilder
    private func customSchemeRow(_ item: SchemeStore.Item, isShuangpin: Bool) -> some View {
        let meta = [item.id, item.author, item.license].filter { !$0.isEmpty }.joined(separator: " · ")
        HStack {
            VStack(alignment: .leading, spacing: 2) {
                Text(item.label)
                if !meta.isEmpty {
                    Text(meta)
                        .font(.caption)
                        .foregroundStyle(AppTheme.secondaryText)
                }
            }
            Spacer()
            Button("删除", role: .destructive) {
                pendingDeleteScheme = (item.id, item.label, isShuangpin)
            }
            .font(.subheadline)
            .buttonStyle(.borderless)
        }
        .swipeActions(edge: .trailing) {
            Button("删除", role: .destructive) {
                pendingDeleteScheme = (item.id, item.label, isShuangpin)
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

/// 模糊音多选页。
struct FuzzyRulesSwiftUIView: View {
    @EnvironmentObject private var store: AppStore

    var body: some View {
        let _ = store.revision
        let active = Set(SharedStore.fuzzyRules)
        List {
            ForEach(SharedStore.fuzzyRuleOptions, id: \.key) { rule in
                Button {
                    var set = Set(SharedStore.fuzzyRules)
                    if set.contains(rule.key) {
                        set.remove(rule.key)
                    } else {
                        set.insert(rule.key)
                    }
                    SharedStore.fuzzyRules = SharedStore.fuzzyRuleOptions.map(\.key).filter { set.contains($0) }
                    store.notifyChanged()
                } label: {
                    HStack {
                        Text(rule.name)
                            .foregroundStyle(AppTheme.primaryText)
                        Spacer()
                        if active.contains(rule.key) {
                            Image(systemName: "checkmark")
                                .foregroundStyle(AppTheme.brand)
                                .font(.body.weight(.semibold))
                        }
                    }
                }
            }
        }
        .navigationTitle("模糊音")
        .navigationBarTitleDisplayMode(.inline)
    }
}

/// 「候选」设置页。
struct CandidatesSettingsView: View {
    @EnvironmentObject private var store: AppStore

    var body: some View {
        let _ = store.revision
        Form {
            Section("候选条") {
                Toggle("繁体输出", isOn: binding(get: { SharedStore.traditional }, set: { SharedStore.traditional = $0 }))
                Picker("繁体字形", selection: binding(get: { SharedStore.traditionalVariant }, set: { SharedStore.traditionalVariant = $0 })) {
                    ForEach(SharedStore.traditionalVariantOptions, id: \.key) { opt in
                        Text(opt.name).tag(opt.key)
                    }
                }
                Toggle("上屏后联想", isOn: binding(get: { SharedStore.followUps }, set: { SharedStore.followUps = $0 }))
                Toggle("候选差异字高亮", isOn: binding(get: { SharedStore.candidateDiffHighlight }, set: { SharedStore.candidateDiffHighlight = $0 }))
            }

            Section("候选后面") {
                countPicker("emoji", get: { SharedStore.emojiCount }, set: { SharedStore.emojiCount = $0 })
                countPicker("颜文字", get: { SharedStore.kaomojiCount }, set: { SharedStore.kaomojiCount = $0 })
                countPicker("符号", get: { SharedStore.symbolsCount }, set: { SharedStore.symbolsCount = $0 })
            }

            Section("排序") {
                Toggle("学习输入习惯", isOn: binding(get: { SharedStore.learning }, set: { SharedStore.learning = $0 }))
            }

            Section("英文词") {
                Toggle("打拼音时也给英文词", isOn: binding(get: { SharedStore.englishInChinese }, set: { SharedStore.englishInChinese = $0 }))
                Stepper(
                    "英文候选最多 \(SharedStore.englishMaxInChinese) 个",
                    value: binding(get: { SharedStore.englishMaxInChinese }, set: { SharedStore.englishMaxInChinese = $0 }),
                    in: 1...4
                )
                .disabled(!SharedStore.englishInChinese)
                Stepper(
                    "英文词从第 \(SharedStore.englishMinPosition) 位排",
                    value: binding(get: { SharedStore.englishMinPosition }, set: { SharedStore.englishMinPosition = $0 }),
                    in: 1...9
                )
                .disabled(!SharedStore.englishInChinese)
                Toggle("中文排在英文词前面", isOn: binding(get: { SharedStore.chineseFirst }, set: { SharedStore.chineseFirst = $0 }))
                    .disabled(!SharedStore.englishInChinese)
            }
        }
        .navigationTitle("候选")
        .navigationBarTitleDisplayMode(.inline)
    }

    private func countPicker(_ title: String, get: @escaping () -> Int, set: @escaping (Int) -> Void) -> some View {
        Picker(title, selection: binding(get: get, set: set)) {
            Text("不显示").tag(0)
            ForEach(1...3, id: \.self) { n in
                Text("最多 \(n) 个").tag(n)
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

/// 「键盘」设置页（带 iOS 平台限制的说明）。
struct KeyboardSettingsView: View {
    @EnvironmentObject private var store: AppStore

    var body: some View {
        let _ = store.revision
        Form {
            Section("尺寸") {
                VStack(alignment: .leading, spacing: 6) {
                    HStack {
                        Text("键盘高度")
                        Spacer()
                        Text("\(SharedStore.heightPercent)%")
                            .foregroundStyle(AppTheme.secondaryText)
                            .monospacedDigit()
                    }
                    Slider(
                        value: Binding(
                            get: { Double(SharedStore.heightPercent) },
                            set: { val in
                                SharedStore.heightPercent = Int(val.rounded())
                                store.notifyChanged()
                            }
                        ),
                        in: 70...150,
                        step: 1
                    )
                }
            }

            Section {
                VStack(alignment: .leading, spacing: 8) {
                    Text("按键震动")
                    Picker("按键震动", selection: binding(get: { SharedStore.hapticLevel }, set: { SharedStore.hapticLevel = $0 })) {
                        ForEach(SharedStore.hapticLevelOptions, id: \.level) { opt in
                            Text(opt.name).tag(opt.level)
                        }
                    }
                    .pickerStyle(.segmented)
                }

                VStack(alignment: .leading, spacing: 8) {
                    Text("键面字号")
                    Picker("键面字号", selection: binding(get: { SharedStore.keyTextSize }, set: { SharedStore.keyTextSize = $0 })) {
                        ForEach(SharedStore.textSizeOptions, id: \.key) { opt in
                            Text(opt.name).tag(opt.key)
                        }
                    }
                    .pickerStyle(.segmented)
                }

                Toggle("按键气泡", isOn: binding(get: { SharedStore.keyPopup }, set: { SharedStore.keyPopup = $0 }))
                Toggle(isOn: binding(get: { SharedStore.showPeriodKey }, set: { SharedStore.showPeriodKey = $0 })) {
                    VStack(alignment: .leading, spacing: 2) {
                        Text("空格旁显示句号键")
                        Text("全键盘空格右侧放句号键；关掉后空格变宽，减少误触")
                            .font(.caption)
                            .foregroundStyle(AppTheme.secondaryText)
                    }
                }

                Picker("常用手布局", selection: binding(get: { SharedStore.arrangement }, set: { SharedStore.arrangement = $0 })) {
                    ForEach(SharedStore.arrangementOptions, id: \.key) { opt in
                        Text(opt.name).tag(opt.key)
                    }
                }

                NavigationLink {
                    SymbolListEditorView(mode: .nineKey)
                } label: {
                    HStack {
                        Text("九宫格左侧标点")
                        Spacer()
                        let custom = SharedStore.parseSymbolListJson(SharedStore.nineKeyPunctJson)
                        Text(custom.isEmpty ? "默认" : custom.prefix(4).joined())
                            .foregroundStyle(AppTheme.secondaryText)
                    }
                }

                NavigationLink {
                    SymbolListEditorView(mode: .commonSymbols)
                } label: {
                    HStack {
                        Text("常用符号")
                        Spacer()
                        let custom = SharedStore.parseSymbolListJson(SharedStore.commonSymbolsJson)
                        let summary = !custom.isEmpty
                            ? "自定义 \(custom.count) 个"
                            : (SharedStore.pinCommonSymbols ? "固定顺序" : "自动")
                        Text(summary)
                            .foregroundStyle(AppTheme.secondaryText)
                    }
                }
            } header: {
                Text("按键")
            } footer: {
                Text("按常用手调整面板返回与符号分类位置：左手便捷放左侧，右手便捷镜像到右侧。")
            }

            Section {
                Toggle("上滑输入角标", isOn: binding(get: { SharedStore.flickSymbols }, set: { SharedStore.flickSymbols = $0 }))
                Toggle(isOn: binding(get: { SharedStore.flickDownEdit }, set: { SharedStore.flickDownEdit = $0 })) {
                    VStack(alignment: .leading, spacing: 2) {
                        Text("下滑快捷编辑")
                        Text("非组句时在 z / x / c / v 上往下划，快速执行全选、剪切、复制、粘贴")
                            .font(.caption)
                            .foregroundStyle(AppTheme.secondaryText)
                    }
                }
                Toggle("长按出大写", isOn: binding(get: { SharedStore.longPressUpper }, set: { SharedStore.longPressUpper = $0 }))
                Toggle("上划删除键清空", isOn: binding(get: { SharedStore.flickClear }, set: { SharedStore.flickClear = $0 }))
                Toggle("下滑删除整行", isOn: binding(get: { SharedStore.flickDeleteLine }, set: { SharedStore.flickDeleteLine = $0 }))
                Toggle("左划删除一个词", isOn: binding(get: { SharedStore.flickDeleteWord }, set: { SharedStore.flickDeleteWord = $0 }))
                Toggle(isOn: binding(get: { SharedStore.flickDeleteByCharChinese }, set: { SharedStore.flickDeleteByCharChinese = $0 })) {
                    VStack(alignment: .leading, spacing: 2) {
                        Text("拖删时中文逐字")
                        Text("开着组句一格退一音节，关着退一字母；已上屏汉字总是一格一字")
                            .font(.caption)
                            .foregroundStyle(AppTheme.secondaryText)
                    }
                }
                Toggle(isOn: binding(get: { SharedStore.flickDeleteByCharEnglish }, set: { SharedStore.flickDeleteByCharEnglish = $0 })) {
                    VStack(alignment: .leading, spacing: 2) {
                        Text("拖删时英文逐字")
                        Text("开着英文与数字一格退一字母，关着一格退一词")
                            .font(.caption)
                            .foregroundStyle(AppTheme.secondaryText)
                    }
                }
                Toggle("空格滑动移动光标", isOn: binding(get: { SharedStore.spaceCursor }, set: { SharedStore.spaceCursor = $0 }))
                Toggle("长按空格说话", isOn: binding(get: { SharedStore.voiceHoldSpace }, set: { SharedStore.voiceHoldSpace = $0 }))
                Toggle("换语言时保留中文", isOn: binding(get: { SharedStore.keepChinese }, set: { SharedStore.keepChinese = $0 }))
            } header: {
                Text("手势")
            } footer: {
                Text("在删除键上按住左拖可按格删词、右滑逐格放回；受 iOS 键盘扩展 48 MB 内存限制，滑行全词库检索与悬浮游戏键盘不在 iOS 端开启。")
            }
        }
        .navigationTitle("键盘")
        .navigationBarTitleDisplayMode(.inline)
    }

    private func binding<T>(get: @escaping () -> T, set: @escaping (T) -> Void) -> Binding<T> {
        Binding(get: get, set: { val in
            set(val)
            store.notifyChanged()
        })
    }
}

/// 九宫格左侧标点（#1017）与常用符号（#1198）自定义编辑页。
struct SymbolListEditorView: View {
    enum Mode {
        case nineKey
        case commonSymbols
    }

    let mode: Mode
    @EnvironmentObject private var store: AppStore
    @State private var inputText = ""
    @State private var showResetConfirm = false

    private var preset: SharedStore.SymbolPreset {
        mode == .nineKey ? SharedStore.nineKeyPreset : SharedStore.commonSymbolsPreset
    }

    private var customItems: [String] {
        SharedStore.parseSymbolListJson(
            mode == .nineKey ? SharedStore.nineKeyPunctJson : SharedStore.commonSymbolsJson
        )
    }

    private var currentItems: [String] {
        customItems.isEmpty ? preset.defaults : customItems
    }

    private func save(_ items: [String]) {
        let encoded = SharedStore.encodeSymbolListJson(items)
        if mode == .nineKey {
            SharedStore.nineKeyPunctJson = encoded
        } else {
            SharedStore.commonSymbolsJson = encoded
            if encoded != nil {
                SharedStore.pinCommonSymbols = true
            }
        }
        store.notifyChanged()
    }

    private func appendSymbols(_ toAdd: [String]) {
        var next = currentItems
        var seen = Set(next)
        for raw in toAdd {
            if next.count >= preset.max { break }
            let trimmed = raw.trimmingCharacters(in: .whitespacesAndNewlines)
            if !trimmed.isEmpty && seen.insert(trimmed).inserted {
                next.append(trimmed)
            }
        }
        if next != currentItems {
            save(next)
        }
    }

    var body: some View {
        let _ = store.revision
        let items = currentItems
        let hasCustom = !customItems.isEmpty
        Form {
            if mode == .commonSymbols {
                Section {
                    Toggle("固定常用符号顺序", isOn: Binding(
                        get: { SharedStore.pinCommonSymbols || hasCustom },
                        set: { val in
                            SharedStore.pinCommonSymbols = val
                            store.notifyChanged()
                        }
                    ))
                    .disabled(hasCustom)
                } footer: {
                    Text(hasCustom
                        ? "自定义了符号时总是固定"
                        : "「常用」不再按使用次数排，位置不变")
                }
            }

            Section {
                ForEach(Array(items.enumerated()), id: \.element) { idx, sym in
                    HStack {
                        Text("\(idx + 1)")
                            .font(.caption)
                            .foregroundStyle(AppTheme.secondaryText)
                            .frame(width: 24)
                        Text(sym)
                            .font(.title3.weight(.medium))
                        Spacer()
                        Button {
                            var copy = items
                            copy.swapAt(idx, idx - 1)
                            save(copy)
                        } label: {
                            Image(systemName: "arrow.up")
                        }
                        .buttonStyle(.borderless)
                        .disabled(idx == 0)

                        Button {
                            var copy = items
                            copy.swapAt(idx, idx + 1)
                            save(copy)
                        } label: {
                            Image(systemName: "arrow.down")
                        }
                        .buttonStyle(.borderless)
                        .disabled(idx == items.count - 1)

                        Button(role: .destructive) {
                            var copy = items
                            copy.remove(at: idx)
                            save(copy)
                        } label: {
                            Image(systemName: "xmark.circle")
                        }
                        .buttonStyle(.borderless)
                        .disabled(items.count <= 1)
                    }
                }
                .onMove { from, to in
                    var copy = items
                    copy.move(fromOffsets: from, toOffset: to)
                    save(copy)
                }
            } header: {
                Text("当前列表（\(items.count)/\(preset.max)）")
            } footer: {
                Text(mode == .nineKey
                    ? "前 4 个直接显示，其余在左侧栏上下滑动；关掉全角标点时，逗号、句号等显示成半角"
                    : "改过之后「常用」只放这里的符号，按这里的顺序，不再按使用次数排")
            }

            let missing = preset.quick.filter { !items.contains($0) }
            if !missing.isEmpty && items.count < preset.max {
                Section("快捷添加") {
                    LazyVGrid(columns: Array(repeating: GridItem(.flexible(), spacing: 6), count: 6), spacing: 6) {
                        ForEach(missing, id: \.self) { sym in
                            Button {
                                appendSymbols([sym])
                            } label: {
                                Text(sym)
                                    .font(.body)
                                    .frame(maxWidth: .infinity)
                                    .padding(.vertical, 8)
                                    .background(RoundedRectangle(cornerRadius: 8).fill(AppTheme.fieldFill))
                            }
                            .buttonStyle(.plain)
                        }
                    }
                    .padding(.vertical, 4)
                }
            }

            Section("手动添加") {
                HStack {
                    TextField("输入符号（空格分隔多个）", text: $inputText)
                        .textInputAutocapitalization(.never)
                        .disableAutocorrection(true)
                    Button("添加") {
                        let tokens = inputText.split(whereSeparator: \.isWhitespace).map(String.init)
                        appendSymbols(tokens)
                        inputText = ""
                    }
                    .disabled(inputText.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty || items.count >= preset.max)
                }
            }

            if hasCustom || (mode == .commonSymbols && SharedStore.pinCommonSymbols) {
                Section {
                    Button("恢复默认", role: .destructive) {
                        showResetConfirm = true
                    }
                }
            }
        }
        .navigationTitle(mode == .nineKey ? "九宫格左侧标点" : "常用符号")
        .navigationBarTitleDisplayMode(.inline)
        .confirmationDialog("恢复默认顺序？", isPresented: $showResetConfirm, titleVisibility: .visible) {
            Button("恢复默认", role: .destructive) {
                if mode == .nineKey {
                    SharedStore.nineKeyPunctJson = nil
                } else {
                    SharedStore.commonSymbolsJson = nil
                    SharedStore.pinCommonSymbols = false
                }
                store.notifyChanged()
            }
            Button("取消", role: .cancel) {}
        }
    }
}
