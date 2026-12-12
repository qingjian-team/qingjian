// Apple Translation 框架的 C ABI 桥，仅供 macOS 输入法在「本机翻译」开关打开时使用。
// 关键约定见 QJTranslationBridge.h。所有可变状态在主 Actor；回调切到后台队列后再调 C 函数。
import AppKit
import Foundation
import SwiftUI
import Translation

// MARK: - C 字符串工具

private func allocated(_ s: String) -> UnsafeMutablePointer<CChar> {
    let utf8 = Array(s.utf8CString)
    let ptr = UnsafeMutablePointer<CChar>.allocate(capacity: utf8.count)
    ptr.initialize(from: utf8, count: utf8.count)
    return ptr
}

private func take(_ p: UnsafePointer<CChar>?) -> String {
    guard let p else { return "" }
    return String(cString: p)
}

// MARK: - Session 宿主

/// 弱引用盒：会话宿主视图只弱持有 engine，切断 engine → hostingView → rootView → engine 的环。
private final class WeakBox<T: AnyObject> {
    weak var value: T?
    init(_ value: T) { self.value = value }
}

/// 经 SwiftUI `.translationTask` 拿到 session。session 的目标语言由 Configuration 固定，
/// 换语言对要重建 Configuration 并等新 session（参考 fluid 的实测）；这里每次翻译按需重建。
@MainActor
@available(macOS 15.0, *)
private final class SessionHost: ObservableObject {
    private var configuration: TranslationSession.Configuration
    private var captured: TranslationSession?
    private let hosting: NSHostingView<AnyView>
    private let window: NSWindow

    init() {
        let pair = Self.pair("zh", "en")
        configuration = TranslationSession.Configuration(source: pair.0, target: pair.1)
        hosting = NSHostingView(rootView: AnyView(Color.clear))
        hosting.frame = NSRect(x: 0, y: 0, width: 1, height: 1)
        window = NSWindow(
            contentRect: NSRect(x: 0, y: 0, width: 1, height: 1),
            styleMask: .borderless, backing: .buffered, defer: false)
        window.contentView = hosting
        // 输入法没有主窗口，这个 1x1 隐藏窗口只为驱动 .translationTask；不抢焦点、不显示。
        window.orderFrontRegardless()
        push()
    }

    private static func pair(_ source: String, _ target: String) -> (Locale.Language, Locale.Language) {
        (Locale.Language(identifier: source), Locale.Language(identifier: target))
    }

    private func push() {
        hosting.rootView = AnyView(SessionView(box: WeakBox(self), configuration: configuration))
    }

    fileprivate func receive(_ session: TranslationSession) {
        captured = session
    }

    /// 等一个源/目标语言码都匹配的 session；有界等待，避免永久挂起。
    func readySession(source: String, target: String) async throws -> TranslationSession {
        let want = Self.pair(source, target)
        let matches = captured.map { same($0.sourceLanguage, want.0) && same($0.targetLanguage, want.1) } ?? false
        if !matches {
            captured = nil
            configuration = TranslationSession.Configuration(source: want.0, target: want.1)
            push()
        }
        let deadline = Date().addingTimeInterval(3)
        while true {
            if let s = captured, same(s.sourceLanguage, want.0), same(s.targetLanguage, want.1) {
                return s
            }
            guard Date() < deadline else { throw BridgeError.sessionNotReady }
            try await Task.sleep(nanoseconds: 20_000_000)
        }
    }

    private func same(_ a: Locale.Language?, _ b: Locale.Language) -> Bool {
        guard let a else { return false }
        let ca = a.languageCode?.identifier ?? a.minimalIdentifier
        let cb = b.languageCode?.identifier ?? b.minimalIdentifier
        return ca == cb
    }
}

private enum BridgeError: LocalizedError {
    case sessionNotReady
    case notInstalled
    case languageNotInstalled(source: String, target: String)
    case languageUnsupported(source: String, target: String)

    var errorDescription: String? {
        switch self {
        case .sessionNotReady: return "翻译会话未就绪，请重试"
        case .notInstalled: return "本机翻译不可用"
        case let .languageNotInstalled(source, target):
            return "缺少 \(source)→\(target) 语言包，请在系统设置 → 通用 → 语言与地区里下载"
        case let .languageUnsupported(source, target):
            return "本机翻译不支持 \(source)→\(target)"
        }
    }
}

@available(macOS 15.0, *)
private struct SessionView: View {
    let box: WeakBox<SessionHost>
    let configuration: TranslationSession.Configuration
    var body: some View {
        Color.clear.frame(width: 1, height: 1)
            .translationTask(configuration) { session in
                await MainActor.run { box.value?.receive(session) }
            }
    }
}

