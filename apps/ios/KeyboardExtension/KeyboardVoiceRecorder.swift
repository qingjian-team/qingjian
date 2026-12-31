import AVFoundation
import Speech
import UIKit
import WebKit

/// 键盘扩展里的录音与识别。
///
/// 扩展自己开不了麦克风，由藏在键盘里的网页视图用 `getUserMedia` 采音，PCM 送回来交给系统语音识别。
/// 网页视图用完就拆，麦克风只在说话期间开着。锁定模式等场合采不到音，走 `onFailure`。
final class KeyboardVoiceRecorder: NSObject, WKScriptMessageHandler, WKUIDelegate {
    var onLevel: ((Float) -> Void)?
    var onPartial: ((String) -> Void)?
    var onFinal: ((String) -> Void)?
    var onFailure: (() -> Void)?

    private static let format = AVAudioFormat(commonFormat: .pcmFormatFloat32, sampleRate: 16_000, channels: 1, interleaved: false)!

    /// 正常约半秒开始收音，过了这么久还没有就当这台手机录不了。
    private static let captureTimeout: TimeInterval = 4

    /// 识别服务偶尔不给最终结果，说完后最多等这么久，用最后一次的中间结果。
    private static let finalTimeout: TimeInterval = 2

    private weak var container: UIView?
    private var webView: WKWebView?
    private var request: SFSpeechAudioBufferRecognitionRequest?
    private var task: SFSpeechRecognitionTask?
    private var transcript = ""
    private var finishing = false
    private var capturing = false
    private var startedAt = CACurrentMediaTime()

    init(container: UIView) {
        self.container = container
    }

    func start() {
        startedAt = CACurrentMediaTime()
        guard startRecognition() else {
            fail("recognizer unavailable")
            return
        }
        startCapture()
        DispatchQueue.main.asyncAfter(deadline: .now() + Self.captureTimeout) { [weak self] in
            guard let self, self.webView != nil, !self.capturing else { return }
            self.fail("no audio")
        }
    }

    func finish() {
        guard !finishing else { return }
        finishing = true
        stopCapture()
        request?.endAudio()
        DispatchQueue.main.asyncAfter(deadline: .now() + Self.finalTimeout) { [weak self] in
            guard let self, self.task != nil else { return }
            self.deliver()
        }
    }

    func cancel() {
        stopCapture()
        stopRecognition()
    }

    // MARK: - 识别

    private func startRecognition() -> Bool {
        guard let recognizer = SFSpeechRecognizer(locale: SpeechSupport.locale) ?? SFSpeechRecognizer(),
              recognizer.isAvailable
        else { return false }
        let request = SFSpeechAudioBufferRecognitionRequest()
        request.shouldReportPartialResults = true
        request.addsPunctuation = true
        self.request = request
        task = recognizer.recognitionTask(with: request) { [weak self] result, error in
            DispatchQueue.main.async { self?.handle(result: result, error: error) }
        }
        return true
    }

    private func handle(result: SFSpeechRecognitionResult?, error: Error?) {
        guard task != nil else { return }
        if let result {
            transcript = result.bestTranscription.formattedString
            if result.isFinal {
                deliver()
            } else {
                onPartial?(transcript)
            }
        } else if let error {
            // 已经听出字来的，出错也把听到的交出去
            if finishing || !transcript.isEmpty {
                deliver()
            } else {
                fail("recognition: \(error)")
            }
        }
    }

    private func deliver() {
        DiagnosticsLog.info(String(format: "keyboard voice done %.1fs fp=%.1fMB", CACurrentMediaTime() - startedAt, MemoryProbe.physFootprintMB()))
        cancel()
        onFinal?(transcript)
    }

    private func fail(_ reason: String) {
        DiagnosticsLog.warn("keyboard voice failed: \(reason)")
        cancel()
        onFailure?()
    }

    private func stopRecognition() {
        task?.cancel()
        task = nil
        request = nil
    }

    // MARK: - 采音

    private func startCapture() {
        let configuration = WKWebViewConfiguration()
        configuration.websiteDataStore = .nonPersistent()
        configuration.mediaTypesRequiringUserActionForPlayback = []
        configuration.userContentController.add(WeakScriptHandler(self), name: "voice")
        // 不在视图树里或完全透明的网页视图会被系统暂停
        let web = WKWebView(frame: CGRect(x: 0, y: 0, width: 1, height: 1), configuration: configuration)
        web.alpha = 0.01
        web.isUserInteractionEnabled = false
        web.accessibilityElementsHidden = true
        web.uiDelegate = self
        container?.addSubview(web)
        webView = web
        // `getUserMedia` 只在安全来源里有；`.invalid` 域名保证不会真的连出去
        web.loadHTMLString(Self.page, baseURL: URL(string: "https://voice.invalid/"))
    }

