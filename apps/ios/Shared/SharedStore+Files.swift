// 共享目录与文件：随包数据、用户数据、通讯录、验证码识别与霓虹灯事件。

import CoreGraphics
import Foundation

extension SharedStore {
    /// 随包只读词库与语言模型目录（mmap 源，绝不拷贝进匿名内存）。
    /// 打包时只放一份在 `QingjianKeyboard.appex/Data`，宿主 App 直接读取内嵌扩展目录，免去双倍包体积。
    static func bundledDataDirectory() -> URL? {
        if let dir = Bundle.main.url(forResource: "Data", withExtension: nil),
           FileManager.default.fileExists(atPath: dir.path) {
            return dir
        }
        if let plugIns = Bundle.main.builtInPlugInsURL {
            let extData = plugIns
                .appendingPathComponent("QingjianKeyboard.appex", isDirectory: true)
                .appendingPathComponent("Data", isDirectory: true)
            if FileManager.default.fileExists(atPath: extData.path) {
                return extData
            }
        }
        return Bundle.main.resourceURL?.appendingPathComponent("Data", isDirectory: true)
    }

    /// 个人词频与学习数据目录（优先 App Group 共享目录，否则回退到当前沙盒 Application Support）。
    static func userDataDirectory() -> URL? {
        let base: URL?
        if let groupURL = FileManager.default.containerURL(
            forSecurityApplicationGroupIdentifier: appGroupIdentifier
        ) {
            base = groupURL.appendingPathComponent("UserData", isDirectory: true)
        } else {
            base = FileManager.default.urls(
                for: .applicationSupportDirectory,
                in: .userDomainMask
            ).first?.appendingPathComponent("QingjianUser", isDirectory: true)
        }
        guard let dir = base else { return nil }
        try? FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        return dir
    }

    /// App Group 共享通讯录缓存文件（由宿主 App 在获权后写入，键盘扩展零权限直接加载）。
    static func contactsFileURL() -> URL? {
        userDataDirectory()?.appendingPathComponent("contacts.json")
    }

    static func saveContactsJson(_ json: String?) {
        guard let url = contactsFileURL() else { return }
        if let json, !json.isEmpty {
            try? json.data(using: .utf8)?.write(to: url, options: .atomic)
        } else {
            try? FileManager.default.removeItem(at: url)
        }
    }

    static func contactsFileStamp() -> String? {
        guard contactsEnabled,
              let url = contactsFileURL(),
              let attrs = try? FileManager.default.attributesOfItem(atPath: url.path) else {
            return nil
        }
        let mtime = (attrs[.modificationDate] as? Date)?.timeIntervalSince1970 ?? 0.0
        let size = (attrs[.size] as? NSNumber)?.intValue ?? 0
        return "\(mtime):\(size):\(contactDetails ? 1 : 0)"
    }

    static func loadContactsJson() -> String? {
        guard contactsEnabled,
              let url = contactsFileURL(),
              let data = try? Data(contentsOf: url),
              let json = String(data: data, encoding: .utf8),
              !json.isEmpty else {
            return nil
        }
        return json
    }

    /// 识别剪贴板文本中的短期验证码（直接调用 Rust `qingjian_core::otp::detect`）。
    static func detectOtp(in text: String) -> (code: String, contextual: Bool)? {
        var buf = [CChar](repeating: 0, count: 32)
        var contextual: UInt8 = 0
        let hit = text.withCString { cStr in
            qj_mobile_detect_otp(cStr, &buf, buf.count, &contextual)
        }
        guard hit != 0 else { return nil }
        let code = String(cString: buf)
        guard !code.isEmpty else { return nil }
        return (code, contextual != 0)
    }

    struct SyncNeonEvent: Codable {
        let phase: String
        let speed: Int64
        let at: TimeInterval
        let seq: UInt64
    }

    private static var syncNeonSeq: UInt64 = 0

    static func syncNeonEventURL() -> URL? {
        userDataDirectory()?.appendingPathComponent("clipboard-sync-neon.json")
    }

    static func publishSyncNeonEvent(phase: String, speed: Int64 = 0) {
        guard clipboardSyncNeon, let url = syncNeonEventURL() else { return }
        syncNeonSeq &+= 1
        let event = SyncNeonEvent(
            phase: phase,
            speed: speed,
            at: Date().timeIntervalSince1970,
            seq: syncNeonSeq
        )
        if let data = try? JSONEncoder().encode(event) {
            try? data.write(to: url, options: .atomic)
            postDarwinNotification(darwinClipboardNeonName)
        }
    }

    static func readSyncNeonEvent() -> SyncNeonEvent? {
        guard let url = syncNeonEventURL(),
              let data = try? Data(contentsOf: url),
              let event = try? JSONDecoder().decode(SyncNeonEvent.self, from: data) else {
            return nil
        }
        return event
    }
}
