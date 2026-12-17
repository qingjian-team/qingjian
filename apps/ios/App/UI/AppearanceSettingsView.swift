import SwiftUI

/// 「外观」设置页：顶部实时预览卡 + 深浅色切换 + 10 套内置主题 2 列配色卡片 + 候选字号。
struct AppearanceSettingsView: View {
    @EnvironmentObject private var store: AppStore
    @Environment(\.colorScheme) private var systemColorScheme
    @State private var themes: [ThemeSwatch] = []

    struct ThemeSwatch: Decodable, Identifiable {
        let id: String
        let name: String
        let dark: Bool
        let board: UInt32
        let strip_bg: UInt32
        let key: UInt32
        let function_key: UInt32
        let brand: UInt32
        let on_brand: UInt32
        let text: UInt32
        let gloss: UInt32
    }

    private var effectiveDark: Bool {
        switch SharedStore.appearanceMode {
        case "light": return false
        case "dark": return true
        default: return systemColorScheme == .dark
        }
    }

    private var activeTheme: ThemeSwatch? {
        themes.first(where: { $0.id == SharedStore.themeId }) ?? themes.first
    }

    var body: some View {
        let _ = store.revision
        ScrollView {
            VStack(spacing: 20) {
                if let activeTheme {
                    QJCard(padding: 12) {
                        ThemeMiniKeyboardPreview(swatch: activeTheme, textScale: CGFloat(SharedStore.textScale), compact: false)
                    }
                }

                VStack(alignment: .leading, spacing: 8) {
                    QJCard(padding: 14) {
                        Picker("深浅色", selection: Binding(
                            get: { SharedStore.appearanceMode },
                            set: { val in
                                SharedStore.appearanceMode = val
                                store.notifyChanged()
                                loadThemes()
                            }
                        )) {
                            ForEach(SharedStore.appearanceModeOptions, id: \.key) { opt in
                                Text(opt.name).tag(opt.key)
                            }
                        }
                        .pickerStyle(.segmented)
                    }
                    Text("键盘与本 App 都按它；樱花、大肥鱼、初音未来、波奇酱为固定浅色主题。")
                        .font(.caption)
                        .foregroundStyle(AppTheme.secondaryText)
                        .padding(.horizontal, 8)
                }

                VStack(alignment: .leading, spacing: 10) {
                    Text("主题")
                        .font(.footnote.weight(.semibold))
                        .foregroundStyle(AppTheme.secondaryText)
                        .padding(.horizontal, 8)
                    LazyVGrid(columns: [GridItem(.flexible(), spacing: 12), GridItem(.flexible(), spacing: 12)], spacing: 12) {
                        ForEach(themes) { swatch in
                            let selected = swatch.id == SharedStore.themeId
                            Button {
                                SharedStore.themeId = swatch.id
                                store.notifyChanged()
                            } label: {
                                VStack(spacing: 8) {
                                    ThemeMiniKeyboardPreview(swatch: swatch, textScale: 0.9, compact: true)
                                    Text(swatch.name)
                                        .font(.subheadline.weight(selected ? .semibold : .regular))
                                        .foregroundStyle(selected ? AppTheme.brand : AppTheme.primaryText)
                                }
                                .padding(10)
                                .background(
                                    RoundedRectangle(cornerRadius: 16, style: .continuous)
                                        .fill(AppTheme.surface)
                                        .overlay(
                                            RoundedRectangle(cornerRadius: 16, style: .continuous)
                                                .stroke(selected ? AppTheme.brand : AppTheme.divider, lineWidth: selected ? 2 : 1)
                                        )
                                )
                            }
                            .buttonStyle(.plain)
                        }
                    }
                }

                VStack(alignment: .leading, spacing: 8) {
                    Text("候选字号")
                        .font(.footnote.weight(.semibold))
                        .foregroundStyle(AppTheme.secondaryText)
                        .padding(.horizontal, 8)
                    QJCard(padding: 14) {
                        Picker("候选字号", selection: Binding(
                            get: { SharedStore.textSize },
                            set: { val in
                                SharedStore.textSize = val
                                store.notifyChanged()
                            }
                        )) {
                            ForEach(SharedStore.textSizeOptions, id: \.key) { opt in
                                Text(opt.name).tag(opt.key)
                            }
                        }
                        .pickerStyle(.segmented)
                    }
                    Text("候选词和译词一起变大；键面字母大小在「键盘 → 键面字号」里调。")
                        .font(.caption)
                        .foregroundStyle(AppTheme.secondaryText)
                        .padding(.horizontal, 8)
                }
            }
            .padding(16)
        }
        .background(AppTheme.background.ignoresSafeArea())
        .navigationTitle("外观")
        .navigationBarTitleDisplayMode(.inline)
        .onAppear { loadThemes() }
        .onChange(of: systemColorScheme) { _ in loadThemes() }
    }

