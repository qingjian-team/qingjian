use qingjian_core::{ShuangpinScheme, TraditionalVariant};
use serde::{Deserialize, Serialize};

use super::scheme::Scheme;
use super::{
    Appearance, CandidateRenderer, EmojiCount, FontSize, KeyHintMode, LayoutMode,
    LegacyTraditional, LogLevel, NumpadDigit, PreeditMode, ShiftLetter, ThirdInputMethod,
};
use crate::code_schemes::{self, WUBI86};

/// 每页最多几个候选：数字键 1–9 之外，`0` 代表第 10 个。
pub const MAX_PAGE_SIZE: usize = 10;

/// 当前页第 `position` 格（从 0 数）的角标：与数字键一致，第 10 格写 `0`。
pub fn slot_label(position: usize) -> String {
    if position + 1 == MAX_PAGE_SIZE {
        "0".to_owned()
    } else {
        (position + 1).to_string()
    }
}

/// 全新安装的每页候选数。缺省仍是 9：要 10 个的自己去设置里调。
pub const DEFAULT_PAGE_SIZE: usize = 9;

/// 翻页键对的可选值，第一项是缺省：第一个键向前、第二个向后。
/// 缺省不用 `,` `.`：组句中敲逗号句号应该把首选上屏再补一个全角标点（`nihao,zaima` 一气打完），
/// 拿它们翻页就得先按空格再敲标点。选 `-` `=` 时组句中的 `-` 是翻页，不再进英文直输段（#43）。
pub const PAGE_KEY_OPTIONS: [&str; 3] = ["[]", ",.", "-="];

/// 内置主题的 id。`system` / `light` / `dark` 是外观的写法，不能当主题 id（旧配置里 `theme` 写的是它们）。
pub const DEFAULT_THEME: &str = "qingjian";

/// 缺省翻页键对，与 [`PAGE_KEY_OPTIONS`] 第一项一致。
pub const DEFAULT_PAGE_KEYS: (char, char) = ('[', ']');

/// 键位提示窗口缺省的不透明度（百分比）。
pub const DEFAULT_KEY_HINT_OPACITY: u8 = 85;

/// 候选窗口大小的缺省百分比。
pub const DEFAULT_CANDIDATE_WINDOW_SIZE: u8 = 100;

/// 候选窗口大小的下限（百分比）：再小就看不清候选了。
pub const CANDIDATE_WINDOW_SIZE_MIN: u8 = 75;

/// 候选窗口大小的上限（百分比）。
pub const CANDIDATE_WINDOW_SIZE_MAX: u8 = 150;

/// 把配置里的百分比换成缩放倍数，写出范围的收到 75%–150%。
pub fn candidate_window_scale(percent: u8) -> f32 {
    f32::from(percent.clamp(CANDIDATE_WINDOW_SIZE_MIN, CANDIDATE_WINDOW_SIZE_MAX)) / 100.0
}

pub use qingjian_core::LEARNING_LANGUAGE_OFF;

