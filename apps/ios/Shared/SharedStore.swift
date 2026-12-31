import CoreGraphics
import Foundation

/// 宿主 App 与键盘扩展共用的轻量设置与目录约定。
/// 已配置 App Group（`group.app.qingjian.inputmethod.ios`）；未开启完全访问时自动回退当前沙盒，保证基础打字零阻断。
enum SharedStore {
    static let appGroupIdentifier = "group.app.qingjian.inputmethod.ios"

    /// 与 Rust `STRIP_HEIGHT_PT` / Android `STRIP_HEIGHT_DP` 对齐的候选条基准高度（pt）。
    static let stripHeightPt: CGFloat = 62.0
    /// 与 Rust `BASE_KEYBOARD_HEIGHT_PT / 4` / Android `ROW_HEIGHT_DP` 对齐的单行基准高度（pt）。
    static let rowHeightPt: CGFloat = 54.0
    /// 键盘区上下留白合计（pt）。
    static let keyboardPaddingPt: CGFloat = 8.0
    /// 横屏紧凑模式下候选条基准高度（pt）。
    static let compactStripHeightPt: CGFloat = 46.0
    /// 横屏紧凑模式下单行基准高度（pt）。
    static let compactRowHeightPt: CGFloat = 38.0
    /// Debug 顶部性能 HUD 条高度（pt），独立位于键盘上方，不遮挡拼音与工具栏。
    static let debugHudHeightPt: CGFloat = 16.0

    /// 全部内置主题，与 `crates/qingjian-render` 的 `BUILTINS` 一一对应。
    static let builtInThemes: [(id: String, name: String)] = [
        ("qingjian", "青简绿"),
        ("system-blue", "系统蓝"),
        ("wechat", "微信绿"),
        ("sujian", "素笺"),
        ("glass", "玻璃"),
        ("slate", "墨岩"),
        ("sakura", "樱花"),
        ("bocchi", "波奇酱"),
        ("miku", "初音未来"),
        ("dafeiyu", "大肥鱼"),
    ]

    /// 面板常用手排布选项（对齐 Rust `ThumbSide` 与 Android `Settings.Arrangement`）。
    static let arrangementOptions: [(key: String, name: String)] = [
        ("STANDARD", "默认"),
        ("LEFT_THUMB", "左手便捷"),
        ("RIGHT_THUMB", "右手便捷"),
    ]

    /// 主键盘布局列表。
    static let layoutOptions: [(key: String, name: String)] = [
        ("QWERTY", "26 键全拼"),
        ("NINE_KEY", "九宫格"),
        ("FOURTEEN_KEY", "十四键"),
        ("SHUANGPIN", "双拼"),
        ("WUBI", "五笔"),
        ("ZHUYIN", "注音"),
        ("STROKE", "笔画"),
    ]

    /// 输入语言列表。
    static let languageOptions: [(key: String, name: String)] = [
        ("CHINESE", "中文"),
        ("ENGLISH", "English"),
        ("JAPANESE", "日本語"),
    ]

    /// 与 `qingjian-core` `ShuangpinScheme` 对齐的全部 9 套双拼方案。
    static let shuangpinSchemes: [(key: String, name: String)] = [
        ("xiaohe", "小鹤双拼"),
        ("ziranma", "自然码"),
        ("microsoft", "微软双拼"),
        ("sogou", "搜狗双拼"),
        ("abc", "智能ABC"),
        ("xiaolang", "小浪双拼"),
        ("shoudao", "首道双拼"),
        ("jiajia", "拼音加加"),
        ("ziguang", "紫光双拼"),
    ]

    /// 字号挡位。
    static let textSizeOptions: [(key: String, name: String, scale: Float)] = [
        ("small", "小", 0.88),
        ("standard", "标准", 1.0),
        ("large", "大", 1.15),
        ("larger", "超大", 1.3),
    ]

    /// 候选释义学习语言。
    static let learningLanguageOptions: [(key: String, name: String)] = [
        ("en", "英语"),
        ("ja", "日语"),
        ("es", "西班牙语"),
        ("vi", "越南语"),
        ("de", "德语"),
        ("off", "关闭"),
    ]

