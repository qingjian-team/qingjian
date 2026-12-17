import UIKit

/// 生词本管理页（按学习语言查看、筛选、搜索、标熟与删除，复用 Rust `qj_host_vocabulary_json`）。
final class VocabularyViewController: UITableViewController, UISearchResultsUpdating {
    private struct VocabWord: Decodable {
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

    private let filters: [(key: String, title: String)] = [
        ("all", "全部"),
        ("fresh", "生词"),
        ("week", "近7天"),
        ("known", "已认识"),
    ]
    private var selectedFilterIndex = 0
    private var searchText = ""
    private var page = VocabPage(seen: 0, familiar: 0, new_this_week: 0, levels: [], matched: 0, words: [])

    private let filterControl = UISegmentedControl()
    private let summaryLabel = UILabel()
    private let searchController = UISearchController(searchResultsController: nil)

    init() {
        super.init(style: .insetGrouped)
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) {
        fatalError("init(coder:) has not been implemented")
    }

    override func viewDidLoad() {
        super.viewDidLoad()
        title = "生词本"

        searchController.searchResultsUpdater = self
        searchController.obscuresBackgroundDuringPresentation = false
        searchController.searchBar.placeholder = "搜索译词、中文或例句"
        navigationItem.searchController = searchController
        definesPresentationContext = true

        for (i, f) in filters.enumerated() {
            filterControl.insertSegment(withTitle: f.title, at: i, animated: false)
        }
        filterControl.selectedSegmentIndex = 0
        filterControl.addTarget(self, action: #selector(filterChanged), for: .valueChanged)

        summaryLabel.font = .systemFont(ofSize: 13)
        summaryLabel.textColor = .secondaryLabel
        summaryLabel.textAlignment = .center

        let header = UIView(frame: CGRect(x: 0, y: 0, width: view.bounds.width, height: 78))
        filterControl.translatesAutoresizingMaskIntoConstraints = false
        summaryLabel.translatesAutoresizingMaskIntoConstraints = false
        header.addSubview(filterControl)
        header.addSubview(summaryLabel)
        NSLayoutConstraint.activate([
            filterControl.topAnchor.constraint(equalTo: header.topAnchor, constant: 8),
            filterControl.leadingAnchor.constraint(equalTo: header.leadingAnchor, constant: 16),
            filterControl.trailingAnchor.constraint(equalTo: header.trailingAnchor, constant: -16),
            summaryLabel.topAnchor.constraint(equalTo: filterControl.bottomAnchor, constant: 8),
            summaryLabel.leadingAnchor.constraint(equalTo: header.leadingAnchor, constant: 16),
            summaryLabel.trailingAnchor.constraint(equalTo: header.trailingAnchor, constant: -16),
        ])
        tableView.tableHeaderView = header
    }

    override func viewWillAppear(_ animated: Bool) {
        super.viewWillAppear(animated)
        reload(change: nil)
    }

    @objc private func filterChanged() {
        selectedFilterIndex = max(0, filterControl.selectedSegmentIndex)
        reload(change: nil)
    }

    func updateSearchResults(for searchController: UISearchController) {
        let q = searchController.searchBar.text ?? ""
        if q != searchText {
            searchText = q
            reload(change: nil)
        }
    }

    private func reload(change: [String: Any]?) {
        let lang = SharedStore.learningLanguage
        if lang == "off" {
            page = VocabPage(seen: 0, familiar: 0, new_this_week: 0, levels: [], matched: 0, words: [])
            summaryLabel.text = "当前未开启学习语言，请在设置中选择学习语言"
            tableView.reloadData()
            return
        }
        guard let dataDir = SharedStore.bundledDataDirectory()?.path,
              let userDir = SharedStore.userDataDirectory()?.path
        else { return }
        var req: [String: Any] = [
            "language": lang,
            "filter": filters[selectedFilterIndex].key,
            "search": searchText,
        ]
        if let change {
            req["change"] = change
        }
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
            summaryLabel.text = "已见 \(decoded.seen) · 已熟 \(decoded.familiar) · 近7天新见 \(decoded.new_this_week) · 匹配 \(decoded.matched)"
        }
        tableView.reloadData()
    }

    override func tableView(_ tableView: UITableView, numberOfRowsInSection section: Int) -> Int {
        max(1, page.words.count)
    }

    override func tableView(_ tableView: UITableView, cellForRowAt indexPath: IndexPath) -> UITableViewCell {
        let cell = UITableViewCell(style: .subtitle, reuseIdentifier: nil)
        if page.words.isEmpty {
            cell.textLabel?.text = SharedStore.learningLanguage == "off" ? "已关闭学习语言译词" : "暂无匹配词汇"
            cell.textLabel?.textColor = .secondaryLabel
            cell.selectionStyle = .none
            return cell
        }
        let item = page.words[indexPath.row]
        let badge = item.known ? " ✓已认识" : (item.fresh ? " · 生词" : "")
        let lvl = item.level.isEmpty ? "" : " [\(item.level)]"
        cell.textLabel?.text = "\(item.word)\(lvl)\(badge)"
        cell.detailTextLabel?.text = "\(item.source) · 见过 \(item.seen) 次 · 上屏 \(item.committed) 次"
        cell.detailTextLabel?.textColor = .secondaryLabel
        return cell
    }

    override func tableView(_ tableView: UITableView, didSelectRowAt indexPath: IndexPath) {
        tableView.deselectRow(at: indexPath, animated: true)
        guard indexPath.row < page.words.count else { return }
        let item = page.words[indexPath.row]
        let sheet = UIAlertController(
            title: item.word,
            message: "\(item.source)\n最近见到：\(item.last)\(item.example.isEmpty ? "" : "\n例句：\(item.example)")",
            preferredStyle: .actionSheet
        )
        sheet.addAction(UIAlertAction(title: item.known ? "取消「已认识」" : "标为「已认识」", style: .default) { _ in
            self.reload(change: ["action": "known", "word": item.word, "known": !item.known])
        })
        sheet.addAction(UIAlertAction(title: "从生词本移除", style: .destructive) { _ in
            self.reload(change: ["action": "remove", "word": item.word])
        })
        sheet.addAction(UIAlertAction(title: "取消", style: .cancel))
        sheet.popoverPresentationController?.sourceView = view
        present(sheet, animated: true)
    }
}
