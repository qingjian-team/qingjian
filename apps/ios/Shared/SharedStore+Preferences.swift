// 键盘与宿主共用的偏好读写，存在 App Group 的 UserDefaults 里。

import CoreGraphics
import Foundation

extension SharedStore {
    static var themeId: String {
        get { defaults.string(forKey: themeKey) ?? "qingjian" }
        set { defaults.set(newValue, forKey: themeKey) }
    }

    static var traditional: Bool {
        get { defaults.bool(forKey: traditionalKey) }
        set { defaults.set(newValue, forKey: traditionalKey) }
    }

    static var heightPercent: Int {
        get {
            let stored = defaults.integer(forKey: heightPercentKey)
            return stored == 0 ? 100 : max(70, min(150, stored))
        }
        set { defaults.set(max(70, min(150, newValue)), forKey: heightPercentKey) }
    }

    static var haptic: Bool {
        get { bool(forKey: hapticKey, defaultValue: true) }
        set {
            defaults.set(newValue, forKey: hapticKey)
            if !newValue {
                defaults.set(0, forKey: hapticLevelKey)
            } else if defaults.object(forKey: hapticLevelKey) != nil && defaults.integer(forKey: hapticLevelKey) == 0 {
                defaults.set(2, forKey: hapticLevelKey)
            }
        }
    }

    static var keyPopup: Bool {
        get { bool(forKey: keyPopupKey, defaultValue: true) }
        set { defaults.set(newValue, forKey: keyPopupKey) }
    }

    static var fullscreenAdapt: Bool {
        get { bool(forKey: fullscreenAdaptKey, defaultValue: true) }
        set { defaults.set(newValue, forKey: fullscreenAdaptKey) }
    }

    static var keepChinese: Bool {
        get { bool(forKey: keepChineseKey, defaultValue: true) }
        set { defaults.set(newValue, forKey: keepChineseKey) }
    }

    /// 面板常用手排布：`"STANDARD"` / `"LEFT_THUMB"` / `"RIGHT_THUMB"`；兼容老版本的 `leftThumbKey`。
    static var arrangement: String {
        get {
            if let stored = defaults.string(forKey: arrangementKey),
               stored == "STANDARD" || stored == "LEFT_THUMB" || stored == "RIGHT_THUMB" {
                return stored
            }
            return defaults.bool(forKey: leftThumbKey) ? "LEFT_THUMB" : "STANDARD"
        }
        set {
            let normalized = (newValue == "LEFT_THUMB" || newValue == "RIGHT_THUMB") ? newValue : "STANDARD"
            defaults.set(normalized, forKey: arrangementKey)
            defaults.set(normalized == "LEFT_THUMB", forKey: leftThumbKey)
        }
    }

    static var thumbSideCode: UInt8 {
        switch arrangement {
        case "LEFT_THUMB": return 1
        case "RIGHT_THUMB": return 2
        default: return 0
        }
    }

    static var leftThumb: Bool {
        get { arrangement == "LEFT_THUMB" }
        set { arrangement = newValue ? "LEFT_THUMB" : "STANDARD" }
    }

    static var toolbarCsv: String? {
        get { defaults.string(forKey: toolbarCsvKey) }
        set {
            if let newValue {
                defaults.set(newValue, forKey: toolbarCsvKey)
            } else {
                defaults.removeObject(forKey: toolbarCsvKey)
            }
        }
    }

    static var nineKeyPunctJson: String? {
        get { defaults.string(forKey: nineKeyPunctKey) }
        set {
            if let newValue, !newValue.isEmpty {
                defaults.set(newValue, forKey: nineKeyPunctKey)
            } else {
                defaults.removeObject(forKey: nineKeyPunctKey)
            }
        }
    }

    static var commonSymbolsJson: String? {
        get { defaults.string(forKey: commonSymbolsKey) }
        set {
            if let newValue, !newValue.isEmpty {
                defaults.set(newValue, forKey: commonSymbolsKey)
            } else {
                defaults.removeObject(forKey: commonSymbolsKey)
            }
        }
    }

    static var pinCommonSymbols: Bool {
        get { defaults.bool(forKey: pinCommonSymbolsKey) }
        set { defaults.set(newValue, forKey: pinCommonSymbolsKey) }
    }

    static func parseSymbolListJson(_ raw: String?) -> [String] {
        guard let raw = raw?.trimmingCharacters(in: .whitespacesAndNewlines), !raw.isEmpty,
              let data = raw.data(using: .utf8),
              let arr = try? JSONSerialization.jsonObject(with: data) as? [String] else {
            return []
        }
        var seen = Set<String>()
        var out: [String] = []
        for item in arr {
            let trimmed = item.trimmingCharacters(in: .whitespacesAndNewlines)
            if !trimmed.isEmpty && seen.insert(trimmed).inserted {
                out.append(trimmed)
            }
        }
        return out
    }

