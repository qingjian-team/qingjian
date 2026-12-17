import Charts
import SwiftUI

/// 「输入统计」页（Swift Charts 绘制 24h / 7d / 30d 柱状图）。
struct StatsSwiftUIView: View {
    @EnvironmentObject private var store: AppStore

    private enum Period: Int, CaseIterable, Identifiable {
        case today, week, month, total
        var id: Int { rawValue }
        var title: String {
            switch self {
            case .today: return "今天"
            case .week: return "近 7 天"
            case .month: return "本月"
            case .total: return "累计"
            }
        }
    }

    private struct Count: Decodable {
        let hanzi: UInt64
        let english: UInt64
    }

    private struct Day: Decodable {
        let date: String
        let hanzi: UInt64
    }

    private struct Level: Decodable, Identifiable {
        var id: String { name }
        let name: String
        let seen: UInt64
        let familiar: UInt64
        let total: UInt64
    }

    private struct Vocab: Decodable {
        let language: String
        let seen: UInt64
        let familiar: UInt64
        let committed: UInt64
        let used: UInt64
        let new_this_week: UInt64
        let levels: [Level]
    }

    private struct Detail: Decodable {
        let today: Count
        let recent: Count
        let month: Count
        let total: Count
        let hours: [UInt64]
        let hour: UInt8
        let days: [Day]
        let best_day: Day?
        let active_days: UInt64
        let average: UInt64
        let today_speed: Double?
        let average_speed: Double?
        let first_choice_rate: Double?
        let clean_rate: Double?
        let keys_per_hanzi: Double?
        let vocabulary: Vocab?
    }

    private struct BarPoint: Identifiable {
        let id: Int
        let label: String
        let value: UInt64
        let isLatest: Bool
    }

    @State private var period: Period = .today
    @State private var detail: Detail?

    var body: some View {
        ZStack {
            AppTheme.background.ignoresSafeArea()
            ScrollView {
                VStack(spacing: 16) {
                    Picker("周期", selection: $period) {
                        ForEach(Period.allCases) { p in
                            Text(p.title).tag(p)
                        }
                    }
                    .pickerStyle(.segmented)

                    if let d = detail {
                        heroChartCard(d)
                        qualityGridCard(d)
                        summaryCard(d)
                        vocabularyCard(d)
                    } else {
                        QJCard {
                            ProgressView("正在读取输入统计…")
                        }
                    }
                }
                .padding(16)
            }
        }
        .navigationTitle("输入统计")
        .navigationBarTitleDisplayMode(.inline)
        .onAppear { loadStats() }
    }

    private func heroChartCard(_ d: Detail) -> some View {
        let count: Count = {
            switch period {
            case .today: return d.today
            case .week: return d.recent
            case .month: return d.month
            case .total: return d.total
            }
        }()
        let points = chartPoints(d)

        return QJCard(padding: 16) {
            VStack(alignment: .leading, spacing: 12) {
                HStack(alignment: .firstTextBaseline, spacing: 6) {
                    Text(formatInt(count.hanzi))
                        .font(.system(size: 38, weight: .bold, design: .rounded))
                        .foregroundStyle(AppTheme.primaryText)
                        .monospacedDigit()
                    Text("字 · 英文 \(formatInt(count.english)) 词")
                        .font(.subheadline)
                        .foregroundStyle(AppTheme.secondaryText)
                }

                Chart(points) { pt in
                    BarMark(
                        x: .value("时间", pt.id),
                        y: .value("字数", pt.value)
                    )
                    .foregroundStyle(pt.isLatest ? AppTheme.brand : AppTheme.brand.opacity(0.42))
                    .cornerRadius(3)
                }
                .chartXAxis(.hidden)
                .chartYAxis(.hidden)
                .frame(height: 108)

                HStack {
                    Text(points.first?.label ?? "")
                    Spacer()
                    if points.count > 2 {
                        Text(points[points.count / 2].label)
                        Spacer()
                    }
                    Text(points.last?.label ?? "")
                }
                .font(.caption2)
                .foregroundStyle(AppTheme.faintText)
                .monospacedDigit()

                if period == .total {
                    Text("柱状图展示最近 30 天趋势")
                        .font(.caption2)
                        .foregroundStyle(AppTheme.secondaryText)
                }
            }
        }
    }

