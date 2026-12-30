import Darwin
import Foundation
import UIKit

/// 宿主 App 局域网剪贴板同步管理器：封装 Rust `qingjian-clipboard-sync`（SPAKE2 + Noise XX）与 Apple Bonjour（`_qjclip._tcp.`）。
final class ClipboardSyncManager: NSObject, NetServiceDelegate, NetServiceBrowserDelegate {
    static let shared = ClipboardSyncManager()
    static let didUpdateNotification = Notification.Name("QingjianClipboardSyncDidUpdate")
    static let didReceiveEventNotification = Notification.Name("QingjianClipboardSyncDidReceiveEvent")

    struct PeerInfo: Decodable {
        let id: String
        let name: String
        let status: String
        let last_seen: Int64
    }

    struct NearbyInfo: Decodable {
        let id: String
        let name: String
        let model: String
        let address: String
    }

    struct DevicesSnapshot: Decodable {
        let peers: [PeerInfo]
        let nearby: [NearbyInfo]
    }

    private final class StopToken {
        private let lock = NSLock()
        private var cancelled = false

        var isCancelled: Bool {
            lock.lock()
            defer { lock.unlock() }
            return cancelled
        }

        func cancel() {
            lock.lock()
            cancelled = true
            lock.unlock()
        }
    }

    private(set) var isRunning = false
    private(set) var ownDeviceId: String = ""
    private(set) var ownPort: Int = 0
    private var runningDeviceName: String = ""
    private var runningClipboardLimit: Int = 0
    private var publishedService: NetService?
    private var browser: NetServiceBrowser?
    private var resolvingServices: [NetService] = []
    private var serviceNameToDeviceId: [String: String] = [:]
    private var pollThread: Thread?
    private var pollToken: StopToken?
    private var darwinRegistered = false

    private override init() {
        super.init()
        registerDarwinObserver()
    }

    func defaultDeviceName() -> String {
        guard let dir = SharedStore.userDataDirectory()?.path else {
            return UIDevice.current.name
        }
        guard let ptr = dir.withCString({ qj_host_clipboard_sync_default_name($0, 1) }) else {
            return UIDevice.current.name
        }
        defer { qj_host_string_free(ptr) }
        return String(cString: ptr)
    }

    func effectiveDeviceName() -> String {
        let stored = SharedStore.clipboardSyncDeviceName
        return stored.isEmpty ? defaultDeviceName() : stored
    }

    func startIfEnabled() {
        if SharedStore.clipboardSyncEnabled {
            let desiredName = effectiveDeviceName()
            let desiredLimit = max(1, SharedStore.clipboardLimit)
            if isRunning, runningDeviceName == desiredName, runningClipboardLimit == desiredLimit {
                return
            }
            start()
        } else {
            stop()
        }
    }

    @discardableResult
    func start() -> Bool {
        stop()
        guard let userDir = SharedStore.userDataDirectory()?.path else { return false }
        let name = effectiveDeviceName()
        let model = UIDevice.current.model
        let limit = UInt32(max(1, SharedStore.clipboardLimit))

        let ok: UInt8 = userDir.withCString { dirPtr in
            name.withCString { namePtr in
                model.withCString { modelPtr in
                    qj_host_clipboard_sync_start(dirPtr, namePtr, modelPtr, limit)
                }
            }
        }
        guard ok != 0 else { return false }

        if let infoPtr = qj_host_clipboard_sync_info() {
            defer { qj_host_string_free(infoPtr) }
            let raw = String(cString: infoPtr)
            if let data = raw.data(using: .utf8),
               let obj = try? JSONSerialization.jsonObject(with: data) as? [String: Any] {
                ownDeviceId = (obj["id"] as? String) ?? ""
                ownPort = (obj["port"] as? Int) ?? 0
            }
        }

        isRunning = true
        runningDeviceName = name
        runningClipboardLimit = Int(limit)
        startBonjour(deviceId: ownDeviceId, name: name, model: model, port: ownPort)
        startPollLoop()
        NotificationCenter.default.post(name: Self.didUpdateNotification, object: nil)
        return true
    }

