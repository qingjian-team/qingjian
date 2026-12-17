import AVFoundation
import Foundation
import Speech

/// 宿主 App 统一语音识别引擎：支持 Apple 系统 `SFSpeechRecognizer`（免配置默认）与火山引擎豆包流式（复用 Rust `qingjian-voice`）。
final class VoiceInputManager {
    enum State {
        case idle
        case recording
        case finishing
    }

    var onPartial: ((String) -> Void)?
    var onFinal: ((String) -> Void)?
    var onError: ((String) -> Void)?
    var onLevel: ((Float) -> Void)?
    var onStateChanged: ((State) -> Void)?
    /// 后台音频待命期间保持 `AVAudioSession` 活跃，避免单次录音结束后被 iOS 挂起后台进程。
    var keepAudioSessionActive: Bool = false

    private(set) var state: State = .idle {
        didSet { onStateChanged?(state) }
    }

    private let audioEngine = AVAudioEngine()
    private var speechRecognizer: SFSpeechRecognizer?
    private var recognitionRequest: SFSpeechAudioBufferRecognitionRequest?
    private var recognitionTask: SFSpeechRecognitionTask?
    private var volcenginePollTimer: Timer?
    private var volcengineConverter: AVAudioConverter?
    private var activeProvider: String = "apple"
    private var lastTranscript: String = ""

    deinit {
        cancel()
    }

    static func localeIdentifier(for language: String) -> String {
        switch language.uppercased() {
        case "ENGLISH", "EN": return "en-US"
        case "JAPANESE", "JA": return "ja-JP"
        default: return "zh-CN"
        }
    }

    func start() {
        guard state == .idle else { return }
        lastTranscript = ""
        let provider = SharedStore.voiceProvider
        activeProvider = provider

        if provider == "volcengine" {
            guard SecretStore.hasVoiceApiKey else {
                onError?("请先在「设置 → 语音识别」填写火山引擎 API Key，或切换为系统语音识别")
                return
            }
            requestMicPermission { [weak self] granted in
                guard let self else { return }
                if !granted {
                    self.onError?("未获得麦克风权限，请到系统设置开启青简的麦克风访问")
                    return
                }
                self.startVolcengine()
            }
        } else {
            requestMicPermission { [weak self] micGranted in
                guard let self else { return }
                if !micGranted {
                    self.onError?("未获得麦克风权限，请到系统设置开启青简的麦克风访问")
                    return
                }
                SFSpeechRecognizer.requestAuthorization { status in
                    DispatchQueue.main.async {
                        guard status == .authorized else {
                            self.onError?("未获得系统语音识别权限，请到系统设置开启")
                            return
                        }
                        self.startAppleSpeech()
                    }
                }
            }
        }
    }

    func finish() {
        guard state == .recording else { return }
        state = .finishing
        stopAudioCapture()
        if activeProvider == "volcengine" {
            qj_host_voice_finish()
        } else {
            recognitionRequest?.endAudio()
            let fallbackText = lastTranscript
            DispatchQueue.main.asyncAfter(deadline: .now() + 1.2) { [weak self] in
                guard let self, self.state == .finishing else { return }
                self.cleanupAppleSpeech()
                self.state = .idle
                self.onFinal?(fallbackText)
            }
        }
    }

    func cancel() {
        stopAudioCapture()
        volcenginePollTimer?.invalidate()
        volcenginePollTimer = nil
        volcengineConverter = nil
        if activeProvider == "volcengine" {
            qj_host_voice_cancel()
        }
        cleanupAppleSpeech()
        if state != .idle {
            state = .idle
        }
    }

    static func testVolcengineConnection(completion: @escaping (_ ok: Bool, _ message: String) -> Void) {
        let key = SecretStore.voiceApiKey
        let resourceId = SharedStore.voiceResourceId
        DispatchQueue.global(qos: .userInitiated).async {
            let ptr = key.withCString { kStr in
                resourceId.withCString { rStr in
                    qj_host_voice_test(kStr, rStr)
                }
            }
            var ok = false
            var msg = "连接测试失败"
            if let ptr {
                defer { qj_host_string_free(ptr) }
                let raw = String(cString: ptr)
                if let data = raw.data(using: .utf8),
                   let obj = try? JSONSerialization.jsonObject(with: data) as? [String: Any] {
                    ok = (obj["ok"] as? Bool) ?? false
                    msg = (obj["message"] as? String) ?? msg
                }
            }
            DispatchQueue.main.async {
                completion(ok, msg)
            }
        }
    }