/// `[general]` 分节：与具体功能无关的常规项。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct GeneralConfig {
    /// 学习语言（ISO 639-1，`en` / `ja` / `es` / `vi` / `de`；`off` 不显示译文）：候选旁显示哪种语言的译文。要有对应的释义表文件才生效。
    pub learning_language: String,

    /// 译词旁是否显示词性标注（v. / n. / adj. / phr. 等，`开发` → v. develop）。缺省开：关掉只留译词。
    /// 译文整体关掉（[`Self::learning_language`] 为 `off`）时此项无效果。
    pub translation_pos: bool,

    /// 候选窗口顶部的拼音行按高亮候选显示带调拼音（`gān'gà`），应用里的拼音不变。缺省关。
    pub show_tones: bool,

    /// 长候选（4 字及以上）里与首选不一样的字用主题差异色标出。缺省开；关掉后整条候选同色。
    pub candidate_diff_highlight: bool,

    /// 每页候选数，1–[`MAX_PAGE_SIZE`]（缺省 9）。
    pub page_size: usize,

    /// 翻页键对，两个字符：前一个上一页、后一个下一页。
    pub page_keys: String,

    /// 候选窗口外观，读用 [`Self::appearance`]。文件里没写时为 `None`（字段级缺省），好认出旧写法：
    /// 2026-09-18 之前外观写在 `theme` 里（`theme = "dark"`）。
    #[serde(default)]
    pub appearance: Option<Appearance>,

    /// 候选窗口主题 id（主题目录名），读用 [`Self::theme_id`]。旧写法里这一项是外观，见上。
    pub theme: String,

    /// 启用独立日历快捷缩写（`rq` / `sj` / `xq` / `jq` / `jr`，缺省开；双拼 / 注音下不按原键触发）。
    /// 关掉后这些缩写不再插进候选，`v` 模式与「日期 / 时间 / 星期」关键词扩展不受影响（#1333）。
    pub calendar_shortcuts: bool,

    /// 单打 `rq` / `sj` / `xq` / `jq` / `jr` 时，把整组写法排到词的前面。
    /// 缺省关：只用简拼的人（`sj` 想打「手机」）会整页看不到词。
    pub calendar_shortcuts_first: bool,

    /// `u` 模式候选旁看不看那行笔顺 / 读音小字。缺省看：笔画打错位时那里给标准笔顺，
    /// 用户照着就能看出自己哪一笔敲错了。
    pub u_mode_stroke_hint: bool,
    /// v 模式的参数位置上打 `cb` 时换成剪贴板内容，只有用户自己打了 `cb` 才读。缺省关：关着时 `cb` 只是普通参数。
    pub v_mode_clipboard_cb: bool,

    /// 候选窗口竖排 / 横排。
    pub layout: LayoutMode,

    /// 横排时上 / 下键把单行展开成多行矩阵（左 / 右键改为移动候选高亮，Esc 第一下先收回）。缺省关：横排下的按键与以前一样。
    pub horizontal_grid: bool,

    /// 横排时翻页键（主翻页键、额外翻页键、PageUp / PageDown、Tab）也把单行展开成矩阵，与 `↓` 展开同一套。
    /// 缺省关：翻页键照旧整页翻（#805）。
    pub grid_page_keys: bool,

    /// 矩阵展开后翻页键（主翻页键、额外翻页键、PageUp / PageDown、Tab）每次逐行移动，而不是一次翻一整屏（#846）。
    /// 缺省关：展开后翻页键一次翻一屏（6 行）。
    pub grid_page_keys_by_row: bool,

    /// 竖排的候选窗口放在光标上方时（下方放不下）候选倒着排，1 在最下面、紧挨输入行。缺省关：1 总在最上面。
    pub vertical_reverse_above: bool,

    /// 候选窗口由青简渲染器还是系统原生绘制。
    pub renderer: CandidateRenderer,

    /// 候选窗口字体的字族名；空为系统字体。只对青简渲染器生效，没装这个字体时回到系统字体。
    pub font: String,

    /// 候选字字号（点），盖过主题的；0 用主题的。不限范围，不是正数的当 0。只对青简渲染器生效。
    pub candidate_font_size: FontSize,

    /// 拼音行字号（点），同上。
    pub preedit_font_size: FontSize,

    /// 译文字号（点），同上。
    pub annotation_font_size: FontSize,

    /// 序号与页码字号（点），同上。
    pub index_font_size: FontSize,

    /// 候选字字重（100–900，与 CSS 的 `font-weight` 一样，50 一档），盖过主题 `candidate` 样式的；0 用主题的。
    /// 不在范围里的当 0，其余取最近的 50 的倍数。只对青简渲染器生效。
    pub candidate_font_weight: u16,

    /// 拼音行字重，写法同上。
    pub preedit_font_weight: u16,

    /// 译文字重，写法同上，盖过主题 `annotation` 样式的。
    pub annotation_font_weight: u16,

    /// 序号与页码字重，写法同上，盖过主题 `index` 样式的。
    pub index_font_weight: u16,

    /// 候选窗口整体大小（百分比，75–150），字号、间距与投影一起缩放；100 跟随主题原尺寸。
    /// 只对青简渲染器生效，Linux 与设置预览已接入，macOS / Windows 待接入。
    pub candidate_window_size: u8,

    /// 候选窗口的过渡与循环动画。关掉与系统「减弱动态效果」一样：高亮直接跳过去，循环动画停在第一帧。
    pub animations: bool,

    /// 组句中的拼音显示在行内、候选窗口还是两处都显示。
    pub preedit: PreeditMode,

    /// 英文模式（Caps Lock 亮着）是否给英文候选（补全与拼错纠正）。关掉就是纯直通。
    pub english_candidates: bool,

    /// 英文模式下数字键选中的英文词后补一个半角空格（`hel` 按 `2` 出 `help `），与空格键选词一致。
    /// 缺省关：数字键选词不带空格。只有 Windows Server 用。
    pub english_digit_space: bool,

    /// 中文模式下中英混输时中文候选总排在英文词前面。缺省关：拼音不像话的输入（`hello`）英文词排第一，
    /// 常在中文模式里打英文词的人不受影响；想要中文永远在前的自己打开。
    pub chinese_first: bool,

    /// 拼写纠错：拼音敲错时（切不动、多敲少敲、敲到旁边的键）给纠正后的候选。缺省开；
    /// 敲的拼音照原样读得通时纠正只当备选，不排第一。关掉后只按敲的原样（与模糊音）读，学过的敲错也不再用。
    pub spelling_correction: bool,

    /// 常见错音容错与正音标注：按大众常见误读拼音打字时（如 `tengman` → `藤蔓(wàn)`）给出目标词并在错字后标注带调正音，
    /// 排在读音对得上的整词之后，不记入个人词频学习。缺省开。
    pub misreading_correction: bool,

    /// 零声母简写：全拼下零声母音节可以用韵头的单韵母代表（`aquan` → 安全、`e'liao` → 饵料）。
    /// 缺省关，关着时切分与不带这个功能完全一致 —— 简拼本来就有歧义，要不要多这一条让用户自己定。
    pub zero_initial_abbreviation: bool,

    /// 中文模式下整段是英文词或英文词的开头时给英文候选与补全（`hello`、`compa` → company）。关掉中文模式只出中文，英文模式照旧。
    pub english_in_chinese: bool,

    /// 中文模式下英文候选（精确词 + 补全）最多几个。缺省 4（1 条精确词 + 3 条补全），1 时只留最靠前的一条。
    pub english_max_in_chinese: usize,

    /// 有中文候选时英文最高排到第几位。缺省 1（不限制）；没有中文候选时英文照旧第一。
    pub english_min_position: usize,

    /// 英文候选旁显示音标（`cargo /ˈkɑrɡoʊ/`）。缺省关，关掉时英文候选与以前完全一样。
    /// 只影响英文候选：中文候选的译词、注音都不走这条路。查不到音标的词不出错、也不显示。
    pub show_english_pronunciation: bool,

    /// 候选后面一次最多配几个 emoji（`kaixin` → 开心 😄），0 时候选里只有字词。
    pub emoji: EmojiCount,

    /// 候选后面一次最多配几个颜文字（`ku` → 哭 (T_T)），缺省 1。
    pub kaomoji: EmojiCount,

    /// 候选后面一次最多配几个符号（`yuedengyu` → 约等于 ≈），缺省 1。
    pub symbols: EmojiCount,

    /// 中西文混排自动空格：汉字与半角字母 / 数字之间补一个空格（「用 Go 写了 30 行」）。缺省关；目前只有 macOS 用。
    pub auto_space: bool,

    /// 中文模式下按住 Shift 敲的字母：交给应用（缺省）还是收进组句缓冲区参与匹配。
    /// 收进组句才能打出「C盘」这类混杂词（`Cpan` 与 `cpan` 一样匹配）。
    pub shift_letter: ShiftLetter,

    /// Windows 中文组句中小键盘数字选候选还是直接输入；主键盘数字不受影响。
    pub numpad_digit: NumpadDigit,

    /// 内置英文模式：开着时单击切换键（`[shortcut] switch_mode`）或按 Caps Lock 能进英文模式。
    /// 关掉后青简保持中文模式，切换键与语言栏按钮都不再切过去；要打英文请用系统快捷键切到别的输入法。
    pub english_mode: bool,

    /// 默认英文：macOS（勾了「单击 Shift」时）与 Windows 是首次使用时，按应用记忆时用于没有记录的应用；Linux 是每个新输入上下文。
    pub default_english: bool,

    /// macOS（勾了「单击 Shift」时按 bundle identifier）与 Windows（按 exe 名）：按应用记住中英状态，仅保存在本次运行期间。
    pub remember_mode_per_app: bool,

    /// 连按两次 Shift 时切换到的第三输入法；缺省关。当前先保存用户选择，运行时接入随第三输入法实现补上。
    pub double_shift_input: ThirdInputMethod,

    /// 中文模式下不在组句时敲的标点转成全角（`，。？！` 等；数字后的 `.` 见 `half_width_period_after_digit`）。
    /// Windows 悬浮状态条上可点切换；macOS 在偏好设置中选择默认模式。
    pub full_width_punctuation: bool,

    /// 英文模式下的同一件事，中英各记一份；缺省半角。只有 Windows 用（macOS 英文模式一律半角）。
    pub english_full_width_punctuation: bool,

    /// 中文与日文模式下敲左括号、左引号、左书名号时连右半边一起补上，光标停在中间（#928）。
    /// macOS 缺省关：补全要系统「辅助功能」权限，用户自己打开时才弹授权框、看得懂为什么；其他平台缺省开。
    pub pair_punctuation: bool,

    /// 英文模式下的同一件事（半角括号与双引号）；缺省关：代码编辑器、浏览器地址栏自己会补，两边一起补会多出一个。
    pub english_pair_punctuation: bool,

    /// 中文标点开着也保持半角的符号，几个字符连写（如 `` ` `` 让它出反引号而不是 `·`，#893）；缺省空。
    /// 只认会转全角的标点，别的字符忽略。
    pub half_width_symbols: String,

    /// 中文标点开着、光标前紧挨着数字时 `.` 保持半角（`3.14`，#1022）；关了出 `。`。小键盘的点一律半角。缺省开。
    pub half_width_period_after_digit: bool,

    /// 组句中敲会转全角的标点（`,` `.` `?` `!` 等，翻页键除外）先把高亮候选上屏、再补该标点
    ///（`nihao,` 一气打完「你好，」）。缺省关：标点进英文直输段整段原样上屏，与以前一致。
    pub punct_commits: bool,

    /// 辅码输入模式：`trigger`（引导键，缺省）或 `direct`（双拼下免引导键直接辅码，全拼自动回退引导键）。
    /// 用字符串不用枚举：退回旧版本或写错时仅该项回缺省，不让整份配置解析失败。
    pub aux_code_mode: String,

    /// 辅码触发键：引导键模式下拼音打完之后敲它进辅码态，缺省 `;`。校验 = 单字符、ASCII 可打印、
    /// 非字母数字、非翻页键（见 [`qingjian_core::is_valid_aux_code_key`]）。
    pub aux_code_key: String,

    /// 双拼直接辅码聚拢键：4 码后敲它将前 4 码锁定为「2 码双拼 + 2 码辅码」单字，缺省 `/`。
    /// 校验规则同 [`Self::aux_code_key`]。
    pub aux_code_gather_key: String,

    /// 候选上是否显示码（与译文拼成一条注记）。缺省关：竖排会挤、横排更难放下。
    pub aux_code_show: bool,

    /// 辅码态下码段只调顺序、不筛候选：对不上码的词留到后面，一个都对不上时按音节拼出提示词
    /// （`fuma;chefu` 是「辅」＝车＋甫）。缺省关，此时码段是过滤器，与辅码一直以来的行为一致。
    pub aux_code_weighting: bool,

    /// 码段删空后是否留在辅码态：开（缺省）时 `;` 仍在、候选全部回来，空码段再按一次退格才退出；
    /// 关则删空即回纯拼音态。
    pub aux_code_keep_empty: bool,

    /// 拼音侧方案：`pinyin`（全拼，缺省）/ `xiaohe` / `ziranma` / `microsoft` / `sogou` / `abc` / `xiaolang` / `shoudao`
    /// / `jiajia` / `ziguang` / `zhuyin`
    /// / `none`（关，只用形码），见 [`Scheme`]。用不认识的写法时按全拼并警告。
    /// 缺省是空串：文件里没写这一项时要去看旧键，见 [`Self::scheme`]。
    pub scheme: String,

    /// 双拼方案下 preedit 显示原始按键字母（按音节隔开，如 `lj'se`）还是展开成全拼音节（`lan'se`）。
    /// 缺省关（展开成全拼音节）；常在双拼中打英文词或需要核对按键的人可打开。
    pub shuangpin_raw_preedit: bool,

    /// 双拼方案下候选窗口的拼音行显示原始按键还是全拼，与 `shuangpin_raw_preedit` 各管各的，两项组合出四种显示。缺省关（全拼）。
    pub shuangpin_raw_window: bool,

    /// 双拼方案下同时接受全拼（同一段输入里两种打法也能混用）。缺省关：只用选定的双拼方案。
    /// 开着时家里有人打双拼、有人打全拼可以共用一份设置。
    pub shuangpin_full_pinyin: bool,

    /// 双拼方案下始终允许简拼（#1324）：即使输入能完整解成双拼，也让单键声母/零声母简拼与完整双拼混合切分并参与排序。
    /// 缺省关，仅在双拼断尾或首音节无法配对时回退简拼。
    pub shuangpin_abbreviation: bool,

    /// 一段拼音分几次选完时，先选的词留在输入框里、整段选完才一起上屏，退格先撤回选择。缺省开；关掉是选了就上屏。
    pub hold_selections: bool,

    /// 双拼键位提示：在候选窗旁画出当前方案的键位，敲了声母后标出能接的韵母键。见 [`KeyHintMode`]。
    pub key_hint: KeyHintMode,

    /// 键位提示窗口的不透明度（百分比，30–100），见 [`Self::key_hint_opacity`]。
    pub key_hint_opacity: u8,

    /// 键位提示键盘的大小（百分比，60–150，在候选字号的比例之上再缩放），见 [`Self::key_hint_size`]。
    pub key_hint_size: u8,

    /// 形码侧方案：`off` 为关，`wubi86` 为内置五笔，其他是用户目录 `schemes/<id>/` 下的方案（见 [`crate::code_schemes`]）。
    /// **与拼音同时开着就是混输**，见 [`Self::mixed`]。缺省是空串：文件里没写这一项时要去看旧键，见 [`Self::code`]。
    pub code: String,

    /// 旧键（2026-10-20 之前的 `[general] wubi`，空串为关、`wubi86` 为开）：只在 [`Self::code`] 里用，不再写出去。
    pub wubi: Option<String>,

    /// 旧键（2026-09-16 之前是 `[general] shuangpin`，空串为全拼）：只在 [`Self::scheme`] 里用来推断方案，
    /// 不再写出去；`scheme` 写了值就不看它。当时 `shuangpin` 与 `zhuyin` 是两个字段表达同一个维度。
    pub shuangpin: Option<String>,

    /// 旧键（同上的 `[general] zhuyin`）：同上。
    pub zhuyin: Option<bool>,

    /// 繁体输出：`off` / `taiwan` / `hongkong` / `standard`，空串为没写，读法见 [`Self::traditional`]。
    /// 词库与学习数据始终是简体，只在出 Core 时换（见 [`TraditionalVariant`]）。
    /// 用字符串不用枚举：配置里出现这一版不认识的写法（退回旧版本时）只让这一项回缺省，不让整个配置解析失败。
    /// 缺省值是 `off`，但配置里没写这一项时读成空串（字段级 `default`），才轮得到旧键。
    #[serde(default)]
    pub traditional_variant: String,

    /// 旧键 `[general] traditional`（0.2.1 及以前是布尔，繁体三档的开发版写过字符串）：只在 [`Self::traditional`] 里用，
    /// `traditional_variant` 写了值就不看它。新写法换了键名，旧版本读到新配置时才不会因类型不符整个解析失败。
    pub traditional: Option<LegacyTraditional>,

    /// 简繁快捷键切回繁体时用的字形，快捷键切到简体时记下切走前那一档；读法见 [`Self::last_traditional`]。
    pub last_traditional: String,

    /// 设置程序等界面用的语言（`zh-Hans`、`en`、`vi`…），`system` 跟随系统，空串是缺省的简体中文；读用 [`Self::ui_locale`]。
    /// 只管界面文字，不影响打字与译文。
    pub ui_language: String,

    /// 日志级别，缺省 info（不含用户敲的内容）。
    pub log_level: LogLevel,

    /// 输入日志：每次上屏记一行到数据目录的 `input-log.jsonl`（敲的键、看到的候选、选了什么），只写本机，
    /// 给离线回归评测与个人模型用。缺省开；关掉就不记，「高级」页可清空。
    pub input_log: bool,

    /// 学习输入习惯：按选择调整候选顺序、记新词与敲错纠正。关掉后不再记，已学的仍参与排序。
    pub learning: bool,

    /// 记录生词本：将上屏的译词、例句与时间线记入本机生词本（`user-vocab.tsv` / `vocab-log.tsv`）。
    /// 缺省开；关掉后候选旁仍照常显示译词，但不再记新记录、也不标生词，已记的保留，可在生词本页清空。
    pub vocabulary: bool,

    /// 把系统的文本替换（macOS「键盘 → 文本替换」）并进自定义短语：输入码敲全后短语排在候选前面，同权重时排在用户自己的短语之后。只有 macOS 用。
    pub system_text_replacements: bool,

    /// 是否在菜单栏显示「中 / 英」状态项（`NSStatusItem`）。缺省开；只有 macOS 用。
    pub menubar_indicator: bool,

    /// macOS 切换输入模式时在光标旁显示主题色提示，缺省仍在右上角。
    pub mode_hint_at_caret: bool,
}

