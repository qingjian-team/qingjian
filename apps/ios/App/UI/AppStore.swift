import Combine
import SwiftUI
import UIKit

/// 宿主 App 导航路由（支持搜索跳转与 `qingjian://` 深度链接）。
enum AppRoute: Hashable {
    case vocabulary
    case stats
    case input
    case candidates
    case keyboard
    case appearance
    case dictionaries
    case clipboard
    case clipboardSync
    case cloud
    case voice
    case data
    case about
    case playground
}

/// 全局设置搜索条目。
struct SearchItem: Identifiable, Hashable {
    let id = UUID()
    let title: String
    let note: String
    let route: AppRoute?
    let pageTitle: String
}

/// 全局响应式状态容器：同步 `SharedStore`、`SecretStore`、系统键盘启用状态与 Rust 统计摘要。
@MainActor
final class AppStore: ObservableObject {
    static let shared = AppStore()

    @Published var revision: Int = 0
    @Published var navigationPath = NavigationPath()
    @Published var highlightedSettingTitle: String?
    @Published var showingVoiceSheet = false

    // 实时摘要（进入前台与改设置后刷新）
    @Published var isKeyboardEnabled: Bool = false
    @Published var hasFullAccess: Bool = false
    @Published var todayHanzi: UInt64 = 0
    @Published var todaySpeed: Double?
    @Published var vocabSeen: UInt64 = 0
    @Published var glossaryMissing: Bool = false

    private init() {
        refreshSummary()
    }

    var preferredColorScheme: ColorScheme? {
        switch SharedStore.appearanceMode {
        case "light": return .light
        case "dark": return .dark
        default: return nil
        }
    }

    var currentLayoutShortName: String {
        switch SharedStore.keyboardLayout.uppercased() {
        case "NINE_KEY": return "九宫格"
        case "FOURTEEN_KEY": return "14 键"
        case "SHUANGPIN": return "双拼"
        case "WUBI": return "五笔"
        case "ZHUYIN": return "注音"
        case "STROKE": return "笔画"
        default: return "全键盘"
        }
    }

    var currentThemeName: String {
        SharedStore.builtInThemes.first(where: { $0.id == SharedStore.themeId })?.name ?? "青简绿"
    }

    var currentAppearanceName: String {
        SharedStore.appearanceModeOptions.first(where: { $0.key == SharedStore.appearanceMode })?.name ?? "跟随系统"
    }

    var currentLearningLanguageName: String {
        SharedStore.learningLanguageOptions.first(where: { $0.key == SharedStore.learningLanguage })?.name ?? "英语"
    }

    func notifyChanged() {
        revision += 1
        refreshSummary()
    }

    func refreshSummary() {
        isKeyboardEnabled = SharedStore.isKeyboardEnabledInSystem
        hasFullAccess = SharedStore.extensionFullAccessGranted
        ContactsSyncBridge.refreshSilentlyIfEnabled()

        guard let dataDir = SharedStore.bundledDataDirectory()?.path,
              let userDir = SharedStore.userDataDirectory()?.path
        else { return }

        let lang = SharedStore.learningLanguage
        if lang == "off" {
            glossaryMissing = false
        } else {
            let has: UInt8 = dataDir.withCString { dPtr in
                userDir.withCString { uPtr in
                    lang.withCString { lPtr in
                        qj_host_has_glossary(dPtr, uPtr, lPtr)
                    }
                }
            }
            glossaryMissing = (has == 0)
        }

        let ptr: UnsafeMutablePointer<CChar>? = dataDir.withCString { dPtr in
            userDir.withCString { uPtr in
                lang.withCString { lPtr in
                    qj_host_stats_detail_json(dPtr, uPtr, lPtr)
                }
            }
        }
        if let ptr {
            defer { qj_host_string_free(ptr) }
            let raw = String(cString: ptr)
            if let data = raw.data(using: .utf8),
               let obj = try? JSONSerialization.jsonObject(with: data) as? [String: Any] {
                if let today = obj["today"] as? [String: Any] {
                    todayHanzi = (today["hanzi"] as? NSNumber)?.uint64Value ?? 0
                }
                todaySpeed = (obj["today_speed"] as? NSNumber)?.doubleValue
                if let vocab = obj["vocabulary"] as? [String: Any] {
                    vocabSeen = (vocab["seen"] as? NSNumber)?.uint64Value ?? 0
                } else {
                    vocabSeen = 0
                }
            }
        }
    }

    func openSystemSettings() {
        guard let url = URL(string: UIApplication.openSettingsURLString) else { return }
        UIApplication.shared.open(url, options: [:], completionHandler: nil)
    }

