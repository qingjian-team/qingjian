//! 只在部分平台显示的设置项：各平台的输入法读不读它，设置程序就按这张表显示或隐藏。
//! 新加的设置项若只做了一个平台，在这里登记另外两个平台是「不适用」还是「待实现」。

mod platform;
mod status;

pub use platform::Platform;
pub use status::Status;

#[cfg(test)]
use crate::page_id::PageId;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Feature {
    /// 输入页的辅码与码表。
    AuxCode,
    /// 形码，以及用户目录 `schemes/` 里的形码与双拼方案。
    Schemes,
    /// 五笔连续上屏的自动组词开关与最大词长。
    AutoPhrase,
    /// 中英文切换键。
    SwitchKeys,
    /// 切换键里的单击 Ctrl 与 Ctrl + Alt + Space：macOS 只认单击 Shift。
    SwitchKeyCombos,
    /// 切换键里的「Ctrl + Space（系统）」：改的是 Windows 的系统热键。
    SystemCtrlSpace,
    DefaultEnglish,
    RememberModePerApp,
    /// 英文模式的全半角标点。
    EnglishPunctuation,
    AutoSpace,
    StatusBar,
    /// macOS 菜单栏的「中 / 英」状态项。
    MenubarIndicator,
    ModeHintAtCaret,
    /// 横排时 ↑ / ↓ 展开成多行。
    HorizontalGrid,
    /// 横排时翻页键也展开成多行。
    GridPageKeys,
    /// 横排矩阵展开后翻页键逐行移动。
    GridPageKeysByRow,
    /// 组句时上屏候选与上屏字母的键可以换。
    CommitKeys,
    /// macOS 回车优先上屏译词。
    EnterTranslation,
    ExtraPageKeys,
    HighlightKeys,
    ExtraCandidateNavigation,
    TogglePunctuation,
    /// 简体与上次用的繁体之间切换输出字形。
    ToggleTraditional,
    /// 英文模式数字选词后补的半角空格（#1479）。
    EnglishDigitSpace,
    SystemTextReplacements,
    /// 统计页的云服务用量，测试连接也记进去。
    ApiUsage,
    /// Windows 的手动云联想与请求节奏设置。
    CloudRequestControls,
    /// 上屏的整句翻译后记进生词本（随释义兜底）。
    VocabularyTranslation,
    /// 双拼键位提示：候选窗旁画键盘。
    KeyHint,
    /// 拼音行按高亮候选显示带调拼音。
    ShowTones,
    /// 长候选里与首选不一样的字用主题差异色标出。
    CandidateDiffHighlight,
    /// 「实验功能」页：下载、启用知意与含章·通变。
    ExperimentalModels,
    /// 知意性能模式里的「自动」档：按供电与低电量状态自动切档。
    ZhiyiAutoTier,
    /// 「实验功能」页的青简剪贴板。
    Clipboard,
    /// v 模式参数里的 `cb` 换成系统剪贴板内容（「快捷键」页）。
    VClipboardArg,
    /// 中文组句中的小键盘数字：选候选还是进组句。
    NumpadDigit,
    /// 双拼候选窗口的拼音行显示敲的键。
    ShuangpinRawWindow,

    /// 没在打字时打开符号面板翻译组的快捷键。
    TranslatePanel,

    /// 空闲时打开符号面板。
    SymbolPanel,

    /// 组句时切换单字模式的快捷键（#848）。
    SingleChars,
    /// 组句时按词跳的快捷键。
    NextWord,
    /// 组句时按 `Ctrl + 字母`（macOS 为 `⌃ + 字母`）跳到对应首字母的音节前。
    SyllableJump,

    /// 删除光标前一个音节、清空整段组句的快捷键。
    CompositionEditing,

    /// 候选字与译文的字重。
    CandidateFontWeight,
    /// 英文、拼音、译文、序号单独选字体。
    SeparateFonts,
    /// 成对符号（中文与英文两个开关）。
    PairPunctuation,
    /// 竖排窗口在光标上方时倒着排。
    VerticalReverseAbove,
    /// 候选窗口的过渡动画与主题动画。
    Animations,
    /// 组句时朗读当前高亮候选的快捷键（Windows 用系统语音）。
    Pronounce,
    /// 组句时取高亮候选第一个 / 最后一个字的快捷键。
    PickChar,

    /// 全拼相邻键换位纠错提示的总开关与采用键（Windows）。
    TransposeHint,
}

