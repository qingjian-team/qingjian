import SwiftUI
import UIKit

/// 青简宿主 App 品牌色与设计令牌，与安卓设置页同一套。
enum AppTheme {
    static let brand = Color(light: 0x336F33, dark: 0x6FAE6A)
    static let brandSoft = Color(light: 0x336F33, lightAlpha: 0.10, dark: 0x6FAE6A, darkAlpha: 0.16)
    static let background = Color(light: 0xF3F4F2, dark: 0x0B0C0B)
    static let surface = Color(light: 0xFFFFFF, dark: 0x1B1D1B)
    static let primaryText = Color(light: 0x1A1C1A, dark: 0xECEEEB)
    static let secondaryText = Color(light: 0x1A1C1A, lightAlpha: 0.55, dark: 0xECEEEB, darkAlpha: 0.58)
    static let faintText = Color(light: 0x1A1C1A, lightAlpha: 0.30, dark: 0xECEEEB, darkAlpha: 0.28)
    static let divider = Color(light: 0x000000, lightAlpha: 0.06, dark: 0xFFFFFF, darkAlpha: 0.07)
    static let fieldFill = Color(light: 0x000000, lightAlpha: 0.05, dark: 0xFFFFFF, darkAlpha: 0.08)
    static let trackFill = Color(light: 0xE2E4E1, dark: 0x3A3D3A)
    static let fresh = Color(light: 0xC2410C, dark: 0xFF9F5A)
    static let danger = Color(light: 0xD92D35, dark: 0xFF6369)

    // 首页图标色块
    static let tileTeal = Color(hex: 0x0E9AA7)
    static let tileGreen = Color(hex: 0x30A46C)
    static let tileGray = Color(hex: 0x8E8E93)
    static let tileBlue = Color(hex: 0x2F6FED)
    static let tilePink = Color(hex: 0xD6409F)
    static let tileOrange = Color(hex: 0xC2410C)
    static let tileAmber = Color(hex: 0xB7791F)
    static let tileSky = Color(hex: 0x0091FF)
    static let tileRed = Color(hex: 0xE5484D)
    static let tileMuted = Color(light: 0x6E7787, dark: 0x5A6270)

    static let cardRadius: CGFloat = 20
}

extension Color {
    init(hex: UInt32, alpha: Double = 1.0) {
        let r = Double((hex >> 16) & 0xFF) / 255.0
        let g = Double((hex >> 8) & 0xFF) / 255.0
        let b = Double(hex & 0xFF) / 255.0
        self.init(.sRGB, red: r, green: g, blue: b, opacity: alpha)
    }

    init(argb: UInt32) {
        let a = Double((argb >> 24) & 0xFF) / 255.0
        let r = Double((argb >> 16) & 0xFF) / 255.0
        let g = Double((argb >> 8) & 0xFF) / 255.0
        let b = Double(argb & 0xFF) / 255.0
        self.init(.sRGB, red: r, green: g, blue: b, opacity: a)
    }

    init(light: UInt32, lightAlpha: Double = 1.0, dark: UInt32, darkAlpha: Double = 1.0) {
        self.init(uiColor: UIColor { traits in
            let hex = traits.userInterfaceStyle == .dark ? dark : light
            let alpha = traits.userInterfaceStyle == .dark ? darkAlpha : lightAlpha
            return UIColor(
                red: CGFloat((hex >> 16) & 0xFF) / 255.0,
                green: CGFloat((hex >> 8) & 0xFF) / 255.0,
                blue: CGFloat(hex & 0xFF) / 255.0,
                alpha: alpha
            )
        })
    }
}

/// 首页与列表的彩色圆角图标块（30×30pt）。
struct QJIconTile: View {
    let systemName: String
    let color: Color

    var body: some View {
        ZStack {
            RoundedRectangle(cornerRadius: 8, style: .continuous)
                .fill(color)
                .frame(width: 30, height: 30)
            Image(systemName: systemName)
                .font(.system(size: 14, weight: .semibold))
                .foregroundStyle(.white)
        }
    }
}

/// 品牌圆角卡片容器。
struct QJCard<Content: View>: View {
    let padding: CGFloat
    @ViewBuilder let content: () -> Content

    init(padding: CGFloat = 16, @ViewBuilder content: @escaping () -> Content) {
        self.padding = padding
        self.content = content
    }

    var body: some View {
        content()
            .padding(padding)
            .frame(maxWidth: .infinity, alignment: .leading)
            .background(
                RoundedRectangle(cornerRadius: AppTheme.cardRadius, style: .continuous)
                    .fill(AppTheme.surface)
            )
    }
}

/// 品牌 App Icon 缩略图。
struct QJBrandBadge: View {
    let size: CGFloat

    var body: some View {
        Group {
            if let img = UIImage(named: "AppIcon") ?? Bundle.main.iconImage {
                Image(uiImage: img)
                    .resizable()
                    .scaledToFill()
            } else {
                ZStack {
                    LinearGradient(
                        colors: [Color(hex: 0x3A7D3B), Color(hex: 0x265929)],
                        startPoint: .topLeading,
                        endPoint: .bottomTrailing
                    )
                    Text("简")
                        .font(.system(size: size * 0.52, weight: .bold, design: .serif))
                        .foregroundStyle(.white)
                }
            }
        }
        .frame(width: size, height: size)
        .clipShape(RoundedRectangle(cornerRadius: size * 0.24, style: .continuous))
    }
}

private extension Bundle {
    var iconImage: UIImage? {
        if let icons = infoDictionary?["CFBundleIcons"] as? [String: Any],
           let primary = icons["CFBundlePrimaryIcon"] as? [String: Any],
           let files = primary["CFBundleIconFiles"] as? [String],
           let last = files.last {
            return UIImage(named: last)
        }
        return nil
    }
}