/// 界面语言跟随系统的配置写法。
pub const UI_LANGUAGE_SYSTEM: &str = "system";

/// 配置里没写界面语言时用的语言。
pub const UI_LANGUAGE_DEFAULT: &str = "zh-Hans";

impl Default for GeneralConfig {
    fn default() -> Self {
        Self {
            learning_language: "en".to_owned(),
            translation_pos: true,
            show_tones: false,
            candidate_diff_highlight: true,
            page_size: DEFAULT_PAGE_SIZE,
            page_keys: PAGE_KEY_OPTIONS[0].to_owned(),
            appearance: Some(Appearance::default()),
            theme: DEFAULT_THEME.to_owned(),
            calendar_shortcuts: true,
            calendar_shortcuts_first: false,
            u_mode_stroke_hint: true,
            v_mode_clipboard_cb: false,
            layout: LayoutMode::default(),
            horizontal_grid: false,
            grid_page_keys: false,
            grid_page_keys_by_row: false,
            vertical_reverse_above: false,
            renderer: CandidateRenderer::default(),
            font: String::new(),
            candidate_font_size: FontSize::default(),
            preedit_font_size: FontSize::default(),
            annotation_font_size: FontSize::default(),
            index_font_size: FontSize::default(),
            candidate_font_weight: 0,
            preedit_font_weight: 0,
            annotation_font_weight: 0,
            index_font_weight: 0,
            candidate_window_size: DEFAULT_CANDIDATE_WINDOW_SIZE,
            animations: true,
            preedit: PreeditMode::default(),
            english_candidates: true,
            english_digit_space: false,
            chinese_first: false,
            spelling_correction: true,
            misreading_correction: true,
            zero_initial_abbreviation: false,
            english_in_chinese: true,
            english_max_in_chinese: qingjian_core::ENGLISH_CANDIDATES_MAX,
            english_min_position: 1,
            show_english_pronunciation: false,
            emoji: EmojiCount::default(),
            kaomoji: EmojiCount::new(1),
            symbols: EmojiCount::new(1),
            auto_space: false,
            shift_letter: ShiftLetter::default(),
            numpad_digit: NumpadDigit::default(),
            english_mode: true,
            default_english: false,
            remember_mode_per_app: false,
            double_shift_input: ThirdInputMethod::default(),
            full_width_punctuation: true,
            english_full_width_punctuation: false,
            pair_punctuation: !cfg!(target_os = "macos"),
            english_pair_punctuation: false,
            half_width_symbols: String::new(),
            half_width_period_after_digit: true,
            punct_commits: false,
            aux_code_mode: "trigger".to_owned(),
            aux_code_key: qingjian_core::DEFAULT_AUX_CODE_KEY.to_string(),
            aux_code_gather_key: qingjian_core::DEFAULT_AUX_GATHER_KEY.to_string(),
            aux_code_show: false,
            aux_code_weighting: false,
            aux_code_keep_empty: true,
            scheme: String::new(),
            shuangpin_raw_preedit: false,
            shuangpin_raw_window: false,
            shuangpin_full_pinyin: false,
            shuangpin_abbreviation: false,
            hold_selections: true,
            key_hint: KeyHintMode::default(),
            key_hint_opacity: DEFAULT_KEY_HINT_OPACITY,
            key_hint_size: 100,
            code: String::new(),
            wubi: None,
            shuangpin: None,
            zhuyin: None,
            traditional_variant: TraditionalVariant::Off.key().to_owned(),
            traditional: None,
            last_traditional: String::new(),
            ui_language: String::new(),
            log_level: LogLevel::default(),
            input_log: true,
            learning: true,
            vocabulary: true,
            system_text_replacements: true,
            menubar_indicator: true,
            mode_hint_at_caret: false,
        }
    }
}