    static func encodeSymbolListJson(_ items: [String]) -> String? {
        var seen = Set<String>()
        var cleaned: [String] = []
        for item in items {
            let trimmed = item.trimmingCharacters(in: .whitespacesAndNewlines)
            if !trimmed.isEmpty && seen.insert(trimmed).inserted {
                cleaned.append(trimmed)
            }
        }
        guard !cleaned.isEmpty,
              let data = try? JSONSerialization.data(withJSONObject: cleaned),
              let json = String(data: data, encoding: .utf8) else {
            return nil
        }
        return json
    }

    /// 一种符号列表的缺省内容、「快捷添加」候选与条数上限，都由 Rust 侧给。
    struct SymbolPreset: Decodable {
        var defaults: [String] = []
        var quick: [String] = []
        var max = 0
    }

    private struct SymbolPresets: Decodable {
        var nine_key = SymbolPreset()
        var common = SymbolPreset()
    }

    private static let symbolPresets: SymbolPresets = {
        guard let ptr = qj_mobile_symbol_presets_json() else { return SymbolPresets() }
        return (try? JSONDecoder().decode(SymbolPresets.self, from: Data(String(cString: ptr).utf8))) ?? SymbolPresets()
    }()

    static var nineKeyPreset: SymbolPreset { symbolPresets.nine_key }
    static var commonSymbolsPreset: SymbolPreset { symbolPresets.common }

    static var fullWidthPunct: Bool {
        get { bool(forKey: fullWidthPunctKey, defaultValue: true) }
        set { defaults.set(newValue, forKey: fullWidthPunctKey) }
    }

    static var englishCandidates: Bool {
        get { bool(forKey: englishCandidatesKey, defaultValue: true) }
        set { defaults.set(newValue, forKey: englishCandidatesKey) }
    }

    static var flickSymbols: Bool {
        get { bool(forKey: flickSymbolsKey, defaultValue: true) }
        set { defaults.set(newValue, forKey: flickSymbolsKey) }
    }

    static var flickDownEdit: Bool {
        get { bool(forKey: flickDownEditKey, defaultValue: false) }
        set { defaults.set(newValue, forKey: flickDownEditKey) }
    }

    static var flickClear: Bool {
        get { bool(forKey: flickClearKey, defaultValue: true) }
        set { defaults.set(newValue, forKey: flickClearKey) }
    }

    static var flickDeleteLine: Bool {
        get { defaults.bool(forKey: flickDeleteLineKey) }
        set { defaults.set(newValue, forKey: flickDeleteLineKey) }
    }

    static var flickDeleteWord: Bool {
        get { defaults.bool(forKey: flickDeleteWordKey) }
        set { defaults.set(newValue, forKey: flickDeleteWordKey) }
    }

    static var flickDeleteByCharChinese: Bool {
        get { defaults.bool(forKey: flickDeleteByCharChineseKey) }
        set { defaults.set(newValue, forKey: flickDeleteByCharChineseKey) }
    }

    static var flickDeleteByCharEnglish: Bool {
        get { defaults.bool(forKey: flickDeleteByCharEnglishKey) }
        set { defaults.set(newValue, forKey: flickDeleteByCharEnglishKey) }
    }

    static var spaceCursor: Bool {
        get { bool(forKey: spaceCursorKey, defaultValue: true) }
        set { defaults.set(newValue, forKey: spaceCursorKey) }
    }

    static var longPressUpper: Bool {
        get { defaults.bool(forKey: longPressUpperKey) }
        set { defaults.set(newValue, forKey: longPressUpperKey) }
    }

    static var showPeriodKey: Bool {
        get { bool(forKey: showPeriodKeyKey, defaultValue: true) }
        set { defaults.set(newValue, forKey: showPeriodKeyKey) }
    }

    static var shuangpinScheme: String {
        get { defaults.string(forKey: shuangpinSchemeKey) ?? "xiaohe" }
        set { defaults.set(newValue, forKey: shuangpinSchemeKey) }
    }

    static var shuangpinRawPreedit: Bool {
        get { defaults.bool(forKey: shuangpinRawPreeditKey) }
        set { defaults.set(newValue, forKey: shuangpinRawPreeditKey) }
    }

