import Foundation
import Network

/// 云端大模型的网络收发：系统 `URLSession` 发请求、`NWPathMonitor` 看网络。
///
/// 请求怎么拼、被拒后怎么改写重发、正文怎么解析、什么时候发、账户失败后停多久，都按 Rust 里
/// `qingjian-predict` 的共用规则（和桌面、安卓同一份）。这里只把 Rust 给的请求原样发出去、把状态码和响应原文交回，
/// 外加取消。为什么收发不用 Rust 的网络栈（扩展内存上限、跟着系统的代理与证书设置）见 docs/notes/ios.md「云服务的收发」；
/// 改请求规则改 `qingjian-predict`，不在这里写。
final class CloudService {
    static let shared = CloudService()

    struct Config {
        let baseURL: String
        let model: String
        let apiKey: String

        var isConfigured: Bool {
            !baseURL.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
                && !model.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
                && !apiKey.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
        }

        func chatCompletionsURL() -> URL? {
            var trimmed = baseURL.trimmingCharacters(in: .whitespacesAndNewlines)
            while trimmed.hasSuffix("/") {
                trimmed.removeLast()
            }
            guard !trimmed.isEmpty else { return nil }
            if trimmed.hasSuffix("/chat/completions") {
                return URL(string: trimmed)
            }
            if trimmed.hasSuffix("/v1") {
                return URL(string: "\(trimmed)/chat/completions")
            }
            return URL(string: "\(trimmed)/v1/chat/completions")
        }
    }

    private let session: URLSession
    private let pathMonitor = NWPathMonitor()
    private let monitorQueue = DispatchQueue(label: "app.qingjian.cloud.network", qos: .utility)
    private let lock = NSLock()
    private var _isOnWifi: Bool = true
    private var _isConnected: Bool = true
    private var activePredictTask: URLSessionDataTask?
    private var activeTranslateTask: URLSessionDataTask?
    private var activeGlossTask: URLSessionDataTask?
    private let decoder = JSONDecoder()
    private var predictDelayWork: DispatchWorkItem?
    private var lastPredictSeq: UInt64 = 0

    private init() {
        let cfg = URLSessionConfiguration.ephemeral
        cfg.timeoutIntervalForRequest = 10
        cfg.timeoutIntervalForResource = 12
        cfg.waitsForConnectivity = false
        cfg.httpMaximumConnectionsPerHost = 2
        self.session = URLSession(configuration: cfg)

        pathMonitor.pathUpdateHandler = { [weak self] path in
            guard let self else { return }
            self.lock.lock()
            self._isConnected = (path.status == .satisfied)
            self._isOnWifi = path.usesInterfaceType(.wifi) || path.usesInterfaceType(.wiredEthernet)
            self.lock.unlock()
        }
        pathMonitor.start(queue: monitorQueue)
    }

    var isOnWifi: Bool {
        lock.lock()
        defer { lock.unlock() }
        return _isOnWifi
    }

    var isConnected: Bool {
        lock.lock()
        defer { lock.unlock() }
        return _isConnected
    }

    static func currentConfig() -> Config {
        Config(
            baseURL: SharedStore.cloudBaseUrl,
            model: SharedStore.cloudModel,
            apiKey: SecretStore.cloudApiKey
        )
    }

    func canRunAutomaticPredict() -> Bool {
        guard SharedStore.cloudPredict else { return false }
        guard Self.currentConfig().isConfigured else { return false }
        return !(SharedStore.cloudWifiOnly && !isOnWifi)
    }

    func canRunGlossFill() -> Bool {
        guard SharedStore.glossFill else { return false }
        guard Self.currentConfig().isConfigured else { return false }
        return !(SharedStore.cloudWifiOnly && !isOnWifi)
    }

    func cancelPredict() {
        predictDelayWork?.cancel()
        predictDelayWork = nil
        activePredictTask?.cancel()
        activePredictTask = nil
    }

    func cancelTranslate() {
        activeTranslateTask?.cancel()
        activeTranslateTask = nil
    }

    func cancelAll() {
        cancelPredict()
        cancelTranslate()
        activeGlossTask?.cancel()
        activeGlossTask = nil
    }

    // MARK: - 测试连接（宿主 App 设置页）

    func testConnection(config: Config, completion: @escaping (Result<String, Error>) -> Void) {
        guard config.isConfigured else {
            completion(.failure(CloudError.message("请先填写接口地址、模型名与密钥")))
            return
        }
        guard let url = config.chatCompletionsURL() else {
            completion(.failure(CloudError.message("接口地址格式不正确")))
            return
        }
        guard let ptr = qj_chat_connection_test(config.baseURL, config.model) else {
            completion(.failure(CloudError.message("请求体构造失败")))
            return
        }
        let start = CFAbsoluteTimeGetCurrent()
        drive(RustCall(ptr), url: url, apiKey: config.apiKey, track: { _ in }) { result in
            let elapsedMs = Int((CFAbsoluteTimeGetCurrent() - start) * 1000)
            switch result {
            case .success:
                completion(.success("连上了：\(config.model)，用时 \(elapsedMs) 毫秒"))
            case .failure(CloudError.noContent):
                completion(.failure(CloudError.message("连上了，但模型未返回内容，请换个模型试试")))
            case .failure(let error):
                completion(.failure(error))
            }
        }
    }

