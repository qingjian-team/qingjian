use qingjian_core::TraditionalVariant;
use qingjian_platform::protocol::{CandidateSkin, KeyModifiers};
use qingjian_platform::{
    Appearance, AppsConfig, CandidateRenderer, CommitKeys, Config, FontSlot, HighlightKeys,
    KeyCombo, KeyHintMode, LayoutMode, LogLevel, NumpadDigit, PageKeys, PreeditMode,
    QuickSelectKeys, Scheme, SwitchKeys, ThirdInputMethod,
};
use qingjian_render::{TextWeights, UserFonts};

use super::{FontSizes, RenderSettings};

/// Router 要用的配置项，与 macOS 壳的 `Host` 字段对齐。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RouterConfig {
    /// 每页候选数（`[general] page_size`）。
    pub page_size: usize,

    /// 云端候选在第一页预留的格数（`[predict] slots`）。
    pub cloud_slots: usize,

    /// 是否请求云端候选词和整句补全（`[predict] enabled`）。
    pub cloud_enabled: bool,

    /// 是否显示相邻换位纠错提示（`[general] transpose_hint`，缺省关）。
    pub transpose_hint: bool,

    /// 采用相邻换位提示的上屏键（`[shortcut] accept_transpose_hint`），让路后无效时为空。
    pub accept_transpose_hint: Option<KeyCombo>,

    /// 中文模式下 Shift+字母收进组句缓冲区（`[general] shift_letter = "compose"`）。
    /// 关着（缺省）时壳把大写字母交给应用，与以前一致。
    pub shift_letter_compose: bool,

    /// 中文组句中小键盘数字的用途（`[general] numpad_digit`）。
    pub numpad_digit: NumpadDigit,

    /// 候选排布（`[general] layout`）。
    pub layout: LayoutMode,

    /// 横排时上 / 下键把单行展开成多行矩阵（`[general] horizontal_grid`）。
    pub horizontal_grid: bool,

    /// 横排时翻页键也把单行展开成矩阵（`[general] grid_page_keys`）。
    pub grid_page_keys: bool,

    /// 横排矩阵展开后翻页键每次逐行移动而不是翻整屏（`[general] grid_page_keys_by_row`）。
    pub grid_page_keys_by_row: bool,

    /// 候选窗口外观（`[general] appearance`，兼容旧写法见 [`qingjian_platform::GeneralConfig::appearance`]）。
    pub appearance: Appearance,

    /// 候选窗口 / 状态条由青简渲染器还是 GDI 画（`[general] renderer`）。
    pub renderer: CandidateRenderer,

    /// 当前主题选的几处字体（[`FontSlot`]）；只对青简渲染器生效。
    pub fonts: UserFonts,

    /// 候选窗口主题 id（`[general] theme`）；只对青简渲染器生效。
    pub theme: String,

    /// 候选、拼音、译文、序号字号。
    pub font_sizes: FontSizes,

    /// 候选、拼音、译文、序号的字重；只对青简渲染器生效。
    pub weights: TextWeights,

    /// 过渡动画（`[general] animations`）。
    pub animations: bool,

    /// 竖排窗口在光标上方时倒着排（`[general] vertical_reverse_above`）。
    pub reverse_above: bool,

    /// 主题派生的 TSF 进程内候选窗外观；`renderer = "system"` 时为 `None`。
    pub candidate_skin: Option<CandidateSkin>,

    /// 开启译文显示时横排固定预留译文行高度（`!config.general.learning_language_off()`）。
    pub keep_annotation_line: bool,

    /// 用户主题目录的戳，热加载轮询时更新；不来自配置文件，重读配置时沿用。
    pub themes_stamp: u64,

    /// 拼音显示位置（`[general] preedit`）。
    pub preedit: PreeditMode,

    /// 翻页键对（`[general] page_keys`，上一页 / 下一页）。
    pub page_keys: (char, char),

    /// 同时启用的额外翻页键。
    pub extra_page_keys: PageKeys,

    /// 英文模式给不给英文候选（`[general] english_candidates`）。
    pub english_candidates: bool,

    /// 英文模式数字选词后在词尾补一个半角空格（`[general] english_digit_space`）。缺省关。
    pub english_digit_space: bool,

    /// 内置英文模式总开关（`[general] english_mode`）：关掉后状态条上的「中 / 英」不再切模式
    /// （切换键与语言栏按钮由 DLL 按同一项拦住，见 `com::service::mode`）。
    pub english_mode: bool,

    /// 首次使用时的中英模式。
    pub default_english: bool,

    /// 按应用 exe 名记住模式，缺省仍为全局共享。
    pub remember_mode_per_app: bool,

    /// 中英切换键（`[shortcut] switch_mode`）：由 Server 经协议下发给 DLL，由它认键。
    pub switch_mode: SwitchKeys,

    /// 双击 Shift 切换到的第三输入法。
    pub double_shift_input: ThirdInputMethod,

    /// 候选高亮由哪对方向键移动（`[shortcut] highlight_keys`）。
    pub highlight_keys: HighlightKeys,

    /// 标点切换组合键；空为禁用。
    pub toggle_punctuation: Option<KeyCombo>,

    /// 中文模式下不在组句时的标点转全角（`[general] full_width_punctuation`）；状态条可切。
    pub full_width: bool,

    /// 英文模式的那一份（`[general] english_full_width_punctuation`）。
    pub english_full_width: bool,

    /// 中文与日文模式的成对符号自动补全（`[general] pair_punctuation`）。
    pub pair_punctuation: bool,

    /// 英文模式的成对符号自动补全（`[general] english_pair_punctuation`）。
    pub english_pair_punctuation: bool,

    /// 组句中可转全角的标点先把高亮候选上屏再补标点（`[general] punct_commits`）；
    /// 关掉恢复老行为：标点进英文直输段。缺省开。
    pub punct_commits: bool,

    /// 大千注音（`[general]` zhuyin）。
    pub zhuyin: bool,

    /// 按应用的设置（`[apps]`），按宿主 exe 名认。
    pub apps: AppsConfig,

    /// 上屏第一 / 第二个译词的修饰键（`[shortcut] translation` / `translation_second`）。
    pub translation_keys: (KeyModifiers, KeyModifiers),

    /// 「翻译选中文字」快捷键（`[shortcut] translate_selection`）。
    pub translate_selection: KeyCombo,

    /// 没在组句时打开符号面板翻译组的快捷键（`[shortcut] translate_panel`）。
    pub translate_panel: KeyCombo,

    /// 空闲时打开符号面板；与原有快捷键冲突时不启用。
    pub symbol_panel: Option<KeyCombo>,

    /// 组句中按需调用 AI 的快捷键（`[shortcut] predict`）。
    pub predict: KeyCombo,

    /// 朗读当前高亮候选的快捷键（`[shortcut] pronounce`），空串表示关闭。
    pub pronounce: Option<KeyCombo>,

    /// 组句时上屏高亮候选与原样上屏字母的键（`[shortcut] commit_candidate` / `commit_raw`）。
    pub commit_keys: CommitKeys,

    /// 组句时直接上屏当前页第 2 / 第 3 个候选的符号键（`[shortcut] select_second` / `select_third`）。
    pub quick_select: QuickSelectKeys,

    /// 组句时手动插入音节分隔符的符号键（`[shortcut] separator`，缺省 `'`）。
    pub separator_key: Option<char>,

    /// 简繁切换快捷键；与选区翻译相同时不登记，保留翻译行为。
    pub toggle_traditional: Option<KeyCombo>,

    /// 组句中切换单字模式的快捷键（`[shortcut] single_chars`）；与别的组合键撞了时不用（见本文件的 `single_chars_key`）。
    pub single_chars: Option<KeyCombo>,

    /// 组句中按词跳的快捷键（`[shortcut] next_word`）；与别的组合键撞了时不用，同 `single_chars`。
    pub next_word: Option<KeyCombo>,

    /// 组句中按 `Ctrl + 字母` 跳到对应首字母音节前（`[shortcut] syllable_jump`）。
    pub syllable_jump: bool,

    /// 以词定字的快捷键（`[shortcut] pick_char`）：取高亮候选的第一个字，带 Shift 取最后一个字。
    /// 缺省关；撞了组合键、或那个键是翻页键时不用。
    pub pick_char: Option<KeyCombo>,

    /// 悬浮状态条开关（`[status_bar] enabled`）。
    pub status_enabled: bool,

    /// 状态条记住的位置（`[status_bar] x` / `y`，内容左上角物理像素）。
    pub status_pos: Option<(i32, i32)>,

    /// 状态条大小（`[status_bar] size`，百分比，已收到 60–150）。
    pub status_size: u8,

    /// 拼音侧方案（`[general] scheme`）。
    pub scheme: Scheme,

    /// 繁体输出（`[general] traditional_variant`），给候选窗口主题显示简 / 繁。
    pub traditional: bool,

    /// 简繁快捷键从简体切回去的那一档（`[general] last_traditional`）。
    pub last_traditional: TraditionalVariant,

    /// 辅码触发键（`[general] aux_code_key`，缺省 `;`）；非法值退回缺省。
    pub aux_code_key: char,

    /// 候选上是否显示辅码（`[general] aux_code_show`）。随帧下发给候选窗。
    pub aux_code_show: bool,

    /// 译词旁是否显示词性标注（`[general] translation_pos`）。随帧下发给候选窗。
    pub translation_pos: bool,

    /// 英文候选的 `reading` 是音标、用淡色画（`[general] show_english_pronunciation`）。随帧下发。
    pub show_english_pronunciation: bool,

    /// 长候选（4 字及以上）里与首选不一样的字用主题差异色标出（`[general] candidate_diff_highlight`）。
    pub candidate_diff_highlight: bool,

    /// 键位提示（`[general] key_hint`）。
    pub key_hint: KeyHintMode,

    /// 键位提示窗口的不透明度与键盘大小，百分比（`[general] key_hint_opacity` / `key_hint_size`，已夹到范围内）。
    pub key_hint_look: (u8, u8),

    /// 日志级别（`[general] log_level`）：`Debug` 时允许 TSF DLL 写排查日志，缺省 `Info` 不落盘。
    pub log_level: LogLevel,
}

