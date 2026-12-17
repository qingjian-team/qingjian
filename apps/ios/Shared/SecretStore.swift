import Foundation
import Security

/// 基于 iOS Keychain 共享访问组的密钥存储（宿主 App 与键盘扩展共享，绝不写入 UserDefaults 或日志）。
///
/// 两个 Target 的 entitlements 均将 `$(AppIdentifierPrefix)app.qingjian.inputmethod` 置于
/// `keychain-access-groups` 首位，因此省略 `kSecAttrAccessGroup` 时系统自动读写同一共享组，无需硬编码 Team ID。
enum SecretStore {
    private static let service = "app.qingjian.inputmethod.secrets"
    private static let cloudApiKeyAccount = "cloud_api_key"
    private static let voiceApiKeyAccount = "voice_api_key"

    static var cloudApiKey: String {
        get { read(account: cloudApiKeyAccount) ?? "" }
        set { write(newValue.trimmingCharacters(in: .whitespacesAndNewlines), account: cloudApiKeyAccount) }
    }

    static var voiceApiKey: String {
        get { read(account: voiceApiKeyAccount) ?? "" }
        set { write(newValue.trimmingCharacters(in: .whitespacesAndNewlines), account: voiceApiKeyAccount) }
    }

    static var hasCloudApiKey: Bool {
        !cloudApiKey.isEmpty
    }

    static var hasVoiceApiKey: Bool {
        !voiceApiKey.isEmpty
    }

    static func maskedPreview(_ secret: String) -> String {
        let trimmed = secret.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty else { return "未设置" }
        if trimmed.count <= 8 {
            return String(repeating: "•", count: trimmed.count)
        }
        return "\(trimmed.prefix(4))••••\(trimmed.suffix(4))"
    }

    private static func read(account: String) -> String? {
        let query: [String: Any] = [
            kSecClass as String: kSecClassGenericPassword,
            kSecAttrService as String: service,
            kSecAttrAccount as String: account,
            kSecReturnData as String: true,
            kSecMatchLimit as String: kSecMatchLimitOne,
        ]
        var item: CFTypeRef?
        let status = SecItemCopyMatching(query as CFDictionary, &item)
        guard status == errSecSuccess, let data = item as? Data else {
            return nil
        }
        return String(data: data, encoding: .utf8)
    }

    private static func write(_ value: String, account: String) {
        let baseQuery: [String: Any] = [
            kSecClass as String: kSecClassGenericPassword,
            kSecAttrService as String: service,
            kSecAttrAccount as String: account,
        ]
        if value.isEmpty {
            SecItemDelete(baseQuery as CFDictionary)
            return
        }
        guard let data = value.data(using: .utf8) else { return }
        let updateAttributes: [String: Any] = [
            kSecValueData as String: data,
            kSecAttrAccessible as String: kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly,
        ]
        let updateStatus = SecItemUpdate(baseQuery as CFDictionary, updateAttributes as CFDictionary)
        if updateStatus == errSecItemNotFound {
            var addQuery = baseQuery
            addQuery[kSecValueData as String] = data
            addQuery[kSecAttrAccessible as String] = kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly
            SecItemAdd(addQuery as CFDictionary, nil)
        }
    }
}