    // MARK: - Apple SFSpeechRecognizer

    private func startAppleSpeech() {
        let locale = Locale(identifier: Self.localeIdentifier(for: SharedStore.language))
        guard let recognizer = SFSpeechRecognizer(locale: locale) ?? SFSpeechRecognizer(),
              recognizer.isAvailable
        else {
            onError?("系统语音识别服务当前不可用")
            return
        }
        speechRecognizer = recognizer

        do {
            try activateAudioSession()
        } catch {
            onError?("无法启动麦克风会话：\(error.localizedDescription)")
            return
        }

        let request = SFSpeechAudioBufferRecognitionRequest()
        request.shouldReportPartialResults = true
        request.addsPunctuation = true
        recognitionRequest = request

        let inputNode = audioEngine.inputNode
        let format = inputNode.outputFormat(forBus: 0)
        inputNode.removeTap(onBus: 0)
        inputNode.installTap(onBus: 0, bufferSize: 1024, format: format) { [weak self] buffer, _ in
            request.append(buffer)
            let level = Self.computeNormalizedLevel(buffer: buffer)
            DispatchQueue.main.async {
                self?.onLevel?(level)
            }
        }

        audioEngine.prepare()
        do {
            try audioEngine.start()
        } catch {
            stopAudioCapture()
            onError?("麦克风启动失败：\(error.localizedDescription)")
            return
        }

        state = .recording
        recognitionTask = recognizer.recognitionTask(with: request) { [weak self] result, error in
            guard let self else { return }
            if let result {
                let text = result.bestTranscription.formattedString
                self.lastTranscript = text
                if result.isFinal {
                    self.stopAudioCapture()
                    self.cleanupAppleSpeech()
                    self.state = .idle
                    self.onFinal?(text)
                } else {
                    self.onPartial?(text)
                }
            } else if let error {
                let wasFinishing = (self.state == .finishing)
                let saved = self.lastTranscript
                self.stopAudioCapture()
                self.cleanupAppleSpeech()
                self.state = .idle
                if wasFinishing && !saved.isEmpty {
                    self.onFinal?(saved)
                } else {
                    self.onError?(error.localizedDescription)
                }
            }
        }
    }

    private func cleanupAppleSpeech() {
        recognitionTask?.cancel()
        recognitionTask = nil
        recognitionRequest = nil
        speechRecognizer = nil
    }

    // MARK: - 火山引擎豆包流式（Rust qingjian-voice）