    private func chartPoints(_ d: Detail) -> [BarPoint] {
        switch period {
        case .today:
            let curHour = Int(d.hour)
            let count = d.hours.count
            return d.hours.enumerated().map { idx, val in
                let h = (curHour - (count - 1 - idx) + 24) % 24
                return BarPoint(id: idx, label: "\(h):00", value: val, isLatest: idx == count - 1)
            }
        case .week:
            let slice = Array(d.days.suffix(7))
            return slice.enumerated().map { idx, day in
                BarPoint(id: idx, label: shortMD(day.date), value: day.hanzi, isLatest: idx == slice.count - 1)
            }
        case .month, .total:
            return d.days.enumerated().map { idx, day in
                BarPoint(id: idx, label: shortMD(day.date), value: day.hanzi, isLatest: idx == d.days.count - 1)
            }
        }
    }

    private func qualityGridCard(_ d: Detail) -> some View {
        let speedTitle = (period == .today) ? "今天速度" : "平均速度"
        let speedVal = (period == .today ? d.today_speed : d.average_speed).map { "\(Int($0.rounded())) 字/分" } ?? "—"
        let firstVal = d.first_choice_rate.map { "\(Int(($0 * 100).rounded()))%" } ?? "—"
        let cleanVal = d.clean_rate.map { "\(Int(($0 * 100).rounded()))%" } ?? "—"
        let kphVal = d.keys_per_hanzi.map { String(format: "%.1f 键/字", $0) } ?? "—"

        return VStack(alignment: .leading, spacing: 8) {
            Text("打字质量")
                .font(.footnote.weight(.semibold))
                .foregroundStyle(AppTheme.secondaryText)
                .padding(.horizontal, 8)
            QJCard(padding: 16) {
                LazyVGrid(columns: [GridItem(.flexible()), GridItem(.flexible())], spacing: 16) {
                    metricCell(title: speedTitle, value: speedVal)
                    metricCell(title: "首选率", value: firstVal)
                    metricCell(title: "一次打对", value: cleanVal)
                    metricCell(title: "平均码长", value: kphVal)
                }
            }
            Text("基于本地输入记录计算，与桌面和 Android 口径一致。")
                .font(.caption)
                .foregroundStyle(AppTheme.secondaryText)
                .padding(.horizontal, 8)
        }
    }

    private func metricCell(title: String, value: String) -> some View {
        VStack(alignment: .leading, spacing: 4) {
            Text(title)
                .font(.caption)
                .foregroundStyle(AppTheme.secondaryText)
            Text(value)
                .font(.title3.weight(.semibold))
                .foregroundStyle(AppTheme.primaryText)
                .monospacedDigit()
        }
        .frame(maxWidth: .infinity, alignment: .leading)
    }

    private func summaryCard(_ d: Detail) -> some View {
        QJCard(padding: 0) {
            VStack(spacing: 0) {
                summaryRow(
                    title: "最多的一天",
                    value: d.best_day.map { "\(shortMD($0.date)) · \(formatInt($0.hanzi)) 字" } ?? "—"
                )
                Divider().padding(.leading, 16)
                summaryRow(title: "有输入的天数", value: "\(d.active_days) 天")
                Divider().padding(.leading, 16)
                summaryRow(title: "有输入的日子平均", value: "\(formatInt(d.average)) 字")
            }
        }
    }