    func stop() {
        let wasRunning = isRunning || pollToken != nil || publishedService != nil || browser != nil
        pollToken?.cancel()
        pollToken = nil
        pollThread = nil
        stopBonjour()
        if wasRunning {
            qj_host_clipboard_sync_stop()
        }
        isRunning = false
        ownDeviceId = ""
        ownPort = 0
        runningDeviceName = ""
        runningClipboardLimit = 0
        NotificationCenter.default.post(name: Self.didUpdateNotification, object: nil)
    }

    func notifyLocalChanged() {
        guard isRunning else { return }
        qj_host_clipboard_sync_changed()
    }

    func setWatching(_ watching: Bool) {
        guard isRunning else { return }
        qj_host_clipboard_sync_watch(watching ? 1 : 0)
    }

    func devices() -> DevicesSnapshot {
        guard isRunning, let ptr = qj_host_clipboard_sync_devices() else {
            return DevicesSnapshot(peers: [], nearby: [])
        }
        defer { qj_host_string_free(ptr) }
        let raw = String(cString: ptr)
        guard let data = raw.data(using: .utf8),
              let snap = try? JSONDecoder().decode(DevicesSnapshot.self, from: data)
        else {
            return DevicesSnapshot(peers: [], nearby: [])
        }
        return snap
    }

    func beginPairing() -> String? {
        guard isRunning, let ptr = qj_host_clipboard_sync_begin_pairing() else { return nil }
        defer { qj_host_string_free(ptr) }
        return String(cString: ptr)
    }

    func cancelPairing() {
        guard isRunning else { return }
        qj_host_clipboard_sync_cancel_pairing()
    }

    func join(address: String, code: String) -> Bool {
        guard isRunning else { return false }
        let ok: UInt8 = address.withCString { aPtr in
            code.withCString { cPtr in
                qj_host_clipboard_sync_join(aPtr, cPtr)
            }
        }
        return ok != 0
    }

    func unpair(deviceId: String) {
        guard isRunning else { return }
        deviceId.withCString { ptr in
            qj_host_clipboard_sync_unpair(ptr)
        }
        NotificationCenter.default.post(name: Self.didUpdateNotification, object: nil)
    }

    // MARK: - Bonjour 发布与发现（_qjclip._tcp.）

    private func startBonjour(deviceId: String, name: String, model: String, port: Int) {
        guard !deviceId.isEmpty, port > 0 else { return }
        let instance = String(deviceId.prefix(32))
        let service = NetService(domain: "local.", type: "_qjclip._tcp.", name: instance, port: Int32(port))
        let txt: [String: Data] = [
            "id": Data(deviceId.utf8),
            "name": Data(String(name.prefix(60)).utf8),
            "model": Data(String(model.prefix(60)).utf8),
            "v": Data("1".utf8),
        ]
        service.setTXTRecord(NetService.data(fromTXTRecord: txt))
        service.delegate = self
        service.publish()
        publishedService = service

        let b = NetServiceBrowser()
        b.delegate = self
        b.searchForServices(ofType: "_qjclip._tcp.", inDomain: "local.")
        browser = b
    }

    private func stopBonjour() {
        publishedService?.stop()
        publishedService?.delegate = nil
        publishedService = nil

        browser?.stop()
        browser?.delegate = nil
        browser = nil

        for svc in resolvingServices {
            svc.stop()
            svc.delegate = nil
        }
        resolvingServices.removeAll()
        serviceNameToDeviceId.removeAll()
    }

    func netServiceBrowser(_ browser: NetServiceBrowser, didFind service: NetService, moreComing: Bool) {
        resolvingServices.append(service)
        service.delegate = self
        service.resolve(withTimeout: 8.0)
    }

    func netServiceBrowser(_ browser: NetServiceBrowser, didRemove service: NetService, moreComing: Bool) {
        resolvingServices.removeAll { $0 == service }
        if let devId = serviceNameToDeviceId.removeValue(forKey: service.name) {
            devId.withCString { qj_host_clipboard_sync_gone($0) }
        }
    }