    private func stopCapture() {
        guard let web = webView else { return }
        webView = nil
        web.evaluateJavaScript("stop()") { _, _ in
            web.configuration.userContentController.removeAllScriptMessageHandlers()
            web.removeFromSuperview()
        }
    }

    func webView(
        _ webView: WKWebView,
        requestMediaCapturePermissionFor origin: WKSecurityOrigin,
        initiatedByFrame frame: WKFrameInfo,
        type: WKMediaCaptureType,
        decisionHandler: @escaping (WKPermissionDecision) -> Void
    ) {
        decisionHandler(type == .microphone ? .grant : .deny)
    }

    func userContentController(_ controller: WKUserContentController, didReceive message: WKScriptMessage) {
        guard webView != nil, let body = message.body as? [String: String] else { return }
        if let reason = body["error"] {
            fail(reason)
        } else if let encoded = body["pcm"], let data = Data(base64Encoded: encoded) {
            append(data)
        }
    }

    private func append(_ data: Data) {
        let count = data.count / MemoryLayout<Int16>.size
        guard count > 0,
              let buffer = AVAudioPCMBuffer(pcmFormat: Self.format, frameCapacity: AVAudioFrameCount(count)),
              let channel = buffer.floatChannelData?[0]
        else { return }
        buffer.frameLength = AVAudioFrameCount(count)
        data.withUnsafeBytes { raw in
            for (index, value) in raw.bindMemory(to: Int16.self).enumerated() {
                channel[index] = Float(value) / 32_768
            }
        }
        if !capturing {
            capturing = true
            DiagnosticsLog.info(String(format: "keyboard voice capturing after %.2fs", CACurrentMediaTime() - startedAt))
        }
        request?.append(buffer)
        onLevel?(SpeechSupport.level(UnsafeBufferPointer(start: channel, count: count)))
    }

    /// 采音页：重采样到 16 kHz 单声道 Int16，约 0.1 秒一包。
    private static let page = """
    <!doctype html><script>
    const send = m => webkit.messageHandlers.voice.postMessage(m);
    let stream, context;
    function stop() {
      if (stream) stream.getTracks().forEach(t => t.stop());
      if (context) context.close();
      stream = context = null;
      return true;
    }
    addEventListener('pagehide', stop);
    (async () => {
      try {
        if (!navigator.mediaDevices) throw new Error('mediaDevices missing');
        stream = await navigator.mediaDevices.getUserMedia({ audio: { channelCount: 1, echoCancellation: false, noiseSuppression: true, autoGainControl: true } });
        context = new AudioContext();
        await context.resume();
        const source = context.createMediaStreamSource(stream);
        const node = context.createScriptProcessor(4096, 1, 1);
        const step = context.sampleRate / 16000;
        let position = 0;
        node.onaudioprocess = e => {
          const input = e.inputBuffer.getChannelData(0);
          const out = new Int16Array(Math.ceil((input.length - position) / step));
          let n = 0;
          for (; position < input.length; position += step) {
            const from = Math.floor(position), to = Math.min(input.length, Math.max(from + 1, Math.floor(position + step)));
            let sum = 0;
            for (let i = from; i < to; i++) sum += input[i];
            out[n++] = Math.max(-1, Math.min(1, sum / (to - from))) * 32767;
          }
          position -= input.length;
          const bytes = new Uint8Array(out.buffer, 0, n * 2);
          let text = '';
          for (let i = 0; i < bytes.length; i++) text += String.fromCharCode(bytes[i]);
          send({ pcm: btoa(text) });
        };
        source.connect(node);
        node.connect(context.destination);
      } catch (e) {
        send({ error: e.name + ' ' + e.message });
      }
    })();
    </script>
    """
}

/// `WKUserContentController` 强引用处理者，隔一层避免循环引用。
private final class WeakScriptHandler: NSObject, WKScriptMessageHandler {
    private weak var target: WKScriptMessageHandler?

    init(_ target: WKScriptMessageHandler) {
        self.target = target
    }

    func userContentController(_ controller: WKUserContentController, didReceive message: WKScriptMessage) {
        target?.userContentController(controller, didReceive: message)
    }
}