/// 配置里的字重：100–900 取最近的 50 的倍数（字体库只给这些档补了字重，别的数会让汉字换字族），0 和范围外的为 `None`。
fn font_weight(value: u16) -> Option<u16> {
    (100..=900).contains(&value).then(|| (value + 25) / 50 * 50)
}

impl GeneralConfig {
    /// 交给 `bamboo_slip_i18n::set_locale` 的界面语言：没写时简体中文（用户多是系统设成英文的中文用户），`system` 跟随系统（空串）。
    pub fn ui_locale(&self) -> &str {
        match self.ui_language.trim() {
            "" => UI_LANGUAGE_DEFAULT,
            UI_LANGUAGE_SYSTEM => "",
            tag => tag,
        }
    }

    /// 繁体输出：`traditional_variant` 优先；没写时看旧键，`true` 是台湾字形（与 0.2.1 的输出相同），字符串按同一套写法读。
    pub fn traditional(&self) -> TraditionalVariant {
        let key = self.traditional_variant.trim();
        if !key.is_empty() {
            return traditional_from_key(key);
        }
        match &self.traditional {
            Some(LegacyTraditional::Flag(true)) => TraditionalVariant::Taiwan,
            Some(LegacyTraditional::Key(key)) => traditional_from_key(key.trim()),
            Some(LegacyTraditional::Flag(false)) | None => TraditionalVariant::Off,
        }
    }