impl Feature {
    #[cfg(test)]
    pub const ALL: [Self; 51] = [
        Self::AuxCode,
        Self::Schemes,
        Self::AutoPhrase,
        Self::SwitchKeys,
        Self::SwitchKeyCombos,
        Self::SystemCtrlSpace,
        Self::DefaultEnglish,
        Self::RememberModePerApp,
        Self::EnglishPunctuation,
        Self::AutoSpace,
        Self::StatusBar,
        Self::MenubarIndicator,
        Self::ModeHintAtCaret,
        Self::HorizontalGrid,
        Self::GridPageKeys,
        Self::GridPageKeysByRow,
        Self::CommitKeys,
        Self::EnterTranslation,
        Self::ExtraPageKeys,
        Self::HighlightKeys,
        Self::ExtraCandidateNavigation,
        Self::TogglePunctuation,
        Self::ToggleTraditional,
        Self::EnglishDigitSpace,
        Self::SystemTextReplacements,
        Self::ApiUsage,
        Self::CloudRequestControls,
        Self::VocabularyTranslation,
        Self::KeyHint,
        Self::ShowTones,
        Self::CandidateDiffHighlight,
        Self::ExperimentalModels,
        Self::ZhiyiAutoTier,
        Self::Clipboard,
        Self::VClipboardArg,
        Self::NumpadDigit,
        Self::ShuangpinRawWindow,
        Self::TranslatePanel,
        Self::SymbolPanel,
        Self::SingleChars,
        Self::NextWord,
        Self::SyllableJump,
        Self::CompositionEditing,
        Self::CandidateFontWeight,
        Self::SeparateFonts,
        Self::PairPunctuation,
        Self::VerticalReverseAbove,
        Self::Animations,
        Self::Pronounce,
        Self::PickChar,
        Self::TransposeHint,
    ];

    /// 当前平台显示这一项。
    pub fn here(self) -> bool {
        self.status(Platform::CURRENT) == Status::Supported
    }

    pub fn status(self, platform: Platform) -> Status {
        let [macos, windows, linux] = self.table();
        match platform {
            Platform::MacOs => macos,
            Platform::Windows => windows,
            Platform::Linux => linux,
        }
    }