    /// 繁体地区字形（与 Rust 的 `TraditionalVariant` 一致）。
    static let traditionalVariantOptions: [(key: String, name: String)] = [
        ("taiwan", "台湾正体"),
        ("hongkong", "香港繁体"),
        ("standard", "通用规范繁体"),
    ]

    /// 模糊音规则列表（对齐 `FuzzyRules::NAMES`）。
    static let fuzzyRuleOptions: [(key: String, name: String)] = [
        ("z_zh", "z = zh"),
        ("c_ch", "c = ch"),
        ("s_sh", "s = sh"),
        ("n_l", "n = l"),
        ("f_h", "f = h"),
        ("l_r", "l = r"),
        ("an_ang", "an = ang"),
        ("en_eng", "en = eng"),
        ("in_ing", "in = ing"),
        ("eng_ong", "eng = ong"),
    ]

    static let themeKey = "qingjian.theme_id"
    static let traditionalKey = "qingjian.traditional"
    static let heightPercentKey = "qingjian.height_percent"
    static let hapticKey = "qingjian.haptic"
    static let keyPopupKey = "qingjian.key_popup"
    static let fullscreenAdaptKey = "qingjian.fullscreen_adapt"
    static let keepChineseKey = "qingjian.keep_chinese"
    static let leftThumbKey = "qingjian.left_thumb"
    static let arrangementKey = "qingjian.arrangement"
    static let toolbarCsvKey = "qingjian.toolbar_csv"
    static let nineKeyPunctKey = "qingjian.nine_key_punct"
    static let commonSymbolsKey = "qingjian.common_symbols"
    static let pinCommonSymbolsKey = "qingjian.pin_common_symbols"
    static let fullWidthPunctKey = "qingjian.full_width_punct"
    static let englishCandidatesKey = "qingjian.english_candidates"
    static let flickSymbolsKey = "qingjian.flick_symbols"
    static let flickDownEditKey = "qingjian.flick_down_edit"
    static let flickClearKey = "qingjian.flick_clear"
    static let flickDeleteLineKey = "qingjian.flick_delete_line"
    static let flickDeleteWordKey = "qingjian.flick_delete_word"
    static let flickDeleteByCharChineseKey = "qingjian.flick_delete_by_char_chinese"
    static let flickDeleteByCharEnglishKey = "qingjian.flick_delete_by_char_english"
    static let spaceCursorKey = "qingjian.space_cursor"
    static let longPressUpperKey = "qingjian.long_press_upper"
    static let showPeriodKeyKey = "qingjian.show_period_key"
    static let shuangpinSchemeKey = "qingjian.shuangpin_scheme"
    static let shuangpinRawPreeditKey = "qingjian.shuangpin_raw_preedit"
    static let shuangpinHintsKey = "qingjian.shuangpin_hints"
    static let codeSchemeKey = "qingjian.code_scheme"
    static let wubiMixedKey = "qingjian.wubi_mixed"
    static let wubiClearOnEmptyKey = "qingjian.wubi_clear_on_empty"
    static let keyboardLayoutKey = "qingjian.layout"
    static let languageKey = "qingjian.language"
    static let languagePartnerKey = "qingjian.language_partner"
    static let textSizeKey = "qingjian.text_size"
    static let keyTextSizeKey = "qingjian.key_text_size"
    static let pairPunctuationKey = "qingjian.pair_punctuation"
    static let englishPairPunctuationKey = "qingjian.english_pair_punctuation"
    static let learningLanguageKey = "qingjian.learning_language"
    static let traditionalVariantKey = "qingjian.traditional_variant"
    static let fuzzyRulesKey = "qingjian.fuzzy_rules"
    static let englishInChineseKey = "qingjian.english_in_chinese"
    static let englishMaxInChineseKey = "qingjian.english_max_in_chinese"
    static let englishMinPositionKey = "qingjian.english_min_position"
    static let chineseFirstKey = "qingjian.chinese_first"
    static let learningKey = "qingjian.learning"
    static let vocabularyKey = "qingjian.vocabulary"
    static let autoPhraseKey = "qingjian.auto_phrase"
    static let autoPhraseMaxCharsKey = "qingjian.auto_phrase_max_chars"
    static let holdSelectionsKey = "qingjian.hold_selections"
    static let spellingCorrectionKey = "qingjian.spelling_correction"
    static let misreadingCorrectionKey = "qingjian.misreading_correction"
    static let zeroInitialAbbreviationKey = "qingjian.zero_initial_abbreviation"
    static let emojiCountKey = "qingjian.emoji_count"
    static let kaomojiCountKey = "qingjian.kaomoji_count"
    static let symbolsCountKey = "qingjian.symbols_count"
    static let followUpsKey = "qingjian.follow_ups"
    static let candidateDiffHighlightKey = "qingjian.candidate_diff_highlight"
    static let clipboardLimitKey = "qingjian.clipboard_limit"
    static let codeHighlightKey = "qingjian.code_highlight"
    static let contactsEnabledKey = "qingjian.contacts_enabled"
    static let contactDetailsKey = "qingjian.contact_details"
    static let verboseLogKey = "qingjian.verbose_log"
    static let cloudBaseUrlKey = "qingjian.cloud_base_url"
    static let cloudModelKey = "qingjian.cloud_model"
    static let cloudPredictKey = "qingjian.cloud_predict"
    static let cloudWifiOnlyKey = "qingjian.cloud_wifi_only"
    static let glossFillKey = "qingjian.gloss_fill"
    static let translateSourceLangKey = "qingjian.translate_source_lang"
    static let translateTargetLangKey = "qingjian.translate_target_lang"
    static let voiceProviderKey = "qingjian.voice_provider"
    static let voiceResourceIdKey = "qingjian.voice_resource_id"
    static let pendingVoiceTextKey = "qingjian.pending_voice_text"
    static let pendingVoiceTimeKey = "qingjian.pending_voice_time"
    static let clipboardSyncEnabledKey = "qingjian.clipboard_sync_enabled"
    static let clipboardSyncDeviceNameKey = "qingjian.clipboard_sync_device_name"
    static let clipboardSyncNeonKey = "qingjian.clipboard_sync_neon"
    static let verificationClipboardKey = "qingjian.verification_clipboard"
    static let enabledDomainsKey = "qingjian.enabled_domains"
    static let disabledDictionariesKey = "qingjian.disabled_dictionaries"
    static let appearanceModeKey = "qingjian.appearance_mode"
    static let hapticLevelKey = "qingjian.haptic_level"
    static let recordClipboardKey = "qingjian.record_clipboard"
    static let extensionFullAccessKey = "qingjian.extension_full_access"
    static let voiceHoldSpaceKey = "qingjian.voice_hold_space"
    static let keyboardSetupConfirmedKey = "qingjian.keyboard_setup_confirmed"

