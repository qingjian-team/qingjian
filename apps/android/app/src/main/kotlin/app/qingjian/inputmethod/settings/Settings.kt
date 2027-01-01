package app.qingjian.inputmethod.settings

import android.content.Context
import android.content.SharedPreferences
import app.qingjian.inputmethod.core.InputOptions
import app.qingjian.inputmethod.core.store.SettingChoices
import app.qingjian.inputmethod.keyboard.HapticStrength
import app.qingjian.inputmethod.theme.Appearance
import app.qingjian.inputmethod.theme.TextSize

/** 键盘设置的一份快照；键盘每次重建时读一次。 */
data class Settings(
    val layout: Layout,
    /** 键盘高度，相对缺省行高的百分比。 */
    val heightPercent: Int,
    /** 全面屏适配：键盘下面接一条底栏，左右两个角放 [bottomLeft] / [bottomRight]。 */
    val fullscreenAdapt: Boolean,
    val bottomLeft: BottomAction,
    val bottomRight: BottomAction,
    val haptic: Boolean,
    /** 按键震动的轻重（#775）。 */
    val hapticStrength: HapticStrength,
    val keyPopup: Boolean,
    /** 键面字号档（#826），与候选字号分开。 */
    val keyTextSize: TextSize,
    /** 候选出繁体（字形按 [InputOptions.traditionalVariant]）。 */
    val traditional: Boolean,
    /** 上次用的语言与中英键的另一边（[app.qingjian.inputmethod.service.input.Language] 的名字），没记过为 null。 */
    val language: String?,
    val partner: String?,
    /** 快捷翻译上次选的双向语言对（ISO 639-1 代码），没记过为 null。 */
    val translateSource: String?,
    val translateTarget: String?,
    /** 长按挑语言时另一边固定中文。 */
    val keepChinese: Boolean,
    /** 按住空格不动进语音（缺省开）；关了长按空格只挪光标。 */
    val voiceHoldSpace: Boolean,
    /** 全键盘拼音与英文键盘上手指划过字母连成一串（缺省关）。 */
    val swipeInput: Boolean,
    /** 在键上往上一划上屏键上角标的数字或符号（缺省开），不用长按出气泡。 */
    val flickSymbols: Boolean,
    /** 非组句时在 z / x / c / v 上往下划，快速执行全选 / 剪切 / 复制 / 粘贴（缺省关，#948）。 */
    val flickDownEdit: Boolean,
    /** 长按字母键不滑直接抬手出大写（缺省关，出角标符号）；气泡照样弹，滑着选不受影响。 */
    val longPressUpper: Boolean,
    /** 在删除键上往上一划清掉光标前的全部文字（缺省开），候选条上给「撤销」。 */
    val flickClear: Boolean,
    /** 在删除键上往下划删掉光标前的整行（缺省关）；与上划清空并存，方向不同。 */
    val flickDeleteLine: Boolean,
    /** 在删除键上往左划删掉光标前的一个词（缺省关）；英文数字按整词，汉字按一个字，组句里看 [flickDeleteByCharChinese]。 */
    val flickDeleteWord: Boolean,

    /**
     * 左划/左拖删词时，组句里的中文一步退多少：**开 = 按音节，关（缺省）= 按字**。
     *
     * 正文里的中文本来就以「一个字」为一段（见 `DeleteStep`），这个开关只管还没上屏的拼音：
     * 关着时和按一下删除键一样，一个字母算一格（按字 = 按拼音里的字走）；
     * 开着时按音节，一下退掉一个汉字的拼音（`ni'hao` 一步退掉 `hao`），改错音节时少点几下。
     */
    val flickDeleteByCharChinese: Boolean,

    /**
     * 拖删时对**英文/数字**逐字（缺省关 = 按整词）。
     *
     * 英文词是一长串字母，想精准删到某个字母时打开；关着就是一次退一个词。
     */
    val flickDeleteByCharEnglish: Boolean,
    /** 按住空格左右滑逐字挪光标（缺省开）；关了空格上横滑不响应。 */
    val spaceCursor: Boolean,
    /** 键位排法：缺省是 [Arrangement.STANDARD]，另一套挪动了几个键的位置，见 [Arrangement]。 */
    val arrangement: Arrangement,
    /** 回车键发送消息（缺省关）：开着时在带 `IME_ACTION_SEND | IME_FLAG_NO_ENTER_ACTION` 的聊天多行框里显示「发送」并发送。 */
    val enterSendsMessage: Boolean,
    /** 全键盘底排空格右侧是否显示句号键（缺省开；关掉后宽度并入空格减少误触，#1370）。 */
    val showPeriodKey: Boolean,
    /** 九宫格左侧栏自定义标点（JSON 字符串数组；空表示用内置默认，#1017）。 */
    val nineKeyPunct: String?,
    /** 符号面板「常用」自定义列表（JSON 字符串数组；空表示用内置或自动常用，#1198）。 */
    val commonSymbols: String?,
    /** 固定符号面板「常用」顺序，不随点击重排（#1198）。 */
    val pinCommonSymbols: Boolean,
    /** 双拼方案（Core 的方案名，同 PC 的 `[general] shuangpin`），键盘选「双拼」时用。 */
    val shuangpinScheme: String,
    /** 双拼的 preedit 显示敲的键，不展开成全拼（同 PC 的 `shuangpin_raw_preedit`）。 */
    val shuangpinRawPreedit: Boolean,
    /** 双拼键上印声韵母（缺省开）；关了键面同拼音全键盘。 */
    val shuangpinHints: Boolean,
    /** 形码方案 id（默认 `wubi86`，也支持用户导入的自定义形码方案）。 */
    val codeScheme: String,
    /** 五笔与拼音混输（同 PC 五笔、拼音两边都开）。 */
    val wubiMixed: Boolean,
    /** 单用五笔时满码空码后再敲字母，清掉错码从新字母重起（同 PC 的 `[code.wubi86] clear_on_empty`）。 */
    val wubiClearOnEmpty: Boolean,
    /** 导入或删除自定义方案时更新的时间戳，驱动运行中的键盘重载方案。 */
    val schemesStamp: Long,
    /** 记剪贴板历史（复制的文字、图片存在本机）。 */
    val recordClipboard: Boolean,
    /** 剪贴板最多存多少条，超了丢最旧的。 */
    val clipboardLimit: Int,
    /** 剪贴板里像代码的文字按关键字、字符串、注释、数字上色。 */
    val codeHighlight: Boolean,
    /** 模糊音、中文标点全半角、打拼音时给不给英文词、学习语言、繁体字形、学习开关、附加词库（交给 Core）。 */
    val inputOptions: InputOptions,
    /** 英文键盘也组句给英文词候选；关了字母直接上屏。 */
    val englishCandidates: Boolean,
    /** 补充译词：随包释义表查不到译词的词上屏后问云端补写（缺省关，要先配好云端）。 */
    val glossFill: Boolean,
    /** 云联想与整句补全（缺省关，要先配好云端）。 */
    val cloudPredict: Boolean,
    /** 云联想只在 Wi-Fi（含有线）下发（缺省开）；快捷翻译与补充译词不受限。 */
    val cloudWifiOnly: Boolean,
    /** 通讯录里的名字进候选（缺省关，打开时才要读通讯录的权限），只在本机用。 */
    val contacts: Boolean,
    /** 上屏通讯录里的名字后，候选条接着给这个人的电话、邮箱（缺省开，[contacts] 开着才起作用）。 */
    val contactDetails: Boolean,
    /** 键盘、候选条与面板用的主题（内置主题 id，同 PC 的 `[general] theme`）。 */
    val theme: String,
    val appearance: Appearance,
    /** 候选字号档。 */
    val textSize: TextSize,
    /** 工具栏中间那排放的工具，按勾的先后排（#777）。 */
    val toolbar: List<ToolbarTool>,
    /** 工具栏原始 CSV（原样透传给 Rust `qingjian-mobile`，避免剥离仅 Rust 侧支持的工具项）。 */
    val toolbarCsv: String?,
    /** 分离键盘模式（关闭 / 大屏自动 / 始终开启）。 */
    val splitMode: SplitMode,
    /** 分离键盘左右内侧是否重复放置 G、V 键。 */
    val splitDuplicateKeys: Boolean,
    /** 分离键盘中间留白宽度百分比（50..=150）。 */
    val splitGapPercent: Int,
    /** 实验开关：启用 Rust 全自绘键盘（`qingjian-mobile` + `AndroidBitmap_lockPixels`）。 */
    val rustKeyboard: Boolean,
    /** 自动检查更新（仅宿主 App 每天最多读一次官网版本索引，输入法服务不查更新）。 */
    val updateCheck: Boolean,
    /** 更新渠道：`stable` 正式版 / `beta` 测试版。 */
    val updateChannel: String,
) {
    enum class Layout { QWERTY, NINE_KEY, FOURTEEN_KEY, ZHUYIN, SHUANGPIN, WUBI, STROKE }

    /**
     * 面板与按键的常用手排布。缺省那套一直不变（肌肉记忆）：
     * - [LEFT_THUMB] 让左手大拇指顺手：符号面板分类列与「返回」在左、展开候选侧栏在左。
     * - [RIGHT_THUMB] 让右手大拇指顺手：面板顶栏「返回」镜像到右上、符号面板分类列与「返回」在右。
     */
    enum class Arrangement { STANDARD, LEFT_THUMB, RIGHT_THUMB }

    /** 分离键盘开关模式，ordinal（0/1/2）与名称（OFF/AUTO/ALWAYS）均与 Rust `SplitMode` 一一对应。 */
    enum class SplitMode {
        OFF,
        AUTO,
        ALWAYS,
        ;

        companion object {
            fun of(name: String?): SplitMode = entries.firstOrNull { it.name == name } ?: AUTO
        }
    }

    companion object {
        const val KEY_LAYOUT = "layout"
        const val KEY_HEIGHT = "height_percent"
        const val KEY_FULLSCREEN = "fullscreen_adapt"
        const val KEY_BOTTOM_LEFT = "bottom_left"
        const val KEY_BOTTOM_RIGHT = "bottom_right"
        const val KEY_HAPTIC = "haptic"
        const val KEY_HAPTIC_STRENGTH = "haptic_strength"
        const val KEY_POPUP = "key_popup"
        const val KEY_KEY_TEXT_SIZE = "key_text_size"
        const val KEY_TRADITIONAL = "traditional"
        const val KEY_LANGUAGE = "language"
        const val KEY_PARTNER = "language_partner"
        const val KEY_TRANSLATE_SOURCE = "translate_source"
        const val KEY_TRANSLATE_TARGET = "translate_target"
        const val KEY_KEEP_CHINESE = "keep_chinese"
        const val KEY_VOICE_HOLD_SPACE = "voice_hold_space"
        const val KEY_SWIPE_INPUT = "swipe_input"
        const val KEY_FLICK_SYMBOLS = "flick_symbols"
        const val KEY_FLICK_DOWN_EDIT = "flick_down_edit"
        const val KEY_LONG_PRESS_UPPER = "long_press_upper"
        const val KEY_SPACE_CURSOR = "space_cursor"
        const val KEY_FLICK_CLEAR = "flick_clear"
        const val KEY_FLICK_DELETE_LINE = "flick_delete_line"
        const val KEY_FLICK_DELETE_WORD = "flick_delete_word"
        const val KEY_FLICK_DELETE_BY_CHAR_CHINESE = "flick_delete_by_char_chinese"
        const val KEY_FLICK_DELETE_BY_CHAR_ENGLISH = "flick_delete_by_char_english"
        const val KEY_ARRANGEMENT = "arrangement"
        const val KEY_ENTER_SENDS_MESSAGE = "enter_sends_message"
        const val KEY_SHOW_PERIOD_KEY = "show_period_key"
        const val KEY_NINE_KEY_PUNCT = "nine_key_punct"
        const val KEY_COMMON_SYMBOLS = "common_symbols"
        const val KEY_PIN_COMMON_SYMBOLS = "pin_common_symbols"
        const val KEY_SHUANGPIN = "shuangpin_scheme"
        const val KEY_SHUANGPIN_RAW = "shuangpin_raw_preedit"
        const val KEY_SHUANGPIN_HINTS = "shuangpin_hints"
        const val KEY_CODE_SCHEME = "code_scheme"
        const val KEY_WUBI_MIXED = "wubi_mixed"
        const val KEY_WUBI_CLEAR_ON_EMPTY = "wubi_clear_on_empty"
        const val KEY_SCHEMES_STAMP = "schemes_stamp"
        const val KEY_RECORD_CLIPBOARD = "record_clipboard"
        const val KEY_CLIPBOARD_LIMIT = "clipboard_limit"
        const val KEY_CODE_HIGHLIGHT = "code_highlight"
        const val KEY_FUZZY = "fuzzy"
        const val KEY_FULL_WIDTH = "full_width_punctuation"
        const val KEY_PERIOD_AFTER_DIGIT = "half_width_period_after_digit"
        const val KEY_PAIR_PUNCTUATION = "pair_punctuation"
        const val KEY_ENGLISH_PAIR_PUNCTUATION = "english_pair_punctuation"
        const val KEY_ENGLISH_IN_CHINESE = "english_in_chinese"
        const val KEY_ENGLISH_MAX_IN_CHINESE = "english_max_in_chinese"
        const val KEY_ENGLISH_MIN_POSITION = "english_min_position"
        const val KEY_CHINESE_FIRST = "chinese_first"
        const val KEY_ENGLISH_CANDIDATES = "english_candidates"
        const val KEY_LEARNING_LANGUAGE = "learning_language"
        const val KEY_TRADITIONAL_VARIANT = "traditional_variant"
        const val KEY_LEARNING = "learning"
        const val KEY_VOCABULARY = "vocabulary"
        const val KEY_HOLD_SELECTIONS = "hold_selections"
        const val KEY_SPELLING_CORRECTION = "spelling_correction"
        const val KEY_MISREADING_CORRECTION = "misreading_correction"
        const val KEY_ZERO_INITIAL_ABBREVIATION = "zero_initial_abbreviation"
        const val KEY_FOLLOW_UPS = "follow_ups"
        const val KEY_CANDIDATE_DIFF_HIGHLIGHT = "candidate_diff_highlight"
        const val KEY_EMOJI = "emoji"
        const val KEY_KAOMOJI = "kaomoji"
        const val KEY_SYMBOLS = "symbols"
        const val KEY_DOMAINS = "domains"
        const val KEY_DISABLED_DICTIONARIES = "disabled_dictionaries"
        const val KEY_GLOSS_FILL = "gloss_fill"
        const val KEY_CLOUD_PREDICT = "cloud_predict"
        const val KEY_CLOUD_WIFI_ONLY = "cloud_wifi_only"
        const val KEY_CONTACTS = "contacts"
        const val KEY_CONTACT_DETAILS = "contact_details"
        const val KEY_THEME = "theme"
        const val KEY_APPEARANCE = "appearance"
        const val KEY_TEXT_SIZE = "text_size"
        const val KEY_TOOLBAR = "toolbar"
        const val KEY_SPLIT_MODE = "split_mode"
        const val KEY_SPLIT_DUPLICATE_KEYS = "split_duplicate_keys"
        const val KEY_SPLIT_GAP_PERCENT = "split_gap_percent"
        const val KEY_RUST_KEYBOARD = "rust_keyboard"
        const val KEY_UPDATE_CHECK = "update_check"
        const val KEY_UPDATE_CHANNEL = "update_channel"

        /** 没选过时的主题，同 PC 的缺省主题。 */
        const val DEFAULT_THEME = "qingjian"

        /** 导入或删了词库就改它，键盘重建时交设置、会话按文件重挂。 */
        const val KEY_DICTIONARIES_STAMP = "dictionaries_stamp"

        /** 没选过时的双拼方案，与 PC 设置程序列表的第一个一致。 */
        const val DEFAULT_SHUANGPIN = "xiaohe"

        /** 没选过时的形码方案（内置 86 五笔）。 */
        const val DEFAULT_CODE_SCHEME = "wubi86"

        const val HEIGHT_MIN = 70
        const val HEIGHT_MAX = 150

        const val SPLIT_GAP_MIN = 50
        const val SPLIT_GAP_DEFAULT = 100
        const val SPLIT_GAP_MAX = 150

        fun clampSplitGap(percent: Int): Int = percent.coerceIn(SPLIT_GAP_MIN, SPLIT_GAP_MAX)

        fun preferences(context: Context): SharedPreferences =
            context.getSharedPreferences("settings", Context.MODE_PRIVATE)

        /** 学习语言的代码（`en`…，`off` 不显示译词）；App 的生词本与统计页也按它。 */
        fun learningLanguage(context: Context): String =
            preferences(context).getString(KEY_LEARNING_LANGUAGE, null) ?: SettingChoices.defaultLearningLanguage

        fun load(context: Context): Settings {
            val prefs = preferences(context)
            val rustKeyboard = prefs.getBoolean(KEY_RUST_KEYBOARD, true)
            return Settings(
                // 笔画只有新版键盘有：用旧版键盘时当全键盘，存的选择不动
                layout = Layout.entries.firstOrNull { it.name == prefs.getString(KEY_LAYOUT, null) }
                    ?.takeUnless { it == Layout.STROKE && !rustKeyboard }
                    ?: Layout.QWERTY,
                heightPercent = prefs.getInt(KEY_HEIGHT, 100).coerceIn(HEIGHT_MIN, HEIGHT_MAX),
                fullscreenAdapt = prefs.getBoolean(KEY_FULLSCREEN, true),
                bottomLeft = BottomAction.of(prefs.getString(KEY_BOTTOM_LEFT, null), BottomAction.SWITCH_INPUT_METHOD),
                bottomRight = BottomAction.of(prefs.getString(KEY_BOTTOM_RIGHT, null), BottomAction.VOICE),
                haptic = prefs.getBoolean(KEY_HAPTIC, true),
                hapticStrength = HapticStrength.of(prefs.getString(KEY_HAPTIC_STRENGTH, null)),
                keyPopup = prefs.getBoolean(KEY_POPUP, true),
                keyTextSize = TextSize.of(prefs.getString(KEY_KEY_TEXT_SIZE, null)),
                traditional = prefs.getBoolean(KEY_TRADITIONAL, false),
                language = prefs.getString(KEY_LANGUAGE, null),
                partner = prefs.getString(KEY_PARTNER, null),
                translateSource = prefs.getString(KEY_TRANSLATE_SOURCE, null),
                translateTarget = prefs.getString(KEY_TRANSLATE_TARGET, null),
                keepChinese = prefs.getBoolean(KEY_KEEP_CHINESE, true),
                voiceHoldSpace = prefs.getBoolean(KEY_VOICE_HOLD_SPACE, true),
                swipeInput = prefs.getBoolean(KEY_SWIPE_INPUT, false),
                flickSymbols = prefs.getBoolean(KEY_FLICK_SYMBOLS, true),
                flickDownEdit = prefs.getBoolean(KEY_FLICK_DOWN_EDIT, false),
                longPressUpper = prefs.getBoolean(KEY_LONG_PRESS_UPPER, false),
                flickClear = prefs.getBoolean(KEY_FLICK_CLEAR, true),
                flickDeleteLine = prefs.getBoolean(KEY_FLICK_DELETE_LINE, false),
                flickDeleteWord = prefs.getBoolean(KEY_FLICK_DELETE_WORD, false),
                flickDeleteByCharChinese = prefs.getBoolean(KEY_FLICK_DELETE_BY_CHAR_CHINESE, false),
                flickDeleteByCharEnglish = prefs.getBoolean(KEY_FLICK_DELETE_BY_CHAR_ENGLISH, false),
                spaceCursor = prefs.getBoolean(KEY_SPACE_CURSOR, true),
                arrangement = Arrangement.entries.firstOrNull { it.name == prefs.getString(KEY_ARRANGEMENT, null) }
                    ?: Arrangement.STANDARD,
                enterSendsMessage = prefs.getBoolean(KEY_ENTER_SENDS_MESSAGE, false),
                showPeriodKey = prefs.getBoolean(KEY_SHOW_PERIOD_KEY, true),
                nineKeyPunct = prefs.getString(KEY_NINE_KEY_PUNCT, null),
                commonSymbols = prefs.getString(KEY_COMMON_SYMBOLS, null),
                pinCommonSymbols = prefs.getBoolean(KEY_PIN_COMMON_SYMBOLS, false),
                shuangpinScheme = prefs.getString(KEY_SHUANGPIN, null) ?: DEFAULT_SHUANGPIN,
                shuangpinRawPreedit = prefs.getBoolean(KEY_SHUANGPIN_RAW, false),
                shuangpinHints = prefs.getBoolean(KEY_SHUANGPIN_HINTS, true),
                codeScheme = prefs.getString(KEY_CODE_SCHEME, null) ?: DEFAULT_CODE_SCHEME,
                wubiMixed = prefs.getBoolean(KEY_WUBI_MIXED, false),
                wubiClearOnEmpty = prefs.getBoolean(KEY_WUBI_CLEAR_ON_EMPTY, false),
                schemesStamp = prefs.getLong(KEY_SCHEMES_STAMP, 0),
                recordClipboard = prefs.getBoolean(KEY_RECORD_CLIPBOARD, true),
                clipboardLimit = prefs.getInt(KEY_CLIPBOARD_LIMIT, SettingChoices.defaultClipboardLimit).coerceAtLeast(1),
                codeHighlight = prefs.getBoolean(KEY_CODE_HIGHLIGHT, true),
                inputOptions = InputOptions(
                    fuzzy = prefs.getStringSet(KEY_FUZZY, null).orEmpty().toSet(),
                    fullWidthPunctuation = prefs.getBoolean(KEY_FULL_WIDTH, true),
                    halfWidthPeriodAfterDigit = prefs.getBoolean(KEY_PERIOD_AFTER_DIGIT, true),
                    pairPunctuation = prefs.getBoolean(KEY_PAIR_PUNCTUATION, true),
                    englishPairPunctuation = prefs.getBoolean(KEY_ENGLISH_PAIR_PUNCTUATION, false),
                    englishInChinese = prefs.getBoolean(KEY_ENGLISH_IN_CHINESE, true),
                    englishMaxInChinese = prefs.getInt(KEY_ENGLISH_MAX_IN_CHINESE, SettingChoices.defaultEnglishMaxInChinese)
                        .coerceIn(1, SettingChoices.englishMaxLimit),
                    englishMinPosition = prefs.getInt(KEY_ENGLISH_MIN_POSITION, SettingChoices.defaultEnglishMinPosition)
                        .coerceIn(1, SettingChoices.englishMinPositionLimit),
                    chineseFirst = prefs.getBoolean(KEY_CHINESE_FIRST, false),
                    learningLanguage = learningLanguage(context),
                    traditionalVariant = prefs.getString(KEY_TRADITIONAL_VARIANT, null) ?: SettingChoices.defaultTraditionalVariant,
                    learning = prefs.getBoolean(KEY_LEARNING, true),
                    vocabulary = prefs.getBoolean(KEY_VOCABULARY, true),
                    holdSelections = prefs.getBoolean(KEY_HOLD_SELECTIONS, true),
                    spellingCorrection = prefs.getBoolean(KEY_SPELLING_CORRECTION, true),
                    misreadingCorrection = prefs.getBoolean(KEY_MISREADING_CORRECTION, true),
                    zeroInitialAbbreviation = prefs.getBoolean(KEY_ZERO_INITIAL_ABBREVIATION, false),
                    followUps = prefs.getBoolean(KEY_FOLLOW_UPS, true),
                    candidateDiffHighlight = prefs.getBoolean(KEY_CANDIDATE_DIFF_HIGHLIGHT, true),
                    emoji = prefs.getInt(KEY_EMOJI, SettingChoices.defaultEmoji),
                    kaomoji = prefs.getInt(KEY_KAOMOJI, SettingChoices.defaultKaomoji),
                    symbols = prefs.getInt(KEY_SYMBOLS, SettingChoices.defaultSymbols),
                    domains = prefs.getStringSet(KEY_DOMAINS, null)?.toSet() ?: SettingChoices.defaultDomains,
                    disabledDictionaries = prefs.getStringSet(KEY_DISABLED_DICTIONARIES, null).orEmpty().toSet(),
                    dictionariesStamp = prefs.getLong(KEY_DICTIONARIES_STAMP, 0),
                ),
                englishCandidates = prefs.getBoolean(KEY_ENGLISH_CANDIDATES, true),
                glossFill = prefs.getBoolean(KEY_GLOSS_FILL, false),
                cloudPredict = prefs.getBoolean(KEY_CLOUD_PREDICT, false),
                cloudWifiOnly = prefs.getBoolean(KEY_CLOUD_WIFI_ONLY, true),
                contacts = prefs.getBoolean(KEY_CONTACTS, false),
                contactDetails = prefs.getBoolean(KEY_CONTACT_DETAILS, true),
                theme = prefs.getString(KEY_THEME, null) ?: DEFAULT_THEME,
                appearance = Appearance.of(prefs.getString(KEY_APPEARANCE, null)),
                textSize = TextSize.of(prefs.getString(KEY_TEXT_SIZE, null)),
                toolbar = ToolbarTool.parse(prefs.getString(KEY_TOOLBAR, null)),
                toolbarCsv = prefs.getString(KEY_TOOLBAR, null),
                splitMode = SplitMode.of(prefs.getString(KEY_SPLIT_MODE, null)),
                splitDuplicateKeys = prefs.getBoolean(KEY_SPLIT_DUPLICATE_KEYS, true),
                splitGapPercent = clampSplitGap(prefs.getInt(KEY_SPLIT_GAP_PERCENT, SPLIT_GAP_DEFAULT)),
                rustKeyboard = rustKeyboard,
                updateCheck = prefs.getBoolean(KEY_UPDATE_CHECK, true),
                updateChannel = prefs.getString(KEY_UPDATE_CHANNEL, null) ?: "stable",
            )
        }
    }
}