    /// macOS、Windows、Linux 依次。
    fn table(self) -> [Status; 3] {
        use Status::{NotApplicable as No, Planned as Todo, Supported as Yes};
        match self {
            Self::AuxCode => [Yes, Yes, Todo],
            Self::Schemes => [Yes, Yes, Yes],
            Self::AutoPhrase => [Yes, Yes, Yes],
            Self::SwitchKeys => [Yes, Yes, Yes],
            // macOS 只做了单击 Shift，Caps Lock 仍是系统那一套
            Self::SwitchKeyCombos => [No, Yes, Yes],
            Self::SystemCtrlSpace => [No, Yes, No],
            Self::DefaultEnglish => [Yes, Yes, Yes],
            Self::RememberModePerApp => [Yes, Yes, Todo],
            // macOS 英文模式一律半角
            Self::EnglishPunctuation => [No, Yes, Yes],
            // 要读应用里光标前的字
            Self::AutoSpace => [Yes, Yes, Todo],
            // macOS 看菜单栏图标，Linux 看 Fcitx5 的托盘
            Self::StatusBar => [No, Yes, No],
            // 只有 macOS 自己放了一个菜单栏状态项
            Self::MenubarIndicator => [Yes, No, No],
            Self::ModeHintAtCaret => [Yes, No, No],
            Self::HorizontalGrid => [Yes, Yes, Todo],
            Self::GridPageKeys => [Yes, Yes, Todo],
            Self::GridPageKeysByRow => [Yes, Yes, Todo],
            // macOS 的空格走 insertText、回车走 insertNewline:，要另接
            Self::CommitKeys => [Todo, Yes, Yes],
            Self::EnterTranslation => [Yes, Todo, Todo],
            Self::ExtraPageKeys => [Yes, Yes, Todo],
            Self::HighlightKeys => [Yes, Yes, Todo],
            Self::ExtraCandidateNavigation => [Yes, Todo, Todo],
            Self::TogglePunctuation => [Yes, Yes, Todo],
            Self::ToggleTraditional => [Todo, Yes, Todo],
            Self::EnglishDigitSpace => [Todo, Yes, Todo],
            // 系统的文本替换只有 macOS 有
            Self::SystemTextReplacements => [Yes, No, No],
            Self::ApiUsage => [Yes, Yes, Yes],
            Self::CloudRequestControls => [Yes, Yes, Yes],
            Self::VocabularyTranslation => [Yes, Yes, Yes],
            // 符号面板只有 macOS 与 Windows 有
            Self::TranslatePanel => [Yes, Yes, No],
            Self::SymbolPanel => [Todo, Yes, No],
            Self::KeyHint => [Yes, Yes, Todo],
            // Server 还没给 Fcitx 面板的拼音行换成带调读音
            Self::ShowTones => [Yes, Yes, Todo],
            // Linux Server 的帧还不带差异字位置
            Self::CandidateDiffHighlight => [Yes, Yes, Todo],
            Self::ExperimentalModels => [Yes, Yes, Yes],
            Self::ZhiyiAutoTier => [Yes, Todo, Todo],
            Self::Clipboard => [Yes, Yes, Todo],
            // 壳要注入读系统剪贴板的 `Source`，目前只有 Windows 接了
            Self::VClipboardArg => [Todo, Yes, Todo],
            // 朗读接的是 Windows 的 SAPI
            Self::Pronounce => [Todo, Yes, Todo],
            Self::NumpadDigit => [Todo, Yes, Todo],
            Self::ShuangpinRawWindow => [Yes, Yes, Yes],
            Self::SingleChars => [Todo, Yes, Todo],
            Self::NextWord => [Yes, Yes, Todo],
            Self::SyllableJump => [Yes, Yes, Todo],
            Self::CompositionEditing => [Yes, Todo, Todo],
            Self::PickChar => [Todo, Yes, Yes],
            Self::TransposeHint => [Todo, Yes, Todo],
            Self::CandidateFontWeight | Self::SeparateFonts => [Yes, Yes, Yes],
            Self::VerticalReverseAbove => [Yes, Yes, Todo],
            // Linux 的前端每帧只收一张位图
            Self::Animations => [Yes, Yes, Todo],
            Self::PairPunctuation => [Yes, Yes, Todo],
        }
    }