    private func loadThemes() {
        let darkFlag: UInt8 = effectiveDark ? 1 : 0
        guard let ptr = qj_host_themes_json(darkFlag) else { return }
        defer { qj_host_string_free(ptr) }
        let raw = String(cString: ptr)
        if let data = raw.data(using: .utf8),
           let decoded = try? JSONDecoder().decode([ThemeSwatch].self, from: data) {
            themes = decoded
        }
    }
}

/// 真实主题色板驱动的迷你候选条 + 4 排键盘预览（复用 Rust `MobilePalette`）。
private struct ThemeMiniKeyboardPreview: View {
    let swatch: AppearanceSettingsView.ThemeSwatch
    let textScale: CGFloat
    let compact: Bool

    var body: some View {
        VStack(spacing: 0) {
            // 候选条
            HStack(spacing: compact ? 8 : 14) {
                VStack(alignment: .leading, spacing: 1) {
                    Text("你好")
                        .font(.system(size: (compact ? 11 : 14) * min(1.25, textScale), weight: .semibold))
                        .foregroundStyle(Color(argb: swatch.brand))
                    Text("hello")
                        .font(.system(size: (compact ? 8 : 10) * min(1.2, textScale)))
                        .foregroundStyle(Color(argb: swatch.gloss))
                }
                VStack(alignment: .leading, spacing: 1) {
                    Text("你号")
                        .font(.system(size: (compact ? 10 : 13) * min(1.25, textScale)))
                        .foregroundStyle(Color(argb: swatch.text))
                    Text(" ")
                        .font(.system(size: compact ? 8 : 10))
                }
                if !compact {
                    VStack(alignment: .leading, spacing: 1) {
                        Text("拟好")
                            .font(.system(size: 13 * min(1.25, textScale)))
                            .foregroundStyle(Color(argb: swatch.text))
                        Text("draft")
                            .font(.system(size: 10 * min(1.2, textScale)))
                            .foregroundStyle(Color(argb: swatch.gloss))
                    }
                }
                Spacer()
            }
            .padding(.horizontal, compact ? 8 : 12)
            .padding(.vertical, compact ? 5 : 8)
            .background(Color(argb: swatch.strip_bg))

            // 4 排缩略键帽
            VStack(spacing: compact ? 3 : 5) {
                keyRow(count: 10, keyColor: Color(argb: swatch.key), h: compact ? 11 : 19)
                keyRow(count: 9, keyColor: Color(argb: swatch.key), h: compact ? 11 : 19)
                    .padding(.horizontal, compact ? 6 : 12)
                HStack(spacing: compact ? 3 : 5) {
                    miniKey(color: Color(argb: swatch.function_key), widthFactor: 1.4, h: compact ? 11 : 19)
                    ForEach(0..<7, id: \.self) { _ in
                        miniKey(color: Color(argb: swatch.key), widthFactor: 1.0, h: compact ? 11 : 19)
                    }
                    miniKey(color: Color(argb: swatch.function_key), widthFactor: 1.4, h: compact ? 11 : 19)
                }
                HStack(spacing: compact ? 3 : 5) {
                    miniKey(color: Color(argb: swatch.function_key), widthFactor: 1.6, h: compact ? 11 : 19)
                    miniKey(color: Color(argb: swatch.key), widthFactor: 4.4, h: compact ? 11 : 19)
                    miniKey(color: Color(argb: swatch.brand), widthFactor: 2.0, h: compact ? 11 : 19)
                }
            }
            .padding(compact ? 5 : 8)
            .background(Color(argb: swatch.board))
        }
        .clipShape(RoundedRectangle(cornerRadius: compact ? 10 : 14, style: .continuous))
    }

    private func keyRow(count: Int, keyColor: Color, h: CGFloat) -> some View {
        HStack(spacing: compact ? 2.5 : 4) {
            ForEach(0..<count, id: \.self) { _ in
                RoundedRectangle(cornerRadius: compact ? 2.5 : 4.5, style: .continuous)
                    .fill(keyColor)
                    .frame(height: h)
            }
        }
    }

    private func miniKey(color: Color, widthFactor: CGFloat, h: CGFloat) -> some View {
        RoundedRectangle(cornerRadius: compact ? 2.5 : 4.5, style: .continuous)
            .fill(color)
            .frame(maxWidth: .infinity)
            .frame(height: h)
            .layoutPriority(Double(widthFactor))
    }
}
