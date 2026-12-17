import AVFoundation
import Foundation
import Speech

/// 宿主 App 后台语音协同引擎（`UIBackgroundModes = audio`）。
///
/// 工作机制（iOS 键盘扩展用不了麦克风，由宿主 App 在后台代录）：
/// 1. 用户首次在系统键盘点麦克风跳回宿主 App，调用 `armBackgroundRelay()` 激活 `.playAndRecord` 音频会话与极低功耗静音保活；
/// 2. 用户切回原来的应用后，宿主进程保持待命（默认 5 分钟无语音自动释放），收到扩展发来的 Darwin 通知后立即后台开麦识别；
/// 3. 实时把音量与 `partial` / `final` 文本写入 App Group 并广播回键盘扩展，驱动键盘内 Rust 自绘 `VoicePanel`。
final class VoiceRelayHost {
    static let shared = VoiceRelayHost()
    static let statusChangedNotification = Notification.Name("QingjianVoiceRelayHostStatusChanged")

    private static let idleTimeoutSeconds: TimeInterval = 5 * 60

    private(set) var isArmed = false
    private(set) var expiresAt: TimeInterval = 0

    private let manager = VoiceInputManager()
    private let keepAliveEngine = AVAudioEngine()
    private let silentPlayer = AVAudioPlayerNode()
    private var heartbeatTimer: Timer?
    private var currentSessionId = ""
    private var seq: UInt64 = 0
    private var lastLevelWriteAt: CFTimeInterval = 0
    private var darwinRegistered = false

    private init() {
        manager.keepAudioSessionActive = true
        bindManager()
        registerDarwinCommands()
    }

    /// 激活后台音频待命（必须在宿主 App 处于前台时首次调用）。
    func armBackgroundRelay(completion: ((Bool, String?) -> Void)? = nil) {
        AVAudioSession.sharedInstance().requestRecordPermission { [weak self] micGranted in
            guard let self else { return }
            guard micGranted else {
                DispatchQueue.main.async {
                    completion?(false, "未获得麦克风权限，请到系统设置开启")
                }
                return
            }
            let proceed = {
                DispatchQueue.main.async {
                    let ok = self.startStandbySession()
                    completion?(ok, ok ? nil : "无法激活后台音频会话")
                }
            }
            if SharedStore.voiceProvider == "volcengine" {
                proceed()
            } else {
                SFSpeechRecognizer.requestAuthorization { status in
                    DispatchQueue.main.async {
                        if status == .authorized {
                            proceed()
                        } else {
                            completion?(false, "未获得系统语音识别权限，请到系统设置开启")
                        }
                    }
                }
            }
        }
    }

    func disarmBackgroundRelay() {
        manager.cancel()
        heartbeatTimer?.invalidate()
        heartbeatTimer = nil
        stopSilentKeepAlive()
        try? AVAudioSession.sharedInstance().setActive(false, options: .notifyOthersOnDeactivation)
        isArmed = false
        expiresAt = 0
        currentSessionId = ""
        VoiceRelayIPC.setRelayAlive(false)
        publishSnapshot(state: "standby", level: 0, partial: "", finalText: "", error: "")
        NotificationCenter.default.post(name: Self.statusChangedNotification, object: nil)
    }

    private func startStandbySession() -> Bool {
        let session = AVAudioSession.sharedInstance()
        do {
            try session.setCategory(
                .playAndRecord,
                mode: .measurement,
                options: [.defaultToSpeaker, .allowBluetoothHFP, .mixWithOthers]
            )
            try session.setActive(true)
        } catch {
            DiagnosticsLog.warn("voice relay session activate failed: \(error.localizedDescription)")
            return false
        }

        startSilentKeepAlive()
        isArmed = true
        bumpExpiry()
        VoiceRelayIPC.setRelayAlive(true, expiresAt: expiresAt)
        publishSnapshot(state: "standby", level: 0, partial: "", finalText: "", error: "")

        heartbeatTimer?.invalidate()
        heartbeatTimer = Timer.scheduledTimer(withTimeInterval: 2.0, repeats: true) { [weak self] _ in
            self?.tickHeartbeat()
        }
        NotificationCenter.default.post(name: Self.statusChangedNotification, object: nil)
        return true
    }

    private func bumpExpiry() {
        expiresAt = Date().timeIntervalSince1970 + Self.idleTimeoutSeconds
    }

    private func tickHeartbeat() {
        guard isArmed else { return }
        let now = Date().timeIntervalSince1970
        if now >= expiresAt && manager.state == .idle {
            DiagnosticsLog.info("voice relay auto-disarmed after idle timeout")
            disarmBackgroundRelay()
            return
        }
        VoiceRelayIPC.touchHeartbeat(expiresAt: expiresAt)
        NotificationCenter.default.post(name: Self.statusChangedNotification, object: nil)
    }

