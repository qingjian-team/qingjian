// 与 Rust 键盘之间的同步：选项 JSON、布局与语言、键盘高度、单条设置写回，语音结果暂存、学习数据代号与跨进程通知。

import CoreGraphics
import Foundation

extension SharedStore {
    /// 宿主 App 语音识别完成后写入待上屏结果，键盘扩展回到原应用后可自动消费或提示上屏。
    static func savePendingVoiceText(_ text: String) {
        let trimmed = text.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty else { return }
        defaults.set(trimmed, forKey: pendingVoiceTextKey)
        defaults.set(Date().timeIntervalSince1970, forKey: pendingVoiceTimeKey)
        defaults.synchronize()
    }

    static func consumePendingVoiceText(maxAgeSeconds: TimeInterval = 180) -> String? {
        guard let text = defaults.string(forKey: pendingVoiceTextKey), !text.isEmpty else {
            return nil
        }
        let ts = defaults.double(forKey: pendingVoiceTimeKey)
        defaults.removeObject(forKey: pendingVoiceTextKey)
        defaults.removeObject(forKey: pendingVoiceTimeKey)
        guard Date().timeIntervalSince1970 - ts <= maxAgeSeconds else {
            return nil
        }
        return text
    }

    private static let learningGenerationKey = "learningGeneration"

    /// 学习数据的代号：宿主每清空一次加一。键盘扩展的句柄记着自己装配时的代号，对不上就丢掉重建，
    /// 不让内存里清空前的学习数据再落盘写回去。
    static var learningGeneration: Int {
        defaults.integer(forKey: learningGenerationKey)
    }

    static func bumpLearningGeneration() {
        defaults.set(learningGeneration + 1, forKey: learningGenerationKey)
        postDarwinNotification(darwinLearningClearedName)
    }

    static func postDarwinNotification(_ name: String) {
        let center = CFNotificationCenterGetDarwinNotifyCenter()
        CFNotificationCenterPostNotification(center, CFNotificationName(name as CFString), nil, nil, true)
    }

    /// 序列化全部输入选项为 Rust `MobileOptions` JSON，一次冷同步到 `Engine`。
    static func mobileOptionsJson() -> String {
        let payload: [String: Any] = [
            "fuzzy": fuzzyRules,
            "full_width_punctuation": fullWidthPunct,
            "pair_punctuation": pairPunctuation,
            "english_pair_punctuation": englishPairPunctuation,
            "english_in_chinese": englishInChinese,
            "english_max_in_chinese": englishMaxInChinese,
            "english_min_position": englishMinPosition,
            "chinese_first": chineseFirst,
            "learning_language": learningLanguage,
            "traditional_variant": traditionalVariant,
            "learning": learning,
            "vocabulary": vocabulary,
            "auto_phrase": autoPhrase,
            "auto_phrase_max_chars": autoPhraseMaxChars,
            "hold_selections": holdSelections,
            "spelling_correction": spellingCorrection,
            "misreading_correction": misreadingCorrection,
            "zero_initial_abbreviation": zeroInitialAbbreviation,
            "emoji": emojiCount,
            "kaomoji": kaomojiCount,
            "symbols": symbolsCount,
            "domains": enabledDomains,
            "disabled_dictionaries": disabledDictionaries,
            "follow_ups": followUps,
            "candidate_diff_highlight": candidateDiffHighlight,
        ]
        guard let data = try? JSONSerialization.data(withJSONObject: payload),
              let json = String(data: data, encoding: .utf8) else {
            return "{}"
        }
        return json
    }

    static func modeRaw(for layoutName: String) -> UInt8 {
        switch layoutName.trimmingCharacters(in: .whitespacesAndNewlines).uppercased() {
        case "NINE_KEY":
            return 1
        case "FOURTEEN_KEY":
            return 3
        case "SHUANGPIN":
            return 4
        case "WUBI":
            return 5
        case "ZHUYIN":
            return 6
        case "STROKE":
            return 8
        default:
            return 0
        }
    }

    static func languageRaw(for name: String) -> UInt8 {
        switch name.trimmingCharacters(in: .whitespacesAndNewlines).uppercased() {
        case "ENGLISH", "EN":
            return 1
        case "JAPANESE", "JA":
            return 2
        default:
            return 0
        }
    }

    /// 当前候选条实际逻辑高度（随横屏紧凑态与候选字号缩放同步）。
    static func effectiveStripHeightPt(compactHeight: Bool = false, textScale: Float = SharedStore.textScale) -> CGFloat {
        let base = compactHeight ? compactStripHeightPt : stripHeightPt
        return base * CGFloat(max(1.0, textScale))
    }

    /// 计算与 Rust 布局一致的键盘逻辑高度（横屏紧凑模式下自动收窄避免遮挡输入框）。
    static func keyboardHeightPt(
        heightPercent: Int,
        includeHud: Bool,
        compactHeight: Bool = false,
        textScale: Float = SharedStore.textScale
    ) -> CGFloat {
        let clamped = CGFloat(max(70, min(150, heightPercent)))
        let strip = effectiveStripHeightPt(compactHeight: compactHeight, textScale: textScale)
        let body: CGFloat
        if compactHeight {
            let scaled = strip + (4.0 * compactRowHeightPt * clamped / 100.0 + 6.0)
            body = max(180.0, min(240.0, scaled))
        } else {
            body = strip + (4.0 * rowHeightPt * clamped / 100.0 + keyboardPaddingPt)
        }
        return (body + (includeHud ? debugHudHeightPt : 0.0)).rounded()
    }

    /// 持久化 Rust 功能面板 / 布局面板 / 定制工具栏发回的就地设置项。
    static func applySetting(key: String, value: String) {
        let truthy = value == "true" || value == "1"
        switch key {
        case "traditional":
            traditional = truthy
        case "arrangement":
            if value == "STANDARD" || value == "LEFT_THUMB" || value == "RIGHT_THUMB" {
                arrangement = value
            }
        case "haptic":
            haptic = truthy
        case "key_popup":
            keyPopup = truthy
        case "fullscreen_adapt":
            fullscreenAdapt = truthy
        case "keep_chinese":
            keepChinese = truthy
        case "toolbar":
            toolbarCsv = value
        case "theme":
            if !value.isEmpty {
                themeId = value
            }
        case "layout":
            if !value.isEmpty {
                keyboardLayout = value
            }
        case "language":
            if !value.isEmpty {
                language = value
            }
        case "language_partner":
            if !value.isEmpty {
                languagePartner = value
            }
        case "translate_source":
            if !value.isEmpty {
                translateSourceLang = value
            }
        case "translate_target":
            if !value.isEmpty {
                translateTargetLang = value
            }
        default:
            break
        }
    }

    static func bool(forKey key: String, defaultValue: Bool) -> Bool {
        if defaults.object(forKey: key) == nil {
            return defaultValue
        }
        return defaults.bool(forKey: key)
    }

    static func int(forKey key: String, defaultValue: Int, min lo: Int, max hi: Int) -> Int {
        if defaults.object(forKey: key) == nil {
            return defaultValue
        }
        return max(lo, min(hi, defaults.integer(forKey: key)))
    }
}