    /// 简繁快捷键从简体切过去的那一档繁体：没写、写的是 `off` 或不认识时用台湾字形（与 0.2.1 的开关相同）。
    pub fn last_traditional(&self) -> TraditionalVariant {
        let key = self.last_traditional.trim();
        if key.is_empty() {
            return TraditionalVariant::Taiwan;
        }
        match traditional_from_key(key) {
            TraditionalVariant::Off => TraditionalVariant::Taiwan,
            variant => variant,
        }
    }

    /// 候选窗口外观。`appearance` 没写时看旧写法（`theme` 写的是 system / light / dark），都没有就跟随系统。
    pub fn appearance(&self) -> Appearance {
        self.appearance
            .or_else(|| Appearance::from_key(self.theme.trim()))
            .unwrap_or_default()
    }

    /// 候选窗口主题 id。没写、空串或旧写法（外观词）都是内置主题。
    pub fn theme_id(&self) -> &str {
        let id = self.theme.trim();
        if id.is_empty() || Appearance::from_key(id).is_some() {
            DEFAULT_THEME
        } else {
            id
        }
    }

    /// 拼音侧方案。`scheme` 没写时用旧键（`shuangpin` / `zhuyin`）推，都没有就是全拼。
    pub fn scheme(&self) -> Scheme {
        let key = self.scheme.trim();
        if !key.is_empty() {
            return match key.parse() {
                Ok(scheme) => scheme,
                Err(_) if code_schemes::is_valid_id(key) => Scheme::Custom,
                Err(_) => {
                    tracing::warn!(key, "不认识的拼音方案，按全拼");
                    Scheme::Pinyin
                }
            };
        }
        if self.zhuyin == Some(true) {
            tracing::info!("[general] zhuyin 已并入 scheme，可改成 scheme = \"zhuyin\"");
            return Scheme::Zhuyin;
        }
        let Some(legacy) = self
            .shuangpin
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        else {
            return Scheme::Pinyin;
        };
        match legacy.parse::<ShuangpinScheme>() {
            Ok(scheme) => {
                tracing::info!(
                    key = scheme.key(),
                    "[general] shuangpin 已并入 scheme，可改成它"
                );
                Scheme::Shuangpin(scheme)
            }
            Err(_) => {
                tracing::warn!(key = legacy, "不认识的双拼方案，按全拼");
                Scheme::Pinyin
            }
        }
    }