    // MARK: - 云联想（组句 + 问字模式）

    /// `qj_mobile_take_prediction_request_json` 交出的一条请求。
    private struct PredictionOutbound: Decodable {
        let seq: UInt64?
        let delayMs: UInt64?
        let request: OutboundRequest?
        let cancelled: Bool?

        private enum CodingKeys: String, CodingKey {
            case seq, cancelled
            case delayMs = "delay_ms"
        }

        init(from decoder: Decoder) throws {
            let container = try decoder.container(keyedBy: CodingKeys.self)
            seq = try container.decodeIfPresent(UInt64.self, forKey: .seq)
            delayMs = try container.decodeIfPresent(UInt64.self, forKey: .delayMs)
            cancelled = try container.decodeIfPresent(Bool.self, forKey: .cancelled)
            request = try? OutboundRequest(from: decoder)
        }
    }

    /// 等 Rust 算好的 `delay_ms` 再发；期间来了更新的请求就作废这条。响应（状态码与原文）连同序号交给 `onResponse`。
    func submitPredictionRequestJSON(
        _ requestJSON: String,
        onResponse: @escaping (_ seq: UInt64, _ status: UInt16, _ response: String) -> Void
    ) {
        guard let outbound = try? decoder.decode(PredictionOutbound.self, from: Data(requestJSON.utf8)) else {
            return
        }
        if outbound.cancelled == true {
            cancelPredict()
            return
        }
        guard let seq = outbound.seq, let request = outbound.request else { return }
        let config = Self.currentConfig()
        guard config.isConfigured, let url = config.chatCompletionsURL() else { return }

        lastPredictSeq = seq
        predictDelayWork?.cancel()
        let work = DispatchWorkItem { [weak self] in
            guard let self, self.lastPredictSeq == seq else { return }
            self.activePredictTask?.cancel()
            self.activePredictTask = self.send(url: url, apiKey: config.apiKey, request: request) { [weak self] status, response, error in
                DispatchQueue.main.async {
                    guard let self, self.lastPredictSeq == seq, !Self.isCancelled(error) else { return }
                    onResponse(seq, status, response)
                }
            }
        }
        predictDelayWork = work
        let delay = TimeInterval(outbound.delayMs ?? 0) / 1000
        DispatchQueue.main.asyncAfter(deadline: .now() + delay, execute: work)
    }

    // MARK: - 云端释义兜底（攒批写入个人释义表）

    /// `qj_mobile_take_gloss_request_json` 交出的一批请求。
    private struct GlossOutbound: Decodable {
        let id: UInt64
        let request: OutboundRequest

        private enum CodingKeys: String, CodingKey {
            case id
        }

        init(from decoder: Decoder) throws {
            id = try decoder.container(keyedBy: CodingKeys.self).decode(UInt64.self, forKey: .id)
            request = try OutboundRequest(from: decoder)
        }
    }

    /// 能发下一批释义：开关与配置都在、上一批已经回来。没到时候别从 Rust 取，免得取走的词发不出去。
    var canSendGloss: Bool {
        activeGlossTask == nil && canRunGlossFill()
    }

    /// 发出 Rust 给的一批释义请求；响应（状态码与原文）连同编号交给 `onResponse`。
    func submitGlossRequestJSON(
        _ requestJSON: String,
        onResponse: @escaping (_ id: UInt64, _ status: UInt16, _ response: String) -> Void
    ) {
        guard canSendGloss else { return }
        let config = Self.currentConfig()
        guard let url = config.chatCompletionsURL(),
              let outbound = try? decoder.decode(GlossOutbound.self, from: Data(requestJSON.utf8))
        else { return }

        activeGlossTask = send(url: url, apiKey: config.apiKey, request: outbound.request) { [weak self] status, response, error in
            DispatchQueue.main.async {
                self?.activeGlossTask = nil
                guard !Self.isCancelled(error) else { return }
                onResponse(outbound.id, status, response)
            }
        }
    }

    // MARK: - 快捷翻译（键盘内联翻译条）

    func translate(
        text: String,
        sourceLanguage: String,
        targetLanguage: String,
        completion: @escaping (Result<String, Error>) -> Void
    ) {
        let config = Self.currentConfig()
        guard config.isConfigured, let url = config.chatCompletionsURL() else {
            completion(.failure(CloudError.message("请先在青简「设置 → 云端大模型」填写密钥")))
            return
        }
        guard let ptr = qj_chat_translate(config.baseURL, config.model, text, sourceLanguage, targetLanguage) else {
            completion(.success(""))
            return
        }
        activeTranslateTask?.cancel()
        drive(RustCall(ptr), url: url, apiKey: config.apiKey, track: { [weak self] task in
            self?.activeTranslateTask = task
        }) { result in
            if case .failure(CloudError.noContent) = result {
                completion(.failure(CloudError.message("模型返回格式异常")))
            } else {
                completion(result)
            }
        }
    }