    /// 在 `docs/plan/todo.md` 里的叫法。
    #[cfg(test)]
    pub fn label(self) -> &'static str {
        match self {
            Self::AuxCode => "辅码",
            Self::Schemes => "形码与自定义方案",
            Self::AutoPhrase => "五笔自动组词",
            Self::SwitchKeys => "中英文切换键",
            Self::SwitchKeyCombos => "单击 Ctrl 与 Ctrl + Alt + Space 切换",
            Self::SystemCtrlSpace => "系统的 Ctrl + Space",
            Self::DefaultEnglish => "默认英文模式",
            Self::RememberModePerApp => "按应用记住中英模式",
            Self::EnglishPunctuation => "英文标点全半角",
            Self::AutoSpace => "中文与英文、数字之间自动加空格",
            Self::StatusBar => "悬浮状态条",
            Self::MenubarIndicator => "菜单栏中 / 英状态项",
            Self::ModeHintAtCaret => "切换提示跟随光标",
            Self::HorizontalGrid => "横排时 ↑ / ↓ 展开成多行",
            Self::GridPageKeys => "横排时翻页键展开成多行",
            Self::GridPageKeysByRow => "横排矩阵展开后翻页键逐行移动",
            Self::CommitKeys => "上屏键自定义",
            Self::EnterTranslation => "回车优先上屏译词",
            Self::ExtraPageKeys => "额外翻页键",
            Self::HighlightKeys => "高亮移动键",
            Self::ExtraCandidateNavigation => "Emacs 风格候选键",
            Self::TogglePunctuation => "Ctrl + . 切换全半角标点",
            Self::ToggleTraditional => "Ctrl + Shift + F 切换简繁输出",
            Self::EnglishDigitSpace => "数字键选英文词后加空格",
            Self::SystemTextReplacements => "也用系统的文本替换",
            Self::ApiUsage => "云服务用量统计",
            Self::CloudRequestControls => "按需云联想与请求节奏",
            Self::VocabularyTranslation => "生词本整句翻译",
            Self::KeyHint => "双拼键位提示",
            Self::ShowTones => "拼音行显示声调",
            Self::CandidateDiffHighlight => "候选差异字高亮",
            Self::ExperimentalModels => "实验功能（知意、含章·通变）",
            Self::ZhiyiAutoTier => "知意按电源自动切档",
            Self::Clipboard => "青简剪贴板",
            Self::VClipboardArg => "v 模式参数 `cb` 读系统剪贴板",
            Self::NumpadDigit => "小键盘数字",
            Self::ShuangpinRawWindow => "双拼候选窗显示按键",
            Self::TranslatePanel => "打开符号面板的翻译组",
            Self::SymbolPanel => "符号面板快捷键",
            Self::SingleChars => "组句时切换单字模式",
            Self::NextWord => "组句时按词跳",
            Self::SyllableJump => "按音节首字母跳光标",
            Self::CompositionEditing => "删除音节与清空组句",
            Self::CandidateFontWeight => "候选、拼音、译文与序号粗细",
            Self::SeparateFonts => "英文、拼音、译文与序号单独选字体",
            Self::VerticalReverseAbove => "竖排在光标上方时倒着排",
            Self::Animations => "候选窗口动画",
            Self::PairPunctuation => "成对符号自动补全",
            Self::Pronounce => "发音（朗读高亮的候选）",
            Self::PickChar => "以词定字快捷键",
            Self::TransposeHint => "相邻键换位提示",
        }
    }

    /// 这一项建出来的、带 ⓘ 链接的行（页、行名）；不显示时这些行也没有。
    #[cfg(test)]
    pub fn rows(self) -> &'static [(PageId, &'static str)] {
        match self {
            Self::AuxCode => &[
                (PageId::Input, "input.aux_enabled"),
                (PageId::Input, "input.aux_mode"),
                (PageId::Input, "shortcut.aux_code_key"),
                (PageId::Codes, "input.import_code_table"),
            ],
            Self::Schemes => &[(PageId::Input, "input.code")],
            Self::AutoPhrase => &[
                (PageId::Input, "input.auto_phrase"),
                (PageId::Input, "input.auto_phrase_length"),
            ],
            Self::SwitchKeys => &[(PageId::Language, "language.switch_keys")],
            Self::DefaultEnglish => &[(PageId::Language, "language.default_english")],
            Self::RememberModePerApp => &[(PageId::Language, "language.remember_per_app")],
            Self::AutoSpace => &[(PageId::Language, "language.auto_space")],
            Self::MenubarIndicator => &[(PageId::Language, "language.menubar_indicator")],
            Self::ModeHintAtCaret => &[(PageId::Language, "language.mode_hint_at_caret")],
            Self::ExtraPageKeys => &[(PageId::Shortcuts, "shortcuts.extra_page_keys")],
            Self::EnterTranslation => &[(PageId::Shortcuts, "shortcuts.enter_translation")],
            Self::CommitKeys => &[
                (PageId::Shortcuts, "shortcut.commit_candidate"),
                (PageId::Shortcuts, "shortcut.commit_raw"),
            ],
            Self::HighlightKeys => &[(PageId::Shortcuts, "shortcuts.highlight_keys")],
            Self::ExtraCandidateNavigation => {
                &[(PageId::Shortcuts, "shortcuts.extra_candidate_navigation")]
            }
            Self::TogglePunctuation => &[(PageId::Shortcuts, "shortcuts.punctuation_width")],
            Self::ToggleTraditional => &[(PageId::Shortcuts, "shortcuts.traditional")],
            Self::SystemTextReplacements => &[(PageId::Phrases, "phrases.system_replacements")],
            Self::CloudRequestControls => &[
                (PageId::Cloud, "cloud.auto"),
                (PageId::Cloud, "cloud.debounce"),
                (PageId::Cloud, "cloud.min_interval"),
                (PageId::Shortcuts, "shortcut.predict"),
            ],
            Self::VocabularyTranslation => &[(PageId::Cloud, "cloud.vocabulary_translation")],
            Self::TranslatePanel => &[(PageId::Shortcuts, "shortcut.translate_panel")],
            Self::SymbolPanel => &[
                (PageId::Shortcuts, "shortcuts.symbol_panel"),
                (PageId::Shortcuts, "shortcut.symbol_panel"),
            ],
            Self::Pronounce => &[(PageId::Shortcuts, "shortcut.pronounce")],
            Self::PickChar => &[(PageId::Shortcuts, "shortcut.pick_char")],
            Self::TransposeHint => &[
                (PageId::Input, "input.transpose_hint"),
                (PageId::Shortcuts, "shortcuts.accept_transpose_hint"),
            ],
            Self::KeyHint => &[(PageId::Input, "input.key_hint")],
            Self::ShowTones => &[(PageId::Candidates, "candidates.show_tones")],
            Self::CandidateDiffHighlight => &[(PageId::Appearance, "appearance.diff_highlight")],
            Self::NumpadDigit => &[(PageId::Candidates, "candidates.numpad_digit")],
            Self::ShuangpinRawWindow => &[(PageId::Input, "input.raw_window")],
            Self::SingleChars => &[
                (PageId::Shortcuts, "shortcuts.single_chars"),
                (PageId::Shortcuts, "shortcut.single_chars"),
            ],
            Self::NextWord => &[
                (PageId::Shortcuts, "shortcuts.next_word"),
                (PageId::Shortcuts, "shortcut.next_word"),
            ],
            Self::SyllableJump => &[(PageId::Shortcuts, "shortcuts.syllable_jump")],
            Self::CompositionEditing => &[
                (PageId::Shortcuts, "shortcuts.delete_syllable"),
                (PageId::Shortcuts, "shortcut.delete_syllable"),
                (PageId::Shortcuts, "shortcuts.cancel_composition"),
                (PageId::Shortcuts, "shortcut.cancel_composition"),
            ],
            Self::CandidateFontWeight => &[
                (PageId::Appearance, "appearance.candidate_weight"),
                (PageId::Appearance, "appearance.preedit_weight"),
                (PageId::Appearance, "appearance.annotation_weight"),
                (PageId::Appearance, "appearance.index_weight"),
            ],
            Self::SeparateFonts => &[
                (PageId::Appearance, "appearance.candidate_latin_font"),
                (PageId::Appearance, "appearance.preedit_font"),
                (PageId::Appearance, "appearance.annotation_font"),
                (PageId::Appearance, "appearance.annotation_latin_font"),
                (PageId::Appearance, "appearance.index_font"),
            ],
            Self::VerticalReverseAbove => &[(PageId::Appearance, "appearance.reverse_above")],
            Self::Animations => &[(PageId::Appearance, "appearance.animations")],
            Self::VClipboardArg => &[(PageId::Shortcuts, "shortcuts.v_clipboard_cb")],
            Self::PairPunctuation => &[
                (PageId::Language, "language.pair_punctuation"),
                (PageId::Language, "language.english_pair_punctuation"),
            ],
            Self::SwitchKeyCombos
            | Self::SystemCtrlSpace
            | Self::EnglishPunctuation
            | Self::StatusBar
            | Self::HorizontalGrid
            | Self::GridPageKeys
            | Self::GridPageKeysByRow
            | Self::ApiUsage
            | Self::ExperimentalModels
            | Self::ZhiyiAutoTier
            | Self::Clipboard => &[],
            Self::EnglishDigitSpace => &[(PageId::Language, "language.english_digit_space")],
        }
    }
}

