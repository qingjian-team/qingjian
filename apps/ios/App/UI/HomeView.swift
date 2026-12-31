import SwiftUI

/// 青简 iOS 宿主 App 主界面，信息架构与竹青视觉同安卓首页。
struct HomeView: View {
    @EnvironmentObject private var store: AppStore
    @State private var searchText = ""
    @State private var tryText = ""
    @State private var showingLearningLangPicker = false

    var body: some View {
        NavigationStack(path: $store.navigationPath) {
            ZStack {
                AppTheme.background.ignoresSafeArea()
                ScrollView {
                    VStack(spacing: 18) {
                        if !searchText.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
                            searchResultsSection
                        } else {
                            statusOrSetupSection
                            todayStatsRow
                            learningSection
                            typingSection
                            clipboardSection
                            onlineServicesSection
                            dataAndAboutSection
                        }
                    }
                    .padding(.horizontal, 16)
                    .padding(.top, 8)
                    .padding(.bottom, 28)
                }
            }
            .navigationTitle("青简")
            .navigationBarTitleDisplayMode(.large)
            .searchable(text: $searchText, placement: .navigationBarDrawer(displayMode: .always), prompt: "搜索设置项")
            .navigationDestination(for: AppRoute.self) { route in
                destinationView(for: route)
            }
            .confirmationDialog("选择学习语言", isPresented: $showingLearningLangPicker, titleVisibility: .visible) {
                ForEach(SharedStore.learningLanguageOptions, id: \.key) { opt in
                    Button(opt.key == SharedStore.learningLanguage ? "✓ \(opt.name)" : opt.name) {
                        SharedStore.learningLanguage = opt.key
                        store.notifyChanged()
                    }
                }
                Button("取消", role: .cancel) {}
            } message: {
                Text("打中文时在候选词下面显示对应外语译词，并自动积累生词本")
            }
            .onAppear {
                store.refreshSummary()
            }
        }
        .tint(AppTheme.brand)
        .preferredColorScheme(store.preferredColorScheme)
    }

    // MARK: - 搜索结果

    private var searchResultsSection: some View {
        let hits = store.search(searchText)
        return Group {
            if hits.isEmpty {
                QJCard {
                    Text("没有找到「\(searchText.trimmingCharacters(in: .whitespacesAndNewlines))」相关的设置项")
                        .font(.subheadline)
                        .foregroundStyle(AppTheme.secondaryText)
                }
            } else {
                QJCard(padding: 0) {
                    VStack(spacing: 0) {
                        ForEach(Array(hits.enumerated()), id: \.element.id) { idx, item in
                            if idx > 0 {
                                Divider().padding(.leading, 16)
                            }
                            Button {
                                searchText = ""
                                if let route = item.route {
                                    store.navigate(to: route, highlight: item.title)
                                } else if item.title == "学习语言" {
                                    showingLearningLangPicker = true
                                }
                            } label: {
                                HStack {
                                    VStack(alignment: .leading, spacing: 3) {
                                        Text(item.title)
                                            .font(.body)
                                            .foregroundStyle(AppTheme.primaryText)
                                        Text("\(item.pageTitle) · \(item.note)")
                                            .font(.caption)
                                            .foregroundStyle(AppTheme.secondaryText)
                                            .lineLimit(2)
                                    }
                                    Spacer()
                                    Image(systemName: "chevron.right")
                                        .font(.caption.weight(.semibold))
                                        .foregroundStyle(AppTheme.faintText)
                                }
                                .padding(.horizontal, 16)
                                .padding(.vertical, 12)
                                .contentShape(Rectangle())
                            }
                            .buttonStyle(.plain)
                        }
                    }
                }
            }
        }
    }

    // MARK: - 顶部启用引导 / 状态卡

    @ViewBuilder
    private var statusOrSetupSection: some View {
        if !store.isKeyboardEnabled {
            setupCard
        } else {
            activeStatusCard
        }
    }

    private var setupCard: some View {
        QJCard(padding: 16) {
            VStack(alignment: .leading, spacing: 14) {
                HStack(spacing: 12) {
                    QJBrandBadge(size: 46)
                    VStack(alignment: .leading, spacing: 3) {
                        Text("把青简加进系统键盘")
                            .font(.headline)
                            .foregroundStyle(AppTheme.primaryText)
                        Text("打字、词库、学习数据都只在这台手机上")
                            .font(.caption)
                            .foregroundStyle(AppTheme.secondaryText)
                    }
                }

                Divider()

                setupStepRow(
                    step: 1,
                    done: store.isKeyboardEnabled,
                    title: "在系统设置里添加青简键盘",
                    subtitle: "设置 → 通用 → 键盘 → 键盘 → 添加新键盘 → 青简",
                    actionTitle: "去设置"
                ) {
                    store.openSystemSettings()
                }

                setupStepRow(
                    step: 2,
                    done: store.hasFullAccess,
                    title: "开启「允许完全访问」（可选）",
                    subtitle: "不开也能打字；同步设置、云翻译、语音输入与剪贴板图片要用到",
                    actionTitle: "去开启"
                ) {
                    store.openSystemSettings()
                }

                Button("已经添加好了") {
                    store.confirmKeyboardSetup()
                }
                .font(.subheadline.weight(.medium))
                .foregroundStyle(AppTheme.brand)
                .frame(maxWidth: .infinity)

                #if DEBUG
                Button {
                    store.navigate(to: .playground)
                } label: {
                    HStack {
                        Image(systemName: "keyboard")
                        Text("先在内置试打区体验青简键盘")
                            .font(.subheadline.weight(.medium))
                        Spacer()
                        Image(systemName: "chevron.right")
                            .font(.caption.weight(.semibold))
                    }
                    .foregroundStyle(AppTheme.brand)
                    .padding(.horizontal, 12)
                    .padding(.vertical, 10)
                    .background(
                        RoundedRectangle(cornerRadius: 12, style: .continuous)
                            .fill(AppTheme.brandSoft)
                    )
                }
                .buttonStyle(.plain)
                #endif
            }
        }
    }

    private func setupStepRow(
        step: Int,
        done: Bool,
        title: String,
        subtitle: String,
        actionTitle: String,
        action: @escaping () -> Void
    ) -> some View {
        HStack(spacing: 12) {
            ZStack {
                Circle()
                    .fill(done ? AppTheme.brand : AppTheme.brandSoft)
                    .frame(width: 26, height: 26)
                if done {
                    Image(systemName: "checkmark")
                        .font(.caption.weight(.bold))
                        .foregroundStyle(.white)
                } else {
                    Text("\(step)")
                        .font(.caption.weight(.bold))
                        .foregroundStyle(AppTheme.brand)
                }
            }
            VStack(alignment: .leading, spacing: 2) {
                Text(title)
                    .font(.subheadline.weight(.medium))
                    .foregroundStyle(AppTheme.primaryText)
                Text(subtitle)
                    .font(.caption)
                    .foregroundStyle(AppTheme.secondaryText)
            }
            Spacer(minLength: 6)
            if !done {
                Button(actionTitle, action: action)
                    .font(.caption.weight(.semibold))
                    .foregroundStyle(.white)
                    .padding(.horizontal, 12)
                    .padding(.vertical, 6)
                    .background(Capsule().fill(AppTheme.brand))
            }
        }
    }

    private var activeStatusCard: some View {
        QJCard(padding: 16) {
            VStack(alignment: .leading, spacing: 12) {
                HStack(spacing: 12) {
                    QJBrandBadge(size: 40)
                    VStack(alignment: .leading, spacing: 2) {
                        Text("青简已启用")
                            .font(.headline)
                            .foregroundStyle(AppTheme.primaryText)
                        Text(store.hasFullAccess
                             ? "\(store.currentLayoutShortName) · 已允许完全访问"
                             : "\(store.currentLayoutShortName) · 开启完全访问后才能同步设置")
                            .font(.caption)
                            .foregroundStyle(AppTheme.secondaryText)
                    }
                    Spacer()
                    #if DEBUG
                    Button("内置试打") {
                        store.navigate(to: .playground)
                    }
                    .font(.caption.weight(.semibold))
                    .foregroundStyle(AppTheme.brand)
                    .padding(.horizontal, 11)
                    .padding(.vertical, 6)
                    .background(Capsule().fill(AppTheme.brandSoft))
                    #endif
                }

                TextField("点这里调用系统键盘试打几个字…", text: $tryText, axis: .vertical)
                    .lineLimit(1...3)
                    .font(.subheadline)
                    .padding(.horizontal, 12)
                    .padding(.vertical, 10)
                    .background(
                        RoundedRectangle(cornerRadius: 14, style: .continuous)
                            .fill(AppTheme.fieldFill)
                    )

                if !store.hasFullAccess {
                    Button {
                        store.openSystemSettings()
                    } label: {
                        HStack(spacing: 6) {
                            Image(systemName: "exclamationmark.circle.fill")
                                .font(.caption)
                            Text("未检测到「允许完全访问」，点此前往系统设置开启")
                                .font(.caption)
                            Spacer()
                            Image(systemName: "chevron.right")
                                .font(.caption2)
                        }
                        .foregroundStyle(AppTheme.fresh)
                    }
                    .buttonStyle(.plain)
                }
            }
        }
    }

    // MARK: - 今日字数快报

    private var todayStatsRow: some View {
        Button {
            store.navigate(to: .stats)
        } label: {
            QJCard(padding: 14) {
                HStack(spacing: 12) {
                    QJIconTile(systemName: "chart.bar.fill", color: AppTheme.tileGreen)
                    Text(todaySummaryText)
                        .font(.body.weight(.medium))
                        .foregroundStyle(AppTheme.primaryText)
                    Spacer()
                    Image(systemName: "chevron.right")
                        .font(.caption.weight(.semibold))
                        .foregroundStyle(AppTheme.faintText)
                }
            }
        }
        .buttonStyle(.plain)
    }

    private var todaySummaryText: String {
        let countStr = NumberFormatter.localizedString(from: NSNumber(value: store.todayHanzi), number: .decimal)
        if let speed = store.todaySpeed {
            return "今天 \(countStr) 字 · \(Int(speed.rounded())) 字/分"
        }
        return "今天 \(countStr) 字"
    }

    // MARK: - 5 组导航分区

    private var learningSection: some View {
        sectionGroup(title: "学语言") {
            VStack(spacing: 0) {
                entryRow(
                    icon: "character.book.closed.fill",
                    tint: AppTheme.tileTeal,
                    title: "学习语言",
                    detail: store.currentLearningLanguageName
                ) {
                    showingLearningLangPicker = true
                }
                if store.glossaryMissing {
                    Divider().padding(.leading, 58)
                    Button {
                        store.navigate(to: .dictionaries, highlight: "在线下载词库与释义表")
                    } label: {
                        HStack {
                            Text("这门语言的释义表还没装 · 去下载")
                                .font(.subheadline)
                                .foregroundStyle(AppTheme.brand)
                            Spacer()
                            Image(systemName: "arrow.down.circle")
                                .font(.subheadline)
                                .foregroundStyle(AppTheme.brand)
                        }
                        .padding(.leading, 58)
                        .padding(.trailing, 16)
                        .padding(.vertical, 12)
                    }
                    .buttonStyle(.plain)
                }
                Divider().padding(.leading, 58)
                entryRow(
                    icon: "books.vertical.fill",
                    tint: AppTheme.tileTeal,
                    title: "生词本",
                    detail: SharedStore.learningLanguage == "off" || !SharedStore.vocabulary
                        ? "不记录"
                        : "\(NumberFormatter.localizedString(from: NSNumber(value: store.vocabSeen), number: .decimal)) 个"
                ) {
                    store.navigate(to: .vocabulary)
                }
                Divider().padding(.leading, 58)
                entryRow(
                    icon: "chart.xyaxis.line",
                    tint: AppTheme.tileGreen,
                    title: "输入统计",
                    detail: ""
                ) {
                    store.navigate(to: .stats)
                }
            }
        }
    }

    private var typingSection: some View {
        sectionGroup(title: "打字") {
            VStack(spacing: 0) {
                entryRow(icon: "pencil.line", tint: AppTheme.tileGray, title: "输入", detail: store.currentLayoutShortName) {
                    store.navigate(to: .input)
                }
                Divider().padding(.leading, 58)
                entryRow(icon: "slider.horizontal.3", tint: AppTheme.tileGreen, title: "候选", detail: SharedStore.traditional ? "繁体" : "") {
                    store.navigate(to: .candidates)
                }
                Divider().padding(.leading, 58)
                entryRow(icon: "keyboard.fill", tint: AppTheme.tileBlue, title: "键盘", detail: "\(SharedStore.heightPercent)%") {
                    store.navigate(to: .keyboard)
                }
                Divider().padding(.leading, 58)
                entryRow(
                    icon: "paintpalette.fill",
                    tint: AppTheme.tilePink,
                    title: "外观",
                    detail: "\(store.currentThemeName) · \(store.currentAppearanceName)"
                ) {
                    store.navigate(to: .appearance)
                }
                Divider().padding(.leading, 58)
                entryRow(icon: "text.book.closed.fill", tint: AppTheme.tileOrange, title: "词库", detail: "") {
                    store.navigate(to: .dictionaries)
                }
            }
        }
    }

    private var clipboardSection: some View {
        QJCard(padding: 0) {
            VStack(spacing: 0) {
                entryRow(
                    icon: "doc.on.clipboard.fill",
                    tint: AppTheme.tileAmber,
                    title: "剪贴板",
                    detail: SharedStore.recordClipboard ? "\(SharedStore.clipboardLimit) 条" : "关"
                ) {
                    store.navigate(to: .clipboard)
                }
                Divider().padding(.leading, 58)
                entryRow(
                    icon: "wifi",
                    tint: AppTheme.tileAmber,
                    title: "局域网同步",
                    detail: SharedStore.clipboardSyncEnabled ? "开" : "关"
                ) {
                    store.navigate(to: .clipboardSync)
                }
            }
        }
    }

    private var onlineServicesSection: some View {
        sectionGroup(title: "联网服务") {
            VStack(spacing: 0) {
                entryRow(
                    icon: "cloud.fill",
                    tint: AppTheme.tileSky,
                    title: "云端大模型",
                    detail: SecretStore.hasCloudApiKey ? "已设置" : "未设置"
                ) {
                    store.navigate(to: .cloud)
                }
                Divider().padding(.leading, 58)
                entryRow(
                    icon: "mic.fill",
                    tint: AppTheme.tileRed,
                    title: "语音识别",
                    detail: SharedStore.voiceProvider == "volcengine"
                        ? (SecretStore.hasVoiceApiKey ? "火山引擎" : "未填密钥")
                        : "系统语音"
                ) {
                    store.navigate(to: .voice)
                }
            }
        }
    }

    private var dataAndAboutSection: some View {
        QJCard(padding: 0) {
            VStack(spacing: 0) {
                entryRow(icon: "externaldrive.fill", tint: AppTheme.tileMuted, title: "数据与日志", detail: "") {
                    store.navigate(to: .data)
                }
                Divider().padding(.leading, 58)
                entryRow(icon: "info.circle.fill", tint: AppTheme.tileMuted, title: "关于青简", detail: "") {
                    store.navigate(to: .about)
                }
            }
        }
    }

    // MARK: - 通用组与行组件

    private func sectionGroup<Content: View>(title: String, @ViewBuilder content: @escaping () -> Content) -> some View {
        VStack(alignment: .leading, spacing: 8) {
            Text(title)
                .font(.footnote.weight(.semibold))
                .foregroundStyle(AppTheme.secondaryText)
                .padding(.horizontal, 8)
            QJCard(padding: 0) {
                content()
            }
        }
    }

    private func entryRow(
        icon: String,
        tint: Color,
        title: String,
        detail: String,
        action: @escaping () -> Void
    ) -> some View {
        Button(action: action) {
            HStack(spacing: 12) {
                QJIconTile(systemName: icon, color: tint)
                Text(title)
                    .font(.body)
                    .foregroundStyle(AppTheme.primaryText)
                Spacer(minLength: 8)
                if !detail.isEmpty {
                    Text(detail)
                        .font(.subheadline)
                        .foregroundStyle(AppTheme.secondaryText)
                        .lineLimit(1)
                }
                Image(systemName: "chevron.right")
                    .font(.caption.weight(.semibold))
                    .foregroundStyle(AppTheme.faintText)
            }
            .padding(.horizontal, 16)
            .frame(minHeight: 54)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
    }

    // MARK: - 二级页路由

    @ViewBuilder
    private func destinationView(for route: AppRoute) -> some View {
        switch route {
        case .vocabulary: VocabularySwiftUIView()
        case .stats: StatsSwiftUIView()
        case .input: InputSettingsView()
        case .candidates: CandidatesSettingsView()
        case .keyboard: KeyboardSettingsView()
        case .appearance: AppearanceSettingsView()
        case .dictionaries: DictionariesSwiftUIView()
        case .clipboard: ClipboardSettingsView()
        case .clipboardSync: ClipboardSyncSwiftUIView()
        case .cloud: CloudSettingsSwiftUIView()
        case .voice: VoiceSettingsSwiftUIView()
        case .data: DataSettingsView()
        case .about: AboutView()
        #if DEBUG
        case .playground: PlaygroundView()
        #endif
        }
    }
}