    static var shuangpinHints: Bool {
        get { bool(forKey: shuangpinHintsKey, defaultValue: true) }
        set { defaults.set(newValue, forKey: shuangpinHintsKey) }
    }

    static var codeScheme: String {
        get { defaults.string(forKey: codeSchemeKey) ?? "wubi86" }
        set { defaults.set(newValue, forKey: codeSchemeKey) }
    }

    static var wubiMixed: Bool {
        get { bool(forKey: wubiMixedKey, defaultValue: true) }
        set { defaults.set(newValue, forKey: wubiMixedKey) }
    }

    static var wubiClearOnEmpty: Bool {
        get { bool(forKey: wubiClearOnEmptyKey, defaultValue: true) }
        set { defaults.set(newValue, forKey: wubiClearOnEmptyKey) }
    }

    /// 持久化的主键盘布局（`QWERTY` / `NINE_KEY` / `FOURTEEN_KEY` / `SHUANGPIN` / `WUBI` / `ZHUYIN` / `STROKE`）。
    static var keyboardLayout: String {
        get { defaults.string(forKey: keyboardLayoutKey) ?? "QWERTY" }
        set { defaults.set(newValue, forKey: keyboardLayoutKey) }
    }

    /// 持久化的当前输入语言（`CHINESE` / `ENGLISH` / `JAPANESE`）。
    static var language: String {
        get { defaults.string(forKey: languageKey) ?? "CHINESE" }
        set { defaults.set(newValue, forKey: languageKey) }
    }

    /// 持久化的配对切换语言（点中英键切到的另一侧语言）。
    static var languagePartner: String {
        get { defaults.string(forKey: languagePartnerKey) ?? "ENGLISH" }
        set { defaults.set(newValue, forKey: languagePartnerKey) }
    }

    static var textSize: String {
        get { defaults.string(forKey: textSizeKey) ?? "standard" }
        set { defaults.set(newValue, forKey: textSizeKey) }
    }

    static var keyTextSize: String {
        get { defaults.string(forKey: keyTextSizeKey) ?? "standard" }
        set { defaults.set(newValue, forKey: keyTextSizeKey) }
    }

    static var textScale: Float {
        textSizeOptions.first(where: { $0.key == textSize })?.scale ?? 1.0
    }

    static var keyTextScale: Float {
        textSizeOptions.first(where: { $0.key == keyTextSize })?.scale ?? 1.0
    }

    static var pairPunctuation: Bool {
        get { bool(forKey: pairPunctuationKey, defaultValue: true) }
        set { defaults.set(newValue, forKey: pairPunctuationKey) }
    }

    static var englishPairPunctuation: Bool {
        get { defaults.bool(forKey: englishPairPunctuationKey) }
        set { defaults.set(newValue, forKey: englishPairPunctuationKey) }
    }

    static var learningLanguage: String {
        get { defaults.string(forKey: learningLanguageKey) ?? "en" }
        set { defaults.set(newValue, forKey: learningLanguageKey) }
    }

    static var traditionalVariant: String {
        get { defaults.string(forKey: traditionalVariantKey) ?? "taiwan" }
        set { defaults.set(newValue, forKey: traditionalVariantKey) }
    }

    static var fuzzyRules: [String] {
        get { defaults.stringArray(forKey: fuzzyRulesKey) ?? [] }
        set { defaults.set(newValue, forKey: fuzzyRulesKey) }
    }

    static var englishInChinese: Bool {
        get { bool(forKey: englishInChineseKey, defaultValue: true) }
        set { defaults.set(newValue, forKey: englishInChineseKey) }
    }

    static var englishMaxInChinese: Int {
        get { int(forKey: englishMaxInChineseKey, defaultValue: 4, min: 1, max: 4) }
        set { defaults.set(max(1, min(4, newValue)), forKey: englishMaxInChineseKey) }
    }

    static var englishMinPosition: Int {
        get { int(forKey: englishMinPositionKey, defaultValue: 1, min: 1, max: 9) }
        set { defaults.set(max(1, min(9, newValue)), forKey: englishMinPositionKey) }
    }

    static var chineseFirst: Bool {
        get { defaults.bool(forKey: chineseFirstKey) }
        set { defaults.set(newValue, forKey: chineseFirstKey) }
    }

    static var learning: Bool {
        get { bool(forKey: learningKey, defaultValue: true) }
        set { defaults.set(newValue, forKey: learningKey) }
    }

    static var vocabulary: Bool {
        get { bool(forKey: vocabularyKey, defaultValue: true) }
        set { defaults.set(newValue, forKey: vocabularyKey) }
    }

