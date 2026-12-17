import Foundation

/// 宿主 App ↔ 键盘扩展（`.appex`）跨进程语音协同通道（基于 App Group + Darwin Notification）。
///
/// iOS 键盘扩展里常见的做法：
/// - 宿主 App 在用户首次授权后通过 `UIBackgroundModes = audio` 维持短期后台音频待命（5 分钟无操作自动释放）；
/// - 键盘扩展检测到 `isRelayAlive() == true` 时，直接拉起 Rust 全自绘 `VoicePanel`（24 根波形 + 弧形撤回/发送），
///   无需离开当前 App 即可实时显示波形、边说边上屏 `setMarkedText`。
enum VoiceRelayIPC {
    static let cmdStartNotification = "app.qingjian.voice.cmd.start"
    static let cmdFinishNotification = "app.qingjian.voice.cmd.finish"
    static let cmdCancelNotification = "app.qingjian.voice.cmd.cancel"
    static let stateChangedNotification = "app.qingjian.voice.state.changed"

    private static let relayHeartbeatKey = "qingjian.voice_relay.heartbeat"
    private static let relayActiveKey = "qingjian.voice_relay.active"
    private static let relayExpiresAtKey = "qingjian.voice_relay.expires_at"
    private static let cmdSessionIdKey = "qingjian.voice_relay.cmd_session_id"

    struct Snapshot: Codable {
        var sessionId: String
        var state: String // standby | recording | recognizing | final | error | cancelled
        var level: Float
        var partialText: String
        var finalText: String
        var errorText: String
        var seq: UInt64
        var updatedAt: TimeInterval

        static let empty = Snapshot(
            sessionId: "",
            state: "standby",
            level: 0,
            partialText: "",
            finalText: "",
            errorText: "",
            seq: 0,
            updatedAt: 0
        )
    }

    private static func snapshotURL() -> URL? {
        SharedStore.userDataDirectory()?.appendingPathComponent("voice-relay-state.json")
    }

    // MARK: - 宿主侧心跳与状态发布

    static func setRelayAlive(_ alive: Bool, expiresAt: TimeInterval = 0) {
        let d = SharedStore.defaults
        d.set(alive, forKey: relayActiveKey)
        d.set(alive ? Date().timeIntervalSince1970 : 0, forKey: relayHeartbeatKey)
        d.set(alive ? expiresAt : 0, forKey: relayExpiresAtKey)
    }

    static func touchHeartbeat(expiresAt: TimeInterval) {
        let d = SharedStore.defaults
        d.set(true, forKey: relayActiveKey)
        d.set(Date().timeIntervalSince1970, forKey: relayHeartbeatKey)
        d.set(expiresAt, forKey: relayExpiresAtKey)
    }

    static func isRelayAlive(maxStaleSeconds: TimeInterval = 6.5) -> Bool {
        let d = SharedStore.defaults
        guard d.bool(forKey: relayActiveKey) else { return false }
        let hb = d.double(forKey: relayHeartbeatKey)
        return (Date().timeIntervalSince1970 - hb) <= maxStaleSeconds
    }

    static func relayRemainingSeconds() -> Int {
        guard isRelayAlive() else { return 0 }
        let exp = SharedStore.defaults.double(forKey: relayExpiresAtKey)
        return max(0, Int(exp - Date().timeIntervalSince1970))
    }

    static func writeSnapshot(_ snap: Snapshot) {
        guard let url = snapshotURL(),
              let data = try? JSONEncoder().encode(snap)
        else { return }
        try? data.write(to: url, options: .atomic)
        SharedStore.postDarwinNotification(stateChangedNotification)
    }

    static func readSnapshot() -> Snapshot {
        guard let url = snapshotURL(),
              let data = try? Data(contentsOf: url),
              let snap = try? JSONDecoder().decode(Snapshot.self, from: data)
        else { return .empty }
        return snap
    }

    // MARK: - 键盘扩展 → 宿主指令

    static func sendStart(sessionId: String) {
        SharedStore.defaults.set(sessionId, forKey: cmdSessionIdKey)
        SharedStore.postDarwinNotification(cmdStartNotification)
    }

    static func sendFinish(sessionId: String) {
        SharedStore.defaults.set(sessionId, forKey: cmdSessionIdKey)
        SharedStore.postDarwinNotification(cmdFinishNotification)
    }

    static func sendCancel(sessionId: String) {
        SharedStore.defaults.set(sessionId, forKey: cmdSessionIdKey)
        SharedStore.postDarwinNotification(cmdCancelNotification)
    }

    static func latestCommandSessionId() -> String {
        SharedStore.defaults.string(forKey: cmdSessionIdKey) ?? ""
    }
}