    /// 播放极低功耗零振幅 PCM 静音缓冲，使 iOS 在切换回第三方 App 后仍允许本进程响应录音指令。
    private func startSilentKeepAlive() {
        if keepAliveEngine.isRunning { return }
        if !keepAliveEngine.attachedNodes.contains(silentPlayer) {
            keepAliveEngine.attach(silentPlayer)
        }
        let format = AVAudioFormat(standardFormatWithSampleRate: 8_000, channels: 1)!
        keepAliveEngine.connect(silentPlayer, to: keepAliveEngine.mainMixerNode, format: format)
        keepAliveEngine.mainMixerNode.outputVolume = 0.0
        guard let buffer = AVAudioPCMBuffer(pcmFormat: format, frameCapacity: 8_000) else { return }
        buffer.frameLength = 8_000
        if let ch = buffer.floatChannelData?[0] {
            ch.initialize(repeating: 0.0, count: 8_000)
        }
        do {
            try keepAliveEngine.start()
            silentPlayer.scheduleBuffer(buffer, at: nil, options: .loops)
            silentPlayer.play()
        } catch {
            DiagnosticsLog.warn("voice relay keepAlive start failed: \(error.localizedDescription)")
        }
    }

    private func stopSilentKeepAlive() {
        if silentPlayer.isPlaying {
            silentPlayer.stop()
        }
        if keepAliveEngine.isRunning {
            keepAliveEngine.stop()
        }
    }

    // MARK: - 响应键盘扩展指令

    private func registerDarwinCommands() {
        guard !darwinRegistered else { return }
        darwinRegistered = true
        let center = CFNotificationCenterGetDarwinNotifyCenter()
        CFNotificationCenterAddObserver(
            center,
            nil,
            { _, _, _, _, _ in
                DispatchQueue.main.async { VoiceRelayHost.shared.handleRemoteStart() }
            },
            VoiceRelayIPC.cmdStartNotification as CFString,
            nil,
            .deliverImmediately
        )
        CFNotificationCenterAddObserver(
            center,
            nil,
            { _, _, _, _, _ in
                DispatchQueue.main.async { VoiceRelayHost.shared.handleRemoteFinish() }
            },
            VoiceRelayIPC.cmdFinishNotification as CFString,
            nil,
            .deliverImmediately
        )
        CFNotificationCenterAddObserver(
            center,
            nil,
            { _, _, _, _, _ in
                DispatchQueue.main.async { VoiceRelayHost.shared.handleRemoteCancel() }
            },
            VoiceRelayIPC.cmdCancelNotification as CFString,
            nil,
            .deliverImmediately
        )
    }

    private func handleRemoteStart() {
        guard isArmed else { return }
        bumpExpiry()
        currentSessionId = VoiceRelayIPC.latestCommandSessionId()
        DiagnosticsLog.info("voice relay remote start session=\(currentSessionId.prefix(8))")
        manager.cancel()
        publishSnapshot(state: "recording", level: 0, partial: "", finalText: "", error: "")
        manager.start()
    }

    private func handleRemoteFinish() {
        guard isArmed, manager.state == .recording else { return }
        bumpExpiry()
        publishSnapshot(state: "recognizing", level: 0, partial: "", finalText: "", error: "")
        manager.finish()
    }

    private func handleRemoteCancel() {
        guard isArmed else { return }
        bumpExpiry()
        manager.cancel()
        publishSnapshot(state: "cancelled", level: 0, partial: "", finalText: "", error: "")
    }

    private func bindManager() {
        manager.onLevel = { [weak self] level in
            guard let self, self.isArmed, self.manager.state == .recording else { return }
            let now = CACurrentMediaTime()
            guard now - self.lastLevelWriteAt >= 0.055 else { return }
            self.lastLevelWriteAt = now
            self.publishSnapshot(state: "recording", level: level, partial: nil, finalText: "", error: "")
        }
        manager.onPartial = { [weak self] text in
            guard let self, self.isArmed else { return }
            self.bumpExpiry()
            self.publishSnapshot(state: "recording", level: nil, partial: text, finalText: "", error: "")
        }
        manager.onFinal = { [weak self] text in
            guard let self, self.isArmed else { return }
            self.bumpExpiry()
            self.publishSnapshot(state: "final", level: 0, partial: text, finalText: text, error: "")
        }
        manager.onError = { [weak self] message in
            guard let self, self.isArmed else { return }
            self.publishSnapshot(state: "error", level: 0, partial: "", finalText: "", error: message)
        }
    }

    private var lastPublishedPartial = ""
    private var lastPublishedLevel: Float = 0

    private func publishSnapshot(
        state: String,
        level: Float?,
        partial: String?,
        finalText: String,
        error: String
    ) {
        if let level { lastPublishedLevel = level }
        if let partial { lastPublishedPartial = partial }
        seq &+= 1
        let snap = VoiceRelayIPC.Snapshot(
            sessionId: currentSessionId,
            state: state,
            level: lastPublishedLevel,
            partialText: lastPublishedPartial,
            finalText: finalText,
            errorText: error,
            seq: seq,
            updatedAt: Date().timeIntervalSince1970
        )
        VoiceRelayIPC.writeSnapshot(snap)
    }
}