impl RouterConfig {
    /// 全局开关开着，且应用在 `[apps] english_candidates_on` 白名单里；没报应用名按不给。
    pub fn english_candidates_in(&self, app: Option<&str>) -> bool {
        self.english_candidates && self.apps.english_candidates_on(app)
    }

    /// 横排矩阵这套按键是否生效：开关开着（`[general] horizontal_grid`）而且排布是横排。
    pub fn grid_keys(&self) -> bool {
        self.horizontal_grid && self.layout == LayoutMode::Horizontal
    }

    /// 翻页键展开矩阵是否生效：开关开着（`[general] grid_page_keys`）而且排布是横排。
    pub fn page_keys_expand(&self) -> bool {
        self.grid_page_keys && self.layout == LayoutMode::Horizontal
    }

    /// 方向键分拼音行与候选两区（Core 的 `arrows::route`）：横排，而且高亮移动键选了 `←` / `→`。
    pub fn two_area_arrows(&self) -> bool {
        self.layout == LayoutMode::Horizontal && self.highlight_keys == HighlightKeys::LeftRight
    }

    /// 按当前渲染设置重算主题派生的回退外观（主题文件或渲染相关的配置改了之后调用）。
    pub fn refresh_candidate_skin(&mut self) {
        self.candidate_skin = crate::fallback_skin::resolve(
            self.renderer,
            &self.theme,
            &self.fonts,
            self.font_sizes,
            self.weights,
        );
    }