    private func summaryRow(title: String, value: String) -> some View {
        HStack {
            Text(title)
                .font(.body)
                .foregroundStyle(AppTheme.primaryText)
            Spacer()
            Text(value)
                .font(.subheadline)
                .foregroundStyle(AppTheme.secondaryText)
                .monospacedDigit()
        }
        .padding(.horizontal, 16)
        .frame(minHeight: 48)
    }

    private func vocabularyCard(_ d: Detail) -> some View {
        VStack(alignment: .leading, spacing: 8) {
            Text("词汇")
                .font(.footnote.weight(.semibold))
                .foregroundStyle(AppTheme.secondaryText)
                .padding(.horizontal, 8)
            QJCard(padding: 16) {
                if let v = d.vocabulary {
                    VStack(alignment: .leading, spacing: 14) {
                        Text("\(store.currentLearningLanguageName)：见过 \(formatInt(v.seen)) 个词，看熟 \(formatInt(v.familiar)) 个，上屏过 \(formatInt(v.committed)) 个，近 7 天新见 \(formatInt(v.new_this_week)) 个")
                            .font(.subheadline)
                            .foregroundStyle(AppTheme.primaryText)

                        ForEach(v.levels) { lv in
                            VStack(alignment: .leading, spacing: 5) {
                                HStack {
                                    Text(lv.name)
                                        .font(.subheadline.weight(.medium))
                                        .foregroundStyle(AppTheme.primaryText)
                                    Spacer()
                                    Text("见过 \(lv.seen) · 看熟 \(lv.familiar) / 共 \(lv.total)")
                                        .font(.caption)
                                        .foregroundStyle(AppTheme.secondaryText)
                                        .monospacedDigit()
                                }
                                GeometryReader { geo in
                                    let total = max(1, Double(lv.total))
                                    let seenRatio = min(1.0, Double(lv.seen) / total)
                                    let famRatio = min(seenRatio, Double(lv.familiar) / total)
                                    ZStack(alignment: .leading) {
                                        Capsule().fill(AppTheme.trackFill)
                                        Capsule()
                                            .fill(AppTheme.brand.opacity(0.35))
                                            .frame(width: geo.size.width * seenRatio)
                                        Capsule()
                                            .fill(AppTheme.brand)
                                            .frame(width: geo.size.width * famRatio)
                                    }
                                }
                                .frame(height: 6)
                            }
                        }
                    }
                } else {
                    Text("未开启学习语言，前往首页「学习语言」开启后即可自动统计词汇积累。")
                        .font(.subheadline)
                        .foregroundStyle(AppTheme.secondaryText)
                }
            }
            if d.vocabulary?.levels.isEmpty == false {
                Text("深色是看熟的，浅色是见过的。")
                    .font(.caption)
                    .foregroundStyle(AppTheme.secondaryText)
                    .padding(.horizontal, 8)
            }
        }
    }

    private func shortMD(_ iso: String) -> String {
        let parts = iso.split(separator: "-")
        if parts.count == 3, let m = Int(parts[1]), let day = Int(parts[2]) {
            return "\(m)/\(day)"
        }
        return iso
    }

    private func formatInt(_ n: UInt64) -> String {
        NumberFormatter.localizedString(from: NSNumber(value: n), number: .decimal)
    }

    private func loadStats() {
        guard let dataDir = SharedStore.bundledDataDirectory()?.path,
              let userDir = SharedStore.userDataDirectory()?.path
        else { return }
        let lang = SharedStore.learningLanguage
        let ptr: UnsafeMutablePointer<CChar>? = dataDir.withCString { dPtr in
            userDir.withCString { uPtr in
                lang.withCString { lPtr in
                    qj_host_stats_detail_json(dPtr, uPtr, lPtr)
                }
            }
        }
        guard let ptr else { return }
        defer { qj_host_string_free(ptr) }
        let raw = String(cString: ptr)
        if let data = raw.data(using: .utf8),
           let decoded = try? JSONDecoder().decode(Detail.self, from: data) {
            detail = decoded
        }
    }
}