    /// 学习语言关着（`learning_language = "off"`）：候选旁不显示译文，生词标记与释义兜底也停。
    pub fn learning_language_off(&self) -> bool {
        self.learning_language
            .trim()
            .eq_ignore_ascii_case(LEARNING_LANGUAGE_OFF)
    }

    /// 当前方案是双拼时是哪一套；不是双拼时为 `None`。
    /// 键位提示窗口的不透明度（0–1），写出范围的收到 30%–100%：太透明就看不见了。
    pub fn key_hint_opacity(&self) -> f32 {
        f32::from(self.key_hint_opacity.clamp(30, 100)) / 100.0
    }

    /// 键位提示键盘的缩放倍数，写出范围的收到 60%–150%。
    pub fn key_hint_size(&self) -> f32 {
        f32::from(self.key_hint_size.clamp(60, 150)) / 100.0
    }

    /// 候选窗口的整体缩放倍数，写出范围的收到 75%–150%。
    pub fn candidate_window_scale(&self) -> f32 {
        candidate_window_scale(self.candidate_window_size)
    }

    pub fn shuangpin(&self) -> Option<ShuangpinScheme> {
        self.scheme().shuangpin()
    }

    /// 拼音侧选的用户双拼方案（id）；不是 [`Scheme::Custom`] 时为 `None`。这里只读配置，方案在不在由壳去找。
    pub fn custom_shuangpin(&self) -> Option<String> {
        (self.scheme() == Scheme::Custom).then(|| self.scheme.trim().to_owned())
    }