// MARK: - 单例宿主（进程内只建一个 1x1 窗口）

/// 单例持有者：@MainActor 类的 static let 惰性初始化在主线程完成，避免全局 nonisolated 上下文调 MainActor 初始化。
@MainActor
private final class SharedHolder {
    static let instance = SharedHolder()
    // 存储用 AnyObject 装（不能给存储属性标 @available）；计算属性在门控内还原成真实类型。
    private var hostAny: AnyObject?
    @available(macOS 15.0, *)
    var host: SessionHost? {
        if hostAny == nil { hostAny = SessionHost() }
        return hostAny as? SessionHost
    }
}


// MARK: - C ABI

@_cdecl("qj_tr_available")
func qj_tr_available() -> Int32 {
    if #available(macOS 15.0, *) { return 1 }
    return 0
}

@available(macOS 15.0, *)
private func localeFromCode(_ code: String) -> Locale.Language {
    Locale.Language(identifier: code.isEmpty ? "en" : code)
}

/// 语言包状态的进程内缓存。C ABI 不能阻塞（Rust 侧常从主线程调），所以异步预取后读缓存；
/// 未查过的语言对返回 3（未缓存），调用方按「未知」处理即可。
private var statusCache: [String: Int32] = [:]

/// 异步预取一对语言的状态到缓存；Rust 装配本地 provider 时调一次，随后 qj_tr_language_status 读缓存。
@_cdecl("qj_tr_prefetch_status")
func qj_tr_prefetch_status(_ source: UnsafePointer<CChar>?, _ target: UnsafePointer<CChar>?) {
    guard #available(macOS 15.0, *) else { return }
    let src = take(source)
    let dst = take(target)
    let key = "\(src)|\(dst)"
    // 捕获复制出的 Swift 字符串，不能捕获 C 指针（调用方返回后即失效）。
    Task { @MainActor in
        let status = await LanguageAvailability().status(from: localeFromCode(src), to: localeFromCode(dst))
        let code: Int32 = switch status {
        case .installed: 0
        case .supported: 1
        case .unsupported: 2
        @unknown default: 2
        }
        statusCache[key] = code
    }
}

@_cdecl("qj_tr_language_status")
func qj_tr_language_status(_ source: UnsafePointer<CChar>?, _ target: UnsafePointer<CChar>?) -> Int32 {
    guard #available(macOS 15.0, *) else { return 3 }
    let key = "\(take(source))|\(take(target))"
    return statusCache[key] ?? 3
}

@_cdecl("qj_tr_translate")
func qj_tr_translate(_ sequence: UInt64,
                     _ text: UnsafePointer<CChar>?,
                     _ source: UnsafePointer<CChar>?,
                     _ target: UnsafePointer<CChar>?,
                     _ callback: @escaping @convention(c) (UInt64, UnsafePointer<CChar>?, UnsafePointer<CChar>?, UnsafeMutableRawPointer?) -> Void,
                     _ context: UnsafeMutableRawPointer?) {
    guard #available(macOS 15.0, *) else {
        callback(sequence, nil, allocated("unavailable"), context)
        return
    }
    let original = take(text)
    let src = take(source)
    let dst = take(target)
    Task { @MainActor in
        var resultText: UnsafePointer<CChar>? = nil
        var resultError: UnsafePointer<CChar>? = nil
        do {
            // 先查语言包：未下载时 session 永远来不了（会卡到超时），直接回一个明确错误。
            let availability = await LanguageAvailability().status(from: localeFromCode(src), to: localeFromCode(dst))
            switch availability {
            case .installed: break
            case .supported:
                throw BridgeError.languageNotInstalled(source: src, target: dst)
            default:
                throw BridgeError.languageUnsupported(source: src, target: dst)
            }
            guard let host = SharedHolder.instance.host else { throw BridgeError.notInstalled }
            let session = try await host.readySession(source: src, target: dst)
            let response = try await session.translate(original)
            resultText = UnsafePointer(allocated(response.targetText))
        } catch {
            let message = (error as? LocalizedError)?.errorDescription ?? String(describing: error)
            resultError = UnsafePointer(allocated(message))
        }
        DispatchQueue.global(qos: .utility).async {
            callback(sequence, resultText, resultError, context)
        }
    }
}

@_cdecl("qj_tr_free")
func qj_tr_free(_ s: UnsafePointer<CChar>?) {
    guard let s else { return }
    UnsafeMutablePointer<CChar>(mutating: s).deallocate()
}