    // MARK: - 收发

    /// Rust 交出的一次请求：超时、额外请求头与请求体，原样发出去。
    private struct OutboundRequest: Decodable {
        let timeoutMs: UInt64
        let headers: [String: String]
        let body: String

        private enum CodingKeys: String, CodingKey {
            case headers, body
            case timeoutMs = "timeout_ms"
        }
    }

    /// 持有 Rust 开出来的一次请求，释放时交还 Rust。
    private final class RustCall {
        let ptr: OpaquePointer

        init(_ ptr: OpaquePointer) {
            self.ptr = ptr
        }

        deinit {
            qj_chat_free(ptr)
        }
    }

    /// 驱动一次 Rust 开出来的请求（翻译、测试连接）：发出去、把响应交回，Rust 说重发就照新请求再发，
    /// 直到收下结果或作罢。`track` 拿到每次发出的任务，好让调用方取消。回调都在主线程。
    private func drive(
        _ call: RustCall,
        url: URL,
        apiKey: String,
        track: @escaping (URLSessionDataTask?) -> Void,
        completion: @escaping (Result<String, Error>) -> Void
    ) {
        guard let json = qj_chat_request_json(call.ptr).map({ String(cString: $0) }),
              let request = try? decoder.decode(OutboundRequest.self, from: Data(json.utf8))
        else {
            completion(.failure(CloudError.message("请求体构造失败")))
            return
        }
        let task = send(url: url, apiKey: apiKey, request: request) { [weak self] status, response, error in
            DispatchQueue.main.async {
                guard !Self.isCancelled(error) else { return }
                switch qj_chat_feed(call.ptr, status, response) {
                case 0:
                    completion(.success(qj_chat_result(call.ptr).map { String(cString: $0) } ?? ""))
                case 1:
                    self?.drive(call, url: url, apiKey: apiKey, track: track, completion: completion)
                default:
                    completion(.failure(Self.failureError(code: qj_chat_failure(call.ptr), status: status, networkError: error)))
                }
            }
        }
        track(task)
    }

    /// 把请求原样发出去。收到 HTTP 响应（不论状态码）回状态码与原文；没收到响应时状态码为 0、原文为错误描述。
    private func send(
        url: URL,
        apiKey: String,
        request outbound: OutboundRequest,
        completion: @escaping (_ status: UInt16, _ response: String, _ error: Error?) -> Void
    ) -> URLSessionDataTask {
        var request = URLRequest(url: url)
        request.httpMethod = "POST"
        request.timeoutInterval = TimeInterval(outbound.timeoutMs) / 1000
        request.setValue("application/json", forHTTPHeaderField: "Content-Type")
        request.setValue("Bearer \(apiKey.trimmingCharacters(in: .whitespacesAndNewlines))", forHTTPHeaderField: "Authorization")
        for (name, value) in outbound.headers {
            request.setValue(value, forHTTPHeaderField: name)
        }
        request.httpBody = Data(outbound.body.utf8)

        let task = session.dataTask(with: request) { data, response, error in
            if let error {
                if !Self.isCancelled(error) {
                    DiagnosticsLog.warn("cloud request failed err=\(error.localizedDescription)")
                }
                completion(0, error.localizedDescription, error)
                return
            }
            let status = UInt16(clamping: (response as? HTTPURLResponse)?.statusCode ?? 0)
            completion(status, data.map { String(decoding: $0, as: UTF8.self) } ?? "", nil)
        }
        task.resume()
        return task
    }

    private static func isCancelled(_ error: Error?) -> Bool {
        (error as NSError?)?.code == NSURLErrorCancelled
    }

    /// Rust 给的作罢原因（`qj_chat_failure`）换成给用户看的提示。
    private static func failureError(code: UInt8, status: UInt16, networkError: Error?) -> Error {
        switch code {
        case 1:
            return CloudError.message("密钥无效、余额不足或没有权限 (HTTP \(status))")
        case 3, 5:
            return CloudError.noContent
        case 4:
            return CloudError.message("模型把额度都花在思考上了，没给出内容，请换个模型试试")
        default:
            if let networkError {
                if (networkError as NSError).code == NSURLErrorTimedOut {
                    return CloudError.message("请求超时，请检查接口地址和网络")
                }
                return CloudError.message("连不上：\(networkError.localizedDescription)")
            }
            return CloudError.message("服务返回 HTTP \(status)")
        }
    }

    enum CloudError: LocalizedError {
        case message(String)
        /// 收到了响应，但没有正文或解析不出结果；调用方按场景给提示。
        case noContent

        var errorDescription: String? {
            switch self {
            case .message(let msg):
                return msg
            case .noContent:
                return "模型未返回内容"
            }
        }
    }
}
