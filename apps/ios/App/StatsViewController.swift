import UIKit

/// 使用统计详情页（与桌面 / Android 同一套 `qingjian-learning::figures` 口径）。
final class StatsViewController: UITableViewController {
    private struct Count: Decodable {
        let hanzi: UInt64
        let english: UInt64
    }

    private struct Day: Decodable {
        let date: String
        let hanzi: UInt64
    }

    private struct Level: Decodable {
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

    private var rows: [(header: String, items: [(String, String)])] = []

    init() {
        super.init(style: .insetGrouped)
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) {
        fatalError("init(coder:) has not been implemented")
    }

    override func viewDidLoad() {
        super.viewDidLoad()
        title = "输入统计"
    }

    override func viewWillAppear(_ animated: Bool) {
        super.viewWillAppear(animated)
        loadStats()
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
        guard let data = raw.data(using: .utf8),
              let d = try? JSONDecoder().decode(Detail.self, from: data)
        else { return }

        var sections: [(String, [(String, String)])] = []
        sections.append(("输入字数", [
            ("今日", "\(d.today.hanzi) 汉字 · \(d.today.english) 英文词"),
            ("近 7 天", "\(d.recent.hanzi) 汉字 · \(d.recent.english) 英文词"),
            ("近 30 天", "\(d.month.hanzi) 汉字 · \(d.month.english) 英文词"),
            ("累计总计", "\(d.total.hanzi) 汉字 · \(d.total.english) 英文词"),
            ("活跃天数 / 日均", "\(d.active_days) 天 · 日均 \(d.average) 字"),
            ("单日最高", d.best_day.map { "\($0.hanzi) 字（\($0.date)）" } ?? "暂无"),
        ]))

        var eff: [(String, String)] = []
        if let s = d.today_speed { eff.append(("今日打字速度", String(format: "%.0f 字/分", s))) }
        if let s = d.average_speed { eff.append(("平均打字速度", String(format: "%.0f 字/分", s))) }
        if let r = d.first_choice_rate { eff.append(("首选命中率", String(format: "%.1f%%", r * 100.0))) }
        if let r = d.clean_rate { eff.append(("无退格上屏率", String(format: "%.1f%%", r * 100.0))) }
        if let k = d.keys_per_hanzi { eff.append(("平均码长", String(format: "%.2f 键/字", k))) }
        if eff.isEmpty {
            eff.append(("效率指标", "累计输入更多文字后自动生成"))
        }
        sections.append(("输入效率", eff))

        if let v = d.vocabulary {
            var vItems: [(String, String)] = [
                ("学习语言", v.language.uppercased()),
                ("已见 / 已熟", "\(v.seen) / \(v.familiar) 词"),
                ("近 7 天新见", "\(v.new_this_week) 词"),
                ("上屏 / 实操", "\(v.committed) / \(v.used) 次"),
            ]
            for lv in v.levels {
                vItems.append((lv.name, "熟 \(lv.familiar) · 见 \(lv.seen) / \(lv.total)"))
            }
            sections.append(("词汇积累", vItems))
        }

        rows = sections
        tableView.reloadData()
    }

    override func numberOfSections(in tableView: UITableView) -> Int {
        rows.count
    }

    override func tableView(_ tableView: UITableView, numberOfRowsInSection section: Int) -> Int {
        rows[section].items.count
    }

    override func tableView(_ tableView: UITableView, titleForHeaderInSection section: Int) -> String? {
        rows[section].header
    }

    override func tableView(_ tableView: UITableView, cellForRowAt indexPath: IndexPath) -> UITableViewCell {
        let cell = UITableViewCell(style: .value1, reuseIdentifier: nil)
        let item = rows[indexPath.section].items[indexPath.row]
        cell.textLabel?.text = item.0
        cell.detailTextLabel?.text = item.1
        cell.selectionStyle = .none
        return cell
    }
}