    static var autoPhrase: Bool {
        get { bool(forKey: autoPhraseKey, defaultValue: true) }
        set { defaults.set(newValue, forKey: autoPhraseKey) }
    }

    static var autoPhraseMaxChars: Int {
        get { int(forKey: autoPhraseMaxCharsKey, defaultValue: 4, min: 2, max: 10) }
        set { defaults.set(max(2, min(10, newValue)), forKey: autoPhraseMaxCharsKey) }
    }

    static var holdSelections: Bool {
        get { bool(forKey: holdSelectionsKey, defaultValue: true) }
        set { defaults.set(newValue, forKey: holdSelectionsKey) }
    }

    static var spellingCorrection: Bool {
        get { bool(forKey: spellingCorrectionKey, defaultValue: true) }
        set { defaults.set(newValue, forKey: spellingCorrectionKey) }
    }

    static var misreadingCorrection: Bool {
        get { bool(forKey: misreadingCorrectionKey, defaultValue: true) }
        set { defaults.set(newValue, forKey: misreadingCorrectionKey) }
    }

    static var zeroInitialAbbreviation: Bool {
        get { defaults.bool(forKey: zeroInitialAbbreviationKey) }
        set { defaults.set(newValue, forKey: zeroInitialAbbreviationKey) }
    }

    static var emojiCount: Int {
        get { int(forKey: emojiCountKey, defaultValue: 3, min: 0, max: 3) }
        set { defaults.set(max(0, min(3, newValue)), forKey: emojiCountKey) }
    }

    static var kaomojiCount: Int {
        get { int(forKey: kaomojiCountKey, defaultValue: 1, min: 0, max: 3) }
        set { defaults.set(max(0, min(3, newValue)), forKey: kaomojiCountKey) }
    }

    static var symbolsCount: Int {
        get { int(forKey: symbolsCountKey, defaultValue: 1, min: 0, max: 3) }
        set { defaults.set(max(0, min(3, newValue)), forKey: symbolsCountKey) }
    }

    static var followUps: Bool {
        get { bool(forKey: followUpsKey, defaultValue: true) }
        set { defaults.set(newValue, forKey: followUpsKey) }
    }

    static var candidateDiffHighlight: Bool {
        get { bool(forKey: candidateDiffHighlightKey, defaultValue: true) }
        set { defaults.set(newValue, forKey: candidateDiffHighlightKey) }
    }

    static var clipboardLimit: Int {
        get { int(forKey: clipboardLimitKey, defaultValue: 100, min: 10, max: 500) }
        set { defaults.set(max(10, min(500, newValue)), forKey: clipboardLimitKey) }
    }

    static var codeHighlight: Bool {
        get { bool(forKey: codeHighlightKey, defaultValue: true) }
        set { defaults.set(newValue, forKey: codeHighlightKey) }
    }

    static var contactsEnabled: Bool {
        get { defaults.bool(forKey: contactsEnabledKey) }
        set { defaults.set(newValue, forKey: contactsEnabledKey) }
    }

    static var contactDetails: Bool {
        get { bool(forKey: contactDetailsKey, defaultValue: true) }
        set { defaults.set(newValue, forKey: contactDetailsKey) }
    }

    /// 详细诊断日志开关（默认关；打开后逐键记录非私密输入框触控坐标与上屏路径，排查完毕请关闭）。
    static var verboseLog: Bool {
        get { defaults.bool(forKey: verboseLogKey) }
        set { defaults.set(newValue, forKey: verboseLogKey) }
    }

    static var cloudBaseUrl: String {
        get {
            let v = defaults.string(forKey: cloudBaseUrlKey)?.trimmingCharacters(in: .whitespacesAndNewlines) ?? ""
            return v.isEmpty ? "https://api.deepseek.com" : v
        }
        set { defaults.set(newValue.trimmingCharacters(in: .whitespacesAndNewlines), forKey: cloudBaseUrlKey) }
    }

    static var cloudModel: String {
        get {
            let v = defaults.string(forKey: cloudModelKey)?.trimmingCharacters(in: .whitespacesAndNewlines) ?? ""
            return v.isEmpty ? "deepseek-flash" : v
        }
        set { defaults.set(newValue.trimmingCharacters(in: .whitespacesAndNewlines), forKey: cloudModelKey) }
    }

    static var cloudPredict: Bool {
        get { bool(forKey: cloudPredictKey, defaultValue: false) }
        set { defaults.set(newValue, forKey: cloudPredictKey) }
    }

    static var cloudWifiOnly: Bool {
        get { bool(forKey: cloudWifiOnlyKey, defaultValue: true) }
        set { defaults.set(newValue, forKey: cloudWifiOnlyKey) }
    }