    /// 当前方案是不是大千注音。
    pub fn is_zhuyin(&self) -> bool {
        self.scheme() == Scheme::Zhuyin
    }

    /// 形码侧选了哪套方案（id），关着为 `None`。这里只读配置，id 对应的方案在不在由壳去找。
    ///
    /// `code` 没写时看旧键：`wubi = "wubi86"` 是开；更早的配置把五笔写在 `scheme` 里（`wubi86`），
    /// 那时等价于「拼音关 + 五笔开」，[`Self::scheme`] 会解成 [`Scheme::Off`]，这里跟着认下来，
    /// 免得老配置升级后两个轴都关着、一个候选都不出。
    pub fn code(&self) -> Option<String> {
        let key = match self.code.trim() {
            "" => match self.wubi.as_deref().map(str::trim) {
                Some(key) if !key.is_empty() => key,
                _ if matches!(self.scheme.trim(), "wubi" | "wubi86") => WUBI86,
                _ => return None,
            },
            key => key,
        };
        (!matches!(key, "off" | "none")).then(|| key.to_owned())
    }

    /// 拼音与形码同时开着 = 混输：两边都出候选，编码打全的形码词在前。
    pub fn mixed(&self) -> bool {
        self.scheme().is_on() && self.code().is_some()
    }