    func netServiceDidResolveAddress(_ sender: NetService) {
        guard let txtData = sender.txtRecordData() else { return }
        let dict = NetService.dictionary(fromTXTRecord: txtData)
        let version = dict["v"].flatMap { String(data: $0, encoding: .utf8) }
        guard version == "1",
              let devId = dict["id"].flatMap({ String(data: $0, encoding: .utf8) }),
              !devId.isEmpty,
              devId != ownDeviceId
        else { return }
        let name = dict["name"].flatMap { String(data: $0, encoding: .utf8) } ?? sender.name
        let model = dict["model"].flatMap { String(data: $0, encoding: .utf8) } ?? ""
        guard let address = Self.preferredIPv4Address(from: sender.addresses, port: sender.port) else {
            return
        }
        serviceNameToDeviceId[sender.name] = devId
        devId.withCString { idPtr in
            name.withCString { namePtr in
                model.withCString { modelPtr in
                    address.withCString { addrPtr in
                        qj_host_clipboard_sync_found(idPtr, namePtr, modelPtr, addrPtr)
                    }
                }
            }
        }
    }

    private static func preferredIPv4Address(from addresses: [Data]?, port: Int) -> String? {
        guard let addresses, port > 0 else { return nil }
        for data in addresses {
            var ipStr: String?
            data.withUnsafeBytes { raw in
                guard let base = raw.baseAddress else { return }
                let sa = base.assumingMemoryBound(to: sockaddr.self)
                if sa.pointee.sa_family == sa_family_t(AF_INET) {
                    var addr = base.assumingMemoryBound(to: sockaddr_in.self).pointee.sin_addr
                    var buf = [CChar](repeating: 0, count: Int(INET_ADDRSTRLEN))
                    if inet_ntop(AF_INET, &addr, &buf, socklen_t(INET_ADDRSTRLEN)) != nil {
                        ipStr = String(cString: buf)
                    }
                }
            }
            if let ipStr, !ipStr.hasPrefix("127.") {
                return "\(ipStr):\(port)"
            }
        }
        return nil
    }

    // MARK: - 后台事件轮询与 Darwin 跨进程通知

    private func startPollLoop() {
        pollToken?.cancel()
        let token = StopToken()
        pollToken = token
        let thread = Thread { [weak self] in
            while self != nil, !token.isCancelled {
                guard let ptr = qj_host_clipboard_sync_poll(500) else { continue }
                let raw = String(cString: ptr)
                qj_host_string_free(ptr)
                guard !token.isCancelled else { break }
                guard let data = raw.data(using: .utf8),
                      let obj = try? JSONSerialization.jsonObject(with: data) as? [String: Any],
                      let type = obj["type"] as? String
                else { continue }
                DispatchQueue.main.async {
                    if type == "started" || type == "progress" || type == "finished" || type == "failed" {
                        let speed = (obj["speed"] as? NSNumber)?.int64Value ?? 0
                        SharedStore.publishSyncNeonEvent(phase: type, speed: speed)
                    }
                    if type == "finished", let text = obj["text"] as? String, !text.isEmpty {
                        // 只放在本机：进了通用剪贴板，电脑会当成新复制的又同步过来，来回循环
                        UIPasteboard.general.setObjects([text as NSString], localOnly: true, expirationDate: nil)
                    }
                    NotificationCenter.default.post(
                        name: Self.didReceiveEventNotification,
                        object: nil,
                        userInfo: obj
                    )
                    NotificationCenter.default.post(name: Self.didUpdateNotification, object: nil)
                }
            }
        }
        thread.name = "qingjian.clipboard.sync.poll"
        thread.qualityOfService = .utility
        thread.start()
        pollThread = thread
    }

    private func registerDarwinObserver() {
        guard !darwinRegistered else { return }
        darwinRegistered = true
        let center = CFNotificationCenterGetDarwinNotifyCenter()
        CFNotificationCenterAddObserver(
            center,
            nil,
            { _, _, _, _, _ in
                DispatchQueue.main.async {
                    ClipboardSyncManager.shared.notifyLocalChanged()
                }
            },
            SharedStore.darwinClipboardChangedName as CFString,
            nil,
            .deliverImmediately
        )
    }
}