/// 某页的某行只在别的平台建出来。
#[cfg(test)]
pub fn elsewhere(page: PageId, row: &str) -> bool {
    Feature::ALL
        .iter()
        .any(|feature| !feature.here() && feature.rows().contains(&(page, row)))
}

#[cfg(test)]
mod tests {
    use super::{Feature, Platform, Status};

    #[test]
    fn auto_phrase_support_follows_shape_schemes() {
        assert_eq!(
            Feature::AutoPhrase.status(Platform::Linux),
            Status::Supported
        );
        for platform in Platform::ALL {
            assert_eq!(
                Feature::AutoPhrase.status(platform),
                Feature::Schemes.status(platform)
            );
        }
    }

    #[test]
    fn linux_supports_schemes_without_enabling_aux_codes_or_key_hints() {
        assert_eq!(Feature::Schemes.status(Platform::Linux), Status::Supported);
        assert_eq!(Feature::AuxCode.status(Platform::Linux), Status::Planned);
        assert_eq!(Feature::KeyHint.status(Platform::Linux), Status::Planned);
    }

    #[test]
    fn pick_char_is_supported_on_windows_and_linux() {
        assert_eq!(Feature::PickChar.status(Platform::MacOs), Status::Planned);
        assert_eq!(
            Feature::PickChar.status(Platform::Windows),
            Status::Supported
        );
        assert_eq!(Feature::PickChar.status(Platform::Linux), Status::Supported);
    }