    /// 交给 UI 线程的画法。
    pub fn render_settings(&self) -> RenderSettings {
        RenderSettings {
            renderer: self.renderer,
            fonts: self.fonts.clone(),
            theme: self.theme.clone(),
            font_sizes: self.font_sizes,
            weights: self.weights,
            animations: self.animations,
            reverse_above: self.reverse_above,
            keep_annotation_line: self.keep_annotation_line,
            themes_stamp: self.themes_stamp,
        }
    }
}

impl From<&Config> for RouterConfig {
    fn from(config: &Config) -> Self {
        let mut router = Self {
            page_size: config.general.page_size(),
            cloud_slots: config.predict.slots,
            cloud_enabled: config.predict.enabled,
            transpose_hint: config.general.transpose_hint,
            accept_transpose_hint: config.shortcut.accept_transpose_hint_key(),
            shift_letter_compose: config.general.shift_letter.compose(),
            numpad_digit: config.general.numpad_digit,
            layout: config.general.layout,
            horizontal_grid: config.general.horizontal_grid,
            grid_page_keys: config.general.grid_page_keys,
            grid_page_keys_by_row: config.general.grid_page_keys_by_row,
            appearance: config.general.appearance(),
            renderer: config.general.renderer,
            fonts: UserFonts {
                candidate: config.active_font(FontSlot::Candidate).to_owned(),
                candidate_latin: config.active_font(FontSlot::CandidateLatin).to_owned(),
                preedit: config.active_font(FontSlot::Preedit).to_owned(),
                annotation: config.active_font(FontSlot::Annotation).to_owned(),
                annotation_latin: config.active_font(FontSlot::AnnotationLatin).to_owned(),
                index: config.active_font(FontSlot::Index).to_owned(),
            },
            theme: config.general.theme_id().to_owned(),
            font_sizes: FontSizes {
                candidate: config.general.candidate_font_size,
                preedit: config.general.preedit_font_size,
                annotation: config.general.annotation_font_size,
                index: config.general.index_font_size,
            },
            weights: TextWeights {
                candidate: config.general.candidate_font_weight(),
                preedit: config.general.preedit_font_weight(),
                annotation: config.general.annotation_font_weight(),
                index: config.general.index_font_weight(),
            },
            animations: config.general.animations,
            reverse_above: config.general.vertical_reverse_above,
            candidate_skin: None,
            keep_annotation_line: !config.general.learning_language_off(),
            themes_stamp: 0,
            preedit: config.general.preedit,
            page_keys: config.general.page_keys(),
            extra_page_keys: config.shortcut.extra_page_keys,
            english_candidates: config.general.english_candidates,
            english_digit_space: config.general.english_digit_space,
            english_mode: config.general.english_mode,
            default_english: config.general.default_english,
            remember_mode_per_app: config.general.remember_mode_per_app,
            switch_mode: config.shortcut.switch_mode,
            double_shift_input: config.general.double_shift_input,
            highlight_keys: config.shortcut.highlight_keys,
            toggle_punctuation: config.shortcut.toggle_punctuation,
            full_width: config.general.full_width_punctuation,
            english_full_width: config.general.english_full_width_punctuation,
            pair_punctuation: config.general.pair_punctuation,
            english_pair_punctuation: config.general.english_pair_punctuation,
            punct_commits: config.general.punct_commits,
            zhuyin: config.general.is_zhuyin(),
            apps: config.apps.clone(),
            translation_keys: {
                let (first, second) = config.shortcut.translation_keys();
                (first.into(), second.into())
            },
            translate_selection: config.shortcut.translate_selection,
            translate_panel: config.shortcut.translate_panel,
            symbol_panel: config.shortcut.symbol_panel_key(),
            predict: config.shortcut.predict,
            pronounce: config.shortcut.pronounce,
            commit_keys: config.shortcut.commit_keys_for(
                config.general.page_keys(),
                config
                    .aux_code
                    .enabled
                    .then(|| match config.general.aux_code_mode() {
                        qingjian_core::AuxCodeMode::Trigger => config.general.aux_code_key(),
                        qingjian_core::AuxCodeMode::Direct => config.general.aux_code_gather_key(),
                    }),
            ),
            quick_select: config.shortcut.quick_select_keys(),
            separator_key: config.shortcut.separator_key(),
            toggle_traditional: config
                .shortcut
                .toggle_traditional
                .filter(|key| *key != config.shortcut.translate_selection),
            single_chars: config.shortcut.single_chars_key(),
            next_word: config.shortcut.next_word_key(),
            syllable_jump: config.shortcut.syllable_jump,
            pick_char: config.shortcut.pick_char_key(config.general.page_keys()),
            status_enabled: config.status_bar.enabled,
            status_pos: config.status_bar.x.zip(config.status_bar.y),
            status_size: config.status_bar.size.clamp(60, 150),
            scheme: config.general.scheme(),
            traditional: config.general.traditional() != TraditionalVariant::Off,
            last_traditional: config.general.last_traditional(),
            aux_code_key: config.general.aux_code_key(),
            aux_code_show: config.general.aux_code_show,
            translation_pos: config.general.translation_pos,
            show_english_pronunciation: config.general.show_english_pronunciation,
            candidate_diff_highlight: config.general.candidate_diff_highlight,
            key_hint: config.general.key_hint,
            key_hint_look: (
                config.general.key_hint_opacity.clamp(30, 100),
                config.general.key_hint_size.clamp(60, 150),
            ),
            log_level: config.general.log_level,
        };
        router.refresh_candidate_skin();
        router
    }
}

impl Default for RouterConfig {
    fn default() -> Self {
        Self::from(&Config::default())
    }
}