    private func startVolcengine() {
        let key = SecretStore.voiceApiKey
        let resourceId = SharedStore.voiceResourceId
        let started: UInt8 = key.withCString { kStr in
            resourceId.withCString { rStr in
                qj_host_voice_start(kStr, rStr, 16_000)
            }
        }
        guard started != 0 else {
            onError?("无法启动火山引擎语音识别，请检查密钥与网络")
            return
        }

        do {
            try activateAudioSession()
        } catch {
            qj_host_voice_cancel()
            onError?("无法启动麦克风会话：\(error.localizedDescription)")
            return
        }

        let inputNode = audioEngine.inputNode
        let inputFormat = inputNode.outputFormat(forBus: 0)
        guard let targetFormat = AVAudioFormat(
            commonFormat: .pcmFormatInt16,
            sampleRate: 16_000,
            channels: 1,
            interleaved: true
        ), let converter = AVAudioConverter(from: inputFormat, to: targetFormat) else {
            qj_host_voice_cancel()
            onError?("音频重采样初始化失败")
            return
        }
        volcengineConverter = converter

        inputNode.removeTap(onBus: 0)
        inputNode.installTap(onBus: 0, bufferSize: 1600, format: inputFormat) { [weak self] buffer, _ in
            guard let self else { return }
            let level = Self.computeNormalizedLevel(buffer: buffer)
            DispatchQueue.main.async {
                self.onLevel?(level)
            }
            let ratio = 16_000.0 / max(1.0, inputFormat.sampleRate)
            let outCapacity = AVAudioFrameCount(Double(buffer.frameLength) * ratio) + 64
            guard let outBuf = AVAudioPCMBuffer(pcmFormat: targetFormat, frameCapacity: outCapacity) else {
                return
            }
            var consumed = false
            var convError: NSError?
            let status = converter.convert(to: outBuf, error: &convError) { _, outStatus in
                if consumed {
                    outStatus.pointee = .noDataNow
                    return nil
                }
                consumed = true
                outStatus.pointee = .haveData
                return buffer
            }
            if status != .error, let ptr = outBuf.int16ChannelData?.pointee, outBuf.frameLength > 0 {
                qj_host_voice_feed(ptr, Int(outBuf.frameLength))
            }
        }

        audioEngine.prepare()
        do {
            try audioEngine.start()
        } catch {
            stopAudioCapture()
            qj_host_voice_cancel()
            onError?("麦克风启动失败：\(error.localizedDescription)")
            return
        }

        state = .recording
        volcenginePollTimer?.invalidate()
        volcenginePollTimer = Timer.scheduledTimer(withTimeInterval: 0.1, repeats: true) { [weak self] _ in
            self?.pollVolcengineEvents()
        }
    }

    private func pollVolcengineEvents() {
        while let ptr = qj_host_voice_poll() {
            defer { qj_host_string_free(ptr) }
            let raw = String(cString: ptr)
            guard let data = raw.data(using: .utf8),
                  let obj = try? JSONSerialization.jsonObject(with: data) as? [String: Any],
                  let type = obj["type"] as? String
            else { continue }
            let text = (obj["text"] as? String) ?? ""
            switch type {
            case "partial":
                lastTranscript = text
                onPartial?(text)
            case "final":
                lastTranscript = text
                stopAudioCapture()
                volcenginePollTimer?.invalidate()
                volcenginePollTimer = nil
                volcengineConverter = nil
                state = .idle
                onFinal?(text)
                return
            case "error":
                stopAudioCapture()
                volcenginePollTimer?.invalidate()
                volcenginePollTimer = nil
                volcengineConverter = nil
                state = .idle
                onError?(text.isEmpty ? "语音识别失败" : text)
                return
            default:
                break
            }
        }
    }

    // MARK: - 音频公共工具

    private func requestMicPermission(completion: @escaping (Bool) -> Void) {
        AVAudioSession.sharedInstance().requestRecordPermission { granted in
            DispatchQueue.main.async {
                completion(granted)
            }
        }
    }

    private func activateAudioSession() throws {
        let session = AVAudioSession.sharedInstance()
        if keepAudioSessionActive {
            try session.setCategory(
                .playAndRecord,
                mode: .measurement,
                options: [.defaultToSpeaker, .allowBluetoothHFP, .mixWithOthers]
            )
        } else {
            try session.setCategory(.record, mode: .measurement, options: .duckOthers)
        }
        try session.setActive(true, options: .notifyOthersOnDeactivation)
    }

    private func stopAudioCapture() {
        if audioEngine.isRunning {
            audioEngine.stop()
        }
        audioEngine.inputNode.removeTap(onBus: 0)
        if !keepAudioSessionActive {
            try? AVAudioSession.sharedInstance().setActive(false, options: .notifyOthersOnDeactivation)
        }
    }

    private static func computeNormalizedLevel(buffer: AVAudioPCMBuffer) -> Float {
        guard let data = buffer.floatChannelData?[0], buffer.frameLength > 0 else { return 0 }
        let n = Int(buffer.frameLength)
        var sumSq: Float = 0
        for i in 0..<n {
            let s = data[i]
            sumSq += s * s
        }
        let rms = sqrt(sumSq / Float(n))
        let db = 20 * log10(max(rms, 1e-6))
        // -55..-15 dB 映射到 0..1
        return max(0, min(1, (db + 55.0) / 40.0))
    }
}