    func navigate(to route: AppRoute, highlight: String? = nil) {
        highlightedSettingTitle = highlight
        navigationPath = NavigationPath()
        navigationPath.append(route)
    }

    func handleDeepLink(_ url: URL) {
        guard url.scheme == "qingjian" else { return }
        let route = (url.host ?? url.path).trimmingCharacters(in: CharacterSet(charactersIn: "/")).lowercased()
        switch route {
        case "voice":
            showingVoiceSheet = true
        case "cloud", "translate":
            navigate(to: .cloud)
        case "sync":
            navigate(to: .clipboardSync)
        case "settings":
            navigationPath = NavigationPath()
        case "dictionaries":
            navigate(to: .dictionaries)
        default:
            break
        }
    }

    // MARK: - 全局搜索索引

    static let searchCatalog: [SearchItem] = [
        SearchItem(title: "学习语言", note: "打中文时候选词下面显示的外语译词与生词本语种", route: nil, pageTitle: "青简"),
        SearchItem(title: "记录生词本", note: "把见过的译词和例句记在这台手机上；关掉后译词仍随候选显示", route: nil, pageTitle: "生词本"),
        // 输入
        SearchItem(title: "中文输入方案", note: "全键盘、14 键、九宫格、双拼、五笔、注音", route: .input, pageTitle: "输入"),
        SearchItem(title: "双拼方案", note: "小鹤、自然码、微软、搜狗、智能ABC、紫光、拼音加加", route: .input, pageTitle: "输入"),
        SearchItem(title: "五笔拼音混输", note: "五笔打不出时自动按拼音出候选", route: .input, pageTitle: "输入"),
        SearchItem(title: "拼写纠错", note: "自动纠正常见相邻键误触与声韵母倒置", route: .input, pageTitle: "输入"),
        SearchItem(title: "零声母简写", note: "支持按零声母缩写出词", route: .input, pageTitle: "输入"),
        SearchItem(title: "整段确认后上屏", note: "分次选词先留在组句里，选完一起上屏", route: .input, pageTitle: "输入"),
        SearchItem(title: "模糊音", note: "zh/z、ch/c、sh/s、n/l、f/h、l/r、前后鼻音", route: .input, pageTitle: "输入"),
        SearchItem(title: "英文键盘给候选", note: "英文模式提供词典补全候选", route: .input, pageTitle: "输入"),
        SearchItem(title: "中文用全角标点", note: "中文模式输出全角或半角标点", route: .input, pageTitle: "输入"),
        SearchItem(title: "成对符号自动补全", note: "自动补全括号、引号右半边并移入光标", route: .input, pageTitle: "输入"),
        // 候选
        SearchItem(title: "繁体输出与地区字形", note: "台湾正体、香港繁体、标准繁体", route: .candidates, pageTitle: "候选"),
        SearchItem(title: "上屏后联想", note: "选完中文词后在候选条展示下一词联想", route: .candidates, pageTitle: "候选"),
        SearchItem(title: "候选差异字高亮", note: "长候选里与首选不同的字用主题色标出", route: .candidates, pageTitle: "候选"),
        SearchItem(title: "候选表情与符号数量", note: "emoji、颜文字、符号展示上限", route: .candidates, pageTitle: "候选"),
        SearchItem(title: "学习输入习惯", note: "记住个人词频、造词与上下文偏好", route: .candidates, pageTitle: "候选"),
        SearchItem(title: "打拼音时也给英文词", note: "中英混输、英文候选上限与排位", route: .candidates, pageTitle: "候选"),
        // 键盘
        SearchItem(title: "键盘高度", note: "70% 到 150% 自由调节键盘高度", route: .keyboard, pageTitle: "键盘"),
        SearchItem(title: "按键震动", note: "关、轻、标准、重四档触觉反馈", route: .keyboard, pageTitle: "键盘"),
        SearchItem(title: "键面字号", note: "小、标准、大、特大四档键帽主字大小", route: .keyboard, pageTitle: "键盘"),
        SearchItem(title: "按键气泡", note: "按下字母键时上方弹出放大提示气泡", route: .keyboard, pageTitle: "键盘"),
        SearchItem(title: "布局（默认 / 左手便捷）", note: "符号面板分类栏放左边、返回在左下角，左手大拇指够得着", route: .keyboard, pageTitle: "键盘"),
        SearchItem(title: "上滑输入角标", note: "26 键与九宫格上滑快速输入数字和符号", route: .keyboard, pageTitle: "键盘"),
        SearchItem(title: "长按出大写", note: "长按字母键默认选中大写字母", route: .keyboard, pageTitle: "键盘"),
        SearchItem(title: "上划删除键清空", note: "删除键上滑清空当前组句或光标前文本并可撤销", route: .keyboard, pageTitle: "键盘"),
        SearchItem(title: "空格滑动移动光标", note: "在空格键左右滑动精细移动输入光标", route: .keyboard, pageTitle: "键盘"),
        SearchItem(title: "长按空格说话", note: "按住空格键启动语音输入", route: .keyboard, pageTitle: "键盘"),
        SearchItem(title: "换语言时保留中文", note: "切到日语等配对语言时保留中文快捷切回", route: .keyboard, pageTitle: "键盘"),
        // 外观
        SearchItem(title: "深浅色外观", note: "跟随系统、浅色、深色，键盘与本 App 同步生效", route: .appearance, pageTitle: "外观"),
        SearchItem(title: "主题配色", note: "青简绿、系统蓝、微信绿、素笺、玻璃、墨岩、樱花、大肥鱼、初音未来、波奇酱", route: .appearance, pageTitle: "外观"),
        SearchItem(title: "候选字号", note: "候选词与译词缩放大小", route: .appearance, pageTitle: "外观"),
        // 词库
        SearchItem(title: "领域词库", note: "开启或关闭成语等随包领域词库", route: .dictionaries, pageTitle: "词库"),
        SearchItem(title: "导入词库", note: "导入 .qj、.tsv、Rime .dict.yaml 或纯词表", route: .dictionaries, pageTitle: "词库"),
        SearchItem(title: "在线下载词库与释义表", note: "下载附加词库及英语/日语/西语/越语/德语释义表", route: .dictionaries, pageTitle: "词库"),
        SearchItem(title: "通讯录人名联想", note: "同步系统通讯录姓名、电话与邮箱到键盘", route: .dictionaries, pageTitle: "词库"),
        // 剪贴板 & 同步
        SearchItem(title: "记录剪贴板与上限", note: "最多保存条数、代码语法高亮", route: .clipboard, pageTitle: "剪贴板"),
        SearchItem(title: "剪贴板验证码", note: "复制验证码后在键盘顶部显示一键填入提示", route: .clipboard, pageTitle: "剪贴板"),
        SearchItem(title: "局域网剪贴板同步", note: "无服务器 SPAKE2 6 位码配对与 Noise XX 端到端加密同步", route: .clipboardSync, pageTitle: "局域网同步"),
        SearchItem(title: "同步时显示霓虹灯", note: "收到同步内容时键盘边缘亮一圈流动光效，成功转绿、失败转红", route: .clipboardSync, pageTitle: "局域网同步"),
        // 联网服务
        SearchItem(title: "云端大模型", note: "OpenAI 兼容接口地址、模型、密钥与测试连接", route: .cloud, pageTitle: "云端大模型"),
        SearchItem(title: "云联想与整句补全", note: "停顿后云端补充候选词与整句，支持仅 Wi-Fi", route: .cloud, pageTitle: "云端大模型"),
        SearchItem(title: "云端释义兜底", note: "词库缺译词时自动问大模型补充并存入个人释义表", route: .cloud, pageTitle: "云端大模型"),
        SearchItem(title: "快捷翻译", note: "键盘顶部内联翻译条，边打边翻 6 种语言", route: .cloud, pageTitle: "云端大模型"),
        SearchItem(title: "语音识别", note: "系统免配置语音识别与火山引擎豆包流式识别", route: .voice, pageTitle: "语音识别"),
        // 数据 & 关于
        SearchItem(title: "导出数据备份", note: "打包个人词频、生词本、统计与常用语为 ZIP", route: .data, pageTitle: "数据"),
        SearchItem(title: "清空学习数据", note: "清空输入习惯或生词本", route: .data, pageTitle: "数据"),
        SearchItem(title: "详细诊断日志与导出", note: "开启排查日志并导出脱敏报告", route: .data, pageTitle: "数据"),
        SearchItem(title: "关于青简", note: "版本号、本地优先隐私说明与 GPL-3.0 开源许可", route: .about, pageTitle: "关于"),
    ]

    func search(_ query: String) -> [SearchItem] {
        let q = query.trimmingCharacters(in: .whitespacesAndNewlines).lowercased()
        guard !q.isEmpty else { return [] }
        let titleHits = Self.searchCatalog.filter { $0.title.lowercased().contains(q) }
        let noteHits = Self.searchCatalog.filter {
            !$0.title.lowercased().contains(q) && $0.note.lowercased().contains(q)
        }
        return titleHits + noteHits
    }
}