    static var glossFill: Bool {
        get { bool(forKey: glossFillKey, defaultValue: false) }
        set { defaults.set(newValue, forKey: glossFillKey) }
    }

    static var translateSourceLang: String {
        get { defaults.string(forKey: translateSourceLangKey) ?? "zh" }
        set { defaults.set(newValue, forKey: translateSourceLangKey) }
    }

    static var translateTargetLang: String {
        get { defaults.string(forKey: translateTargetLangKey) ?? "en" }
        set { defaults.set(newValue, forKey: translateTargetLangKey) }
    }

    static var voiceProvider: String {
        get { defaults.string(forKey: voiceProviderKey) ?? "apple" }
        set { defaults.set(newValue, forKey: voiceProviderKey) }
    }

    static var voiceResourceId: String {
        get {
            let v = defaults.string(forKey: voiceResourceIdKey)?.trimmingCharacters(in: .whitespacesAndNewlines) ?? ""
            return v.isEmpty ? "volc.seedasr.sauc.duration" : v
        }
        set { defaults.set(newValue.trimmingCharacters(in: .whitespacesAndNewlines), forKey: voiceResourceIdKey) }
    }

    static var clipboardSyncEnabled: Bool {
        get { bool(forKey: clipboardSyncEnabledKey, defaultValue: false) }
        set { defaults.set(newValue, forKey: clipboardSyncEnabledKey) }
    }

    static var clipboardSyncDeviceName: String {
        get { defaults.string(forKey: clipboardSyncDeviceNameKey) ?? "" }
        set { defaults.set(newValue.trimmingCharacters(in: .whitespacesAndNewlines), forKey: clipboardSyncDeviceNameKey) }
    }

    /// 局域网同步时在键盘边缘显示流动霓虹灯（默认开）。
    static var clipboardSyncNeon: Bool {
        get { bool(forKey: clipboardSyncNeonKey, defaultValue: true) }
        set { defaults.set(newValue, forKey: clipboardSyncNeonKey) }
    }

    /// 剪贴板验证码识别独立开关（默认关）。
    static var verificationClipboard: Bool {
        get { bool(forKey: verificationClipboardKey, defaultValue: false) }
        set { defaults.set(newValue, forKey: verificationClipboardKey) }
    }

    static var enabledDomains: [String] {
        get {
            if let arr = defaults.stringArray(forKey: enabledDomainsKey) {
                return arr
            }
            return ["idiom"]
        }
        set { defaults.set(newValue, forKey: enabledDomainsKey) }
    }

    static var disabledDictionaries: [String] {
        get { defaults.stringArray(forKey: disabledDictionariesKey) ?? [] }
        set { defaults.set(newValue, forKey: disabledDictionariesKey) }
    }

    /// 外观模式：`system` / `light` / `dark`（同时控制宿主 App 与键盘扩展）。
    static var appearanceMode: String {
        get { defaults.string(forKey: appearanceModeKey) ?? "system" }
        set { defaults.set(newValue, forKey: appearanceModeKey) }
    }

    /// 4 档按键震动强度（0 关 / 1 轻 / 2 标准 / 3 重），与 `haptic` 布尔保持联动。
    static var hapticLevel: Int {
        get {
            if defaults.object(forKey: hapticLevelKey) == nil {
                return haptic ? 2 : 0
            }
            return max(0, min(3, defaults.integer(forKey: hapticLevelKey)))
        }
        set {
            let clamped = max(0, min(3, newValue))
            defaults.set(clamped, forKey: hapticLevelKey)
            defaults.set(clamped > 0, forKey: hapticKey)
        }
    }

    static var recordClipboard: Bool {
        get { bool(forKey: recordClipboardKey, defaultValue: true) }
        set { defaults.set(newValue, forKey: recordClipboardKey) }
    }

    static var extensionFullAccessGranted: Bool {
        get { defaults.bool(forKey: extensionFullAccessKey) }
        set { defaults.set(newValue, forKey: extensionFullAccessKey) }
    }

    /// 长按空格进入语音输入（后台音频未待命时自动回退为空格移光标）。
    static var voiceHoldSpace: Bool {
        get { bool(forKey: voiceHoldSpaceKey, defaultValue: true) }
        set { defaults.set(newValue, forKey: voiceHoldSpaceKey) }
    }

    static var isKeyboardEnabledInSystem: Bool {
        guard let list = UserDefaults.standard.object(forKey: "AppleKeyboards") as? [String] else {
            return false
        }
        return list.contains("app.qingjian.inputmethod.keyboard")
    }
}
