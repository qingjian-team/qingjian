package app.qingjian.inputmethod.core

import app.qingjian.inputmethod.core.store.SettingChoices
import org.json.JSONArray
import org.json.JSONObject

/**
 * 交给 Rust 的几项键盘选项：模糊音、中文标点全半角、打拼音时给不给英文词、学习语言、繁体字形、学习开关、附加词库、分次选词、拼写纠错、零声母简写、
 * 候选后面配几个 emoji / 颜文字 / 符号。
 * 名字同 PC 配置文件（`[fuzzy]`、`[general]`、`[dictionaries]`），对应 Rust 的 `InputOptions`；可选的值与缺省值见 [SettingChoices]。
 */
data class InputOptions(
    val fuzzy: Set<String> = emptySet(),
    val fullWidthPunctuation: Boolean = true,
    /** 数字后的点保持半角（PC 的 `[general] half_width_period_after_digit`）。 */
    val halfWidthPeriodAfterDigit: Boolean = true,
    /** 成对符号（#928）：中文与日文键盘一份、英文键盘一份，同 PC 的 `pair_punctuation` / `english_pair_punctuation`。 */
    val pairPunctuation: Boolean = true,
    val englishPairPunctuation: Boolean = false,
    val englishInChinese: Boolean = true,
    val englishMaxInChinese: Int = SettingChoices.defaultEnglishMaxInChinese,
    val englishMinPosition: Int = SettingChoices.defaultEnglishMinPosition,
    val chineseFirst: Boolean = false,
    val learningLanguage: String = SettingChoices.defaultLearningLanguage,
    /** 功能面板「繁体」开着时的字形：`taiwan` / `hongkong` / `standard`。 */
    val traditionalVariant: String = SettingChoices.defaultTraditionalVariant,
    /** 学习输入习惯：关了不再记新的，已学的照常参与排序。 */
    val learning: Boolean = true,
    /** 记录生词本：关了候选旁仍显示译词，不再记新词与例句。 */
    val vocabulary: Boolean = true,
    val autoPhrase: Boolean = true,
    val autoPhraseMaxChars: Int = 4,
    /** 打开的随包领域词库（文件名不含扩展名）。 */
    val domains: Set<String> = SettingChoices.defaultDomains,
    /** 关掉的导入词库。 */
    val disabledDictionaries: Set<String> = emptySet(),
    /** 一段拼音分几次选时，选好的词先留在组句里、整段选完才上屏；退格先撤回上一次选择。 */
    val holdSelections: Boolean = true,
    /** 拼写纠错（PC 的 `[general] spelling_correction`）：关了拼音只按敲的原样与模糊音读。 */
    val spellingCorrection: Boolean = true,
    /** 常见错音容错与正音标注（PC 的 `[general] misreading_correction`），缺省开。 */
    val misreadingCorrection: Boolean = true,
    /** 零声母简写（PC 的 `[general] zero_initial_abbreviation`）：全拼下 a / e / o 代表对应零声母音节，缺省关。 */
    val zeroInitialAbbreviation: Boolean = false,
    /** 中文词上屏后候选条接着给可能跟在后面的词，点了直接上屏。 */
    val followUps: Boolean = true,
    /** 长候选（4 字及以上）里与首选不一样的字用主题差异色标出（PC 的 `[general] candidate_diff_highlight`），缺省开。 */
    val candidateDiffHighlight: Boolean = true,
    /** 候选后面一次最多配几个 emoji（0 不配），PC 的 `[general] emoji`；颜文字、符号同理。 */
    val emoji: Int = SettingChoices.defaultEmoji,
    val kaomoji: Int = SettingChoices.defaultKaomoji,
    val symbols: Int = SettingChoices.defaultSymbols,
    /** 词库文件变了（导入、删除）就换一个值，好让选项不相等、重新交给会话；不进 JSON。 */
    val dictionariesStamp: Long = 0,
) {
    fun toJson(): String = JSONObject()
        .put("fuzzy", JSONArray(SettingChoices.fuzzy.map { it.key }.filter { it in fuzzy }))
        .put("full_width_punctuation", fullWidthPunctuation)
        .put("half_width_period_after_digit", halfWidthPeriodAfterDigit)
        .put("pair_punctuation", pairPunctuation)
        .put("english_pair_punctuation", englishPairPunctuation)
        .put("english_in_chinese", englishInChinese)
        .put("english_max_in_chinese", englishMaxInChinese.coerceIn(1, SettingChoices.englishMaxLimit))
        .put("english_min_position", englishMinPosition.coerceIn(1, SettingChoices.englishMinPositionLimit))
        .put("chinese_first", chineseFirst)
        .put("learning_language", learningLanguage)
        .put("traditional_variant", traditionalVariant)
        .put("learning", learning)
        .put("vocabulary", vocabulary)
        .put("auto_phrase", autoPhrase)
        .put("auto_phrase_max_chars", autoPhraseMaxChars.coerceIn(2, 10))
        .put("domains", JSONArray(domains.sorted()))
        .put("disabled_dictionaries", JSONArray(disabledDictionaries.sorted()))
        .put("hold_selections", holdSelections)
        .put("spelling_correction", spellingCorrection)
        .put("misreading_correction", misreadingCorrection)
        .put("zero_initial_abbreviation", zeroInitialAbbreviation)
        .put("follow_ups", followUps)
        .put("candidate_diff_highlight", candidateDiffHighlight)
        .put("emoji", emoji)
        .put("kaomoji", kaomoji)
        .put("symbols", symbols)
        .toString()

    companion object {
        const val LEARNING_OFF = "off"
    }
}