    #[test]
    fn linux_supports_experimental_models_without_auto_tier() {
        assert_eq!(
            Feature::ExperimentalModels.status(Platform::Linux),
            Status::Supported
        );
        assert_eq!(
            Feature::ZhiyiAutoTier.status(Platform::Linux),
            Status::Planned
        );
    }

    #[test]
    fn transpose_hint_is_supported_on_windows_only_for_now() {
        assert_eq!(
            Feature::TransposeHint.status(Platform::MacOs),
            Status::Planned
        );
        assert_eq!(
            Feature::TransposeHint.status(Platform::Windows),
            Status::Supported
        );
        assert_eq!(
            Feature::TransposeHint.status(Platform::Linux),
            Status::Planned
        );
    }

    /// `docs/plan/todo.md` 里「设置项的平台缺口」下的条目与表里的「待实现」一一对应。
    #[test]
    fn planned_gaps_are_listed_in_todo() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../docs/plan/todo.md");
        let todo = std::fs::read_to_string(path).unwrap();
        let listed: Vec<&str> = todo
            .lines()
            .skip_while(|line| !line.contains("设置项的平台缺口"))
            .skip(1)
            .take_while(|line| line.starts_with("  "))
            .collect();
        let expected: Vec<String> = Feature::ALL
            .iter()
            .filter_map(|feature| {
                let platforms: Vec<&str> = Platform::ALL
                    .iter()
                    .filter(|platform| feature.status(**platform) == Status::Planned)
                    .map(|platform| platform.label())
                    .collect();
                (!platforms.is_empty())
                    .then(|| format!("  - [ ] {}：{}", feature.label(), platforms.join("、")))
            })
            .collect();
        assert_eq!(
            listed, expected,
            "todo.md 的「设置项的平台缺口」要照 support 表的「待实现」逐条列"
        );
    }

    #[test]
    fn mode_policy_requires_shift_only_on_macos() {
        assert!(Platform::MacOs.mode_policy_requires_shift());
        assert!(!Platform::Windows.mode_policy_requires_shift());
        assert!(!Platform::Linux.mode_policy_requires_shift());
    }

    /// 每一项至少一个平台在用，不然该删掉。
    #[test]
    fn every_feature_is_supported_somewhere() {
        for feature in Feature::ALL {
            assert!(
                Platform::ALL
                    .iter()
                    .any(|platform| feature.status(*platform) == Status::Supported),
                "{} 哪个平台都没有",
                feature.label()
            );
        }
    }
}