    /// 辅码输入模式：`"direct"` 为双拼直接辅码，其余（含空串与 `"trigger"`）为引导键模式。
    pub fn aux_code_mode(&self) -> qingjian_core::AuxCodeMode {
        match self.aux_code_mode.trim() {
            "direct" => qingjian_core::AuxCodeMode::Direct,
            "" | "trigger" => qingjian_core::AuxCodeMode::Trigger,
            other => {
                tracing::warn!(
                    mode = other,
                    "unknown aux_code_mode, falling back to trigger"
                );
                qingjian_core::AuxCodeMode::Trigger
            }
        }
    }

    /// 辅码触发键；写得不对（不是单个合法字符，或撞上当前翻页键 / 拼音隔音符 `'`）时退回缺省 `;`。
    pub fn aux_code_key(&self) -> char {
        let mut chars = self.aux_code_key.chars();
        match (chars.next(), chars.next()) {
            (Some(key), None) if qingjian_core::is_valid_aux_code_key(key, self.page_keys()) => key,
            _ => qingjian_core::DEFAULT_AUX_CODE_KEY,
        }
    }

    /// 双拼直接辅码聚拢键；写得不对时退回缺省 `/`。
    pub fn aux_code_gather_key(&self) -> char {
        let mut chars = self.aux_code_gather_key.chars();
        match (chars.next(), chars.next()) {
            (Some(key), None) if qingjian_core::is_valid_aux_code_key(key, self.page_keys()) => key,
            _ => qingjian_core::DEFAULT_AUX_GATHER_KEY,
        }
    }

    /// 设置里的候选字字重：100–900 取最近的 50 的倍数，0 和范围外的为 `None`（用主题的）。
    pub fn candidate_font_weight(&self) -> Option<u16> {
        font_weight(self.candidate_font_weight)
    }

    /// 设置里的拼音行字重，取法同上。
    pub fn preedit_font_weight(&self) -> Option<u16> {
        font_weight(self.preedit_font_weight)
    }

    /// 设置里的译文字重，取法同上。
    pub fn annotation_font_weight(&self) -> Option<u16> {
        font_weight(self.annotation_font_weight)
    }

    /// 设置里的序号与页码字重，取法同上。
    pub fn index_font_weight(&self) -> Option<u16> {
        font_weight(self.index_font_weight)
    }

    /// 夹到合法范围的每页候选数。
    pub fn page_size(&self) -> usize {
        self.page_size.clamp(1, MAX_PAGE_SIZE)
    }

    /// 夹到 1–[`qingjian_core::ENGLISH_CANDIDATES_MAX`] 的英文候选数；写 0 或更大都收到边界。
    pub fn english_max_in_chinese(&self) -> usize {
        self.english_max_in_chinese
            .clamp(1, qingjian_core::ENGLISH_CANDIDATES_MAX)
    }

    /// 夹到 1–[`MAX_PAGE_SIZE`] 的英文最高位次；1 即不限制。
    pub fn english_min_position(&self) -> usize {
        self.english_min_position.clamp(1, MAX_PAGE_SIZE)
    }

    /// 翻页键对；写得不对（不是两个不同的 ASCII 可见字符）时退回缺省。
    pub fn page_keys(&self) -> (char, char) {
        let mut chars = self.page_keys.chars();
        match (chars.next(), chars.next(), chars.next()) {
            (Some(previous), Some(next), None)
                if previous != next
                    && previous.is_ascii_graphic()
                    && next.is_ascii_graphic()
                    && !previous.is_ascii_alphanumeric()
                    && !next.is_ascii_alphanumeric() =>
            {
                (previous, next)
            }
            _ => DEFAULT_PAGE_KEYS,
        }
    }
}

/// 繁体输出的字符串写法；不认识的只让这一项回简体。
fn traditional_from_key(key: &str) -> TraditionalVariant {
    TraditionalVariant::ALL
        .into_iter()
        .find(|variant| variant.key() == key)
        .unwrap_or_else(|| {
            tracing::warn!(key, "不认识的繁体输出写法，按简体");
            TraditionalVariant::Off
        })
}

#[cfg(test)]
mod tests;