    static let appearanceModeOptions: [(key: String, name: String)] = [
        ("system", "跟随系统"),
        ("light", "浅色"),
        ("dark", "深色"),
    ]

    static let hapticLevelOptions: [(level: Int, name: String)] = [
        (0, "关"),
        (1, "轻"),
        (2, "标准"),
        (3, "重"),
    ]

    static let darwinClipboardChangedName = "app.qingjian.inputmethod.clipboard.changed"
    static let darwinClipboardNeonName = "app.qingjian.inputmethod.clipboard.neon"
    static let darwinLearningClearedName = "app.qingjian.inputmethod.learning.cleared"

    static let translateLanguageOptions: [(code: String, label: String, short: String)] = [
        ("zh", "中文", "中"),
        ("en", "英语", "英"),
        ("ja", "日语", "日"),
        ("es", "西班牙语", "西"),
        ("vi", "越南语", "越"),
        ("de", "德语", "德"),
    ]

    static let voiceProviderOptions: [(id: String, label: String)] = [
        ("apple", "系统语音识别（免配置）"),
        ("volcengine", "火山引擎豆包流式"),
    ]

    static let voiceResourceOptions: [(id: String, label: String)] = [
        ("volc.seedasr.sauc.duration", "按小时计费（duration）"),
        ("volc.seedasr.sauc.concurrent", "按并发计费（concurrent）"),
    ]

    static var defaults: UserDefaults {
        UserDefaults(suiteName: appGroupIdentifier) ?? .standard
    }
}
