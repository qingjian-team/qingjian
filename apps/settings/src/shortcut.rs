//! 录快捷键：哪几项能录、按下的键能不能用（缺修饰键、跟别的撞了），以及各平台给人看的写法。

use bamboo_slip::{KeyCode, KeyPress};
use qingjian_platform::{CommitKey, Config, KeyCombo, Modifiers, QuickSelectKeys};

use crate::i18n::{tr, tr_args};
use crate::support::Feature;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Shortcut {
    Translation,
    TranslationSecond,
    TranslateSelection,
    Predict,
    /// 组句时朗读当前高亮的候选（Windows 用系统语音）。
    Pronounce,
    /// 没在打字时打开符号面板的翻译组。
    TranslatePanel,
    /// 呼出剪贴板面板（全局快捷键）。
    Clipboard,
    /// 辅码触发键（单个符号，不带修饰键）。
    AuxCodeKey,
    /// 双拼直接辅码聚拢键（单个符号，不带修饰键）。
    AuxCodeGatherKey,
    /// 组句时上屏高亮候选的键（空格、回车或一个符号键，可加 Shift）。
    CommitCandidate,
    /// 组句时原样上屏敲的字母的键。
    CommitRaw,
    /// 组句时直接上屏当前页第 2 个候选的符号键。
    SelectSecond,
    /// 组句时直接上屏当前页第 3 个候选的符号键。
    SelectThird,
    /// 组句时切换单字模式（只在组句时拿走）。
    SingleChars,
    /// 组句时按词跳（只在组句时拿走）。
    NextWord,
    /// 组句时以词定字：按一下取高亮候选的第一个字，带 Shift 取最后一个字。
    PickChar,
}

impl Shortcut {
    #[cfg(test)]
    pub const ALL: [Self; 16] = [
        Self::Translation,
        Self::TranslationSecond,
        Self::TranslateSelection,
        Self::Predict,
        Self::Pronounce,
        Self::TranslatePanel,
        Self::Clipboard,
        Self::AuxCodeKey,
        Self::AuxCodeGatherKey,
        Self::CommitCandidate,
        Self::CommitRaw,
        Self::SelectSecond,
        Self::SelectThird,
        Self::SingleChars,
        Self::NextWord,
        Self::PickChar,
    ];

    pub fn title(self) -> &'static str {
        match self {
            Self::Translation => tr("shortcut.translation"),
            Self::TranslationSecond => tr("shortcut.translation_second"),
            Self::TranslateSelection => tr("shortcut.translate_selection"),
            Self::Predict => tr("shortcut.predict"),
            Self::Pronounce => tr("shortcut.pronounce"),
            Self::TranslatePanel => tr("shortcut.translate_panel"),
            Self::Clipboard => tr("shortcut.clipboard"),
            Self::AuxCodeKey => tr("shortcut.aux_code_key"),
            Self::AuxCodeGatherKey => tr("shortcut.aux_code_gather_key"),
            Self::CommitCandidate => tr("shortcut.commit_candidate"),
            Self::CommitRaw => tr("shortcut.commit_raw"),
            Self::SelectSecond => tr("shortcut.select_second"),
            Self::SelectThird => tr("shortcut.select_third"),
            Self::SingleChars => tr("shortcut.single_chars"),
            Self::NextWord => tr("shortcut.next_word"),
            Self::PickChar => tr("shortcuts.pick_char"),
        }
    }

    /// 配置文件里的分节与键。
    pub fn config_key(self) -> (&'static str, &'static str) {
        match self {
            Self::Translation => ("shortcut", "translation"),
            Self::TranslationSecond => ("shortcut", "translation_second"),
            Self::TranslateSelection => ("shortcut", "translate_selection"),
            Self::Predict => ("shortcut", "predict"),
            Self::Pronounce => ("shortcut", "pronounce"),
            Self::TranslatePanel => ("shortcut", "translate_panel"),
            Self::Clipboard => ("shortcut", "clipboard"),
            Self::AuxCodeKey => ("general", "aux_code_key"),
            Self::AuxCodeGatherKey => ("general", "aux_code_gather_key"),
            Self::CommitCandidate => ("shortcut", "commit_candidate"),
            Self::CommitRaw => ("shortcut", "commit_raw"),
            Self::SelectSecond => ("shortcut", "select_second"),
            Self::SelectThird => ("shortcut", "select_third"),
            Self::SingleChars => ("shortcut", "single_chars"),
            Self::NextWord => ("shortcut", "next_word"),
            Self::PickChar => ("shortcut", "pick_char"),
        }
    }

    /// 录制时的提示。
    pub fn prompt(self) -> &'static str {
        match self {
            Self::Translation | Self::TranslationSecond => tr("shortcut.prompt_digit"),
            Self::TranslateSelection
            | Self::Predict
            | Self::Pronounce
            | Self::TranslatePanel
            | Self::Clipboard
            | Self::SingleChars
            | Self::NextWord
            | Self::PickChar => tr("shortcut.prompt_combo"),
            Self::AuxCodeKey | Self::AuxCodeGatherKey | Self::SelectSecond | Self::SelectThird => {
                tr("shortcut.prompt_symbol")
            }
            Self::CommitCandidate | Self::CommitRaw => tr("shortcut.prompt_commit"),
        }
    }

    /// 现在的值，给人看的写法。
    pub fn current(self, config: &Config) -> String {
        let shortcut = &config.shortcut;
        let (first, second) = shortcut.translation_keys();
        match self {
            Self::Translation => digits(first),
            Self::TranslationSecond => digits(second),
            Self::TranslateSelection => combo_label(shortcut.translate_selection),
            Self::Predict => combo_label(shortcut.predict),
            Self::Pronounce => shortcut.pronounce.map_or_else(String::new, combo_label),
            Self::TranslatePanel => combo_label(shortcut.translate_panel),
            Self::Clipboard => combo_label(shortcut.clipboard),
            Self::AuxCodeKey => config.general.aux_code_key().to_string(),
            Self::AuxCodeGatherKey => config.general.aux_code_gather_key().to_string(),
            Self::CommitCandidate => shortcut.commit_candidate.label(),
            Self::CommitRaw => shortcut.commit_raw.label(),
            Self::SelectSecond => shortcut
                .select_second
                .unwrap_or(QuickSelectKeys::SECOND_DEFAULT)
                .to_string(),
            Self::SelectThird => shortcut
                .select_third
                .unwrap_or(QuickSelectKeys::THIRD_DEFAULT)
                .to_string(),
            Self::SingleChars => combo_label(
                shortcut
                    .single_chars
                    .unwrap_or(KeyCombo::SINGLE_CHARS_DEFAULT),
            ),
            Self::NextWord => {
                combo_label(shortcut.next_word.unwrap_or(KeyCombo::NEXT_WORD_DEFAULT))
            }
            // 以词定字缺省关着：没配就显示「未设置」（`shortcut.unset`）
            Self::PickChar => shortcut
                .pick_char
                .map(combo_label)
                .unwrap_or_else(|| tr("shortcuts.unset").to_owned()),
        }
    }

    /// 录下的全局快捷键被别的程序占着。与现在的相同时不算：多半是剪贴板自己占着。
    pub fn taken(self, value: &str, config: &Config) -> bool {
        #[cfg(windows)]
        if self == Self::Clipboard
            && let Ok(combo) = value.parse::<KeyCombo>()
            && combo != config.shortcut.clipboard
        {
            return !crate::system::hotkey::combo_available(combo);
        }
        #[cfg(not(windows))]
        let _ = (value, config);
        false
    }

    /// 组合键那几项现在的值；不用组合键的项取不到。发音可以关掉，所以这里也是 `Option`。
    fn combo(self, config: &Config) -> Option<KeyCombo> {
        match self {
            Self::TranslateSelection => Some(config.shortcut.translate_selection),
            Self::Predict => Some(config.shortcut.predict),
            Self::Pronounce => config.shortcut.pronounce,
            Self::TranslatePanel => Some(config.shortcut.translate_panel),
            Self::Clipboard => Some(config.shortcut.clipboard),
            Self::SingleChars => Some(
                config
                    .shortcut
                    .single_chars
                    .unwrap_or(KeyCombo::SINGLE_CHARS_DEFAULT),
            ),
            Self::NextWord => Some(
                config
                    .shortcut
                    .next_word
                    .unwrap_or(KeyCombo::NEXT_WORD_DEFAULT),
            ),
            Self::PickChar => config.shortcut.pick_char,
            _ => None,
        }
    }

    /// 两个上屏键现在的值；别的项是 `None`。
    fn commit_key(self, config: &Config) -> Option<CommitKey> {
        match self {
            Self::CommitCandidate => Some(config.shortcut.commit_candidate),
            Self::CommitRaw => Some(config.shortcut.commit_raw),
            _ => None,
        }
    }

    /// 按下的键能用就给出要写进配置的值，不能用给出原因（录制接着等）。
    pub fn accept(self, press: &KeyPress, config: &Config) -> Result<String, String> {
        let modifiers = modifiers(press);
        match self {
            Self::AuxCodeKey | Self::AuxCodeGatherKey => {
                let key = match &press.key {
                    KeyCode::Character(text) if modifiers.is_empty() => single(text),
                    _ => None,
                }
                .ok_or(tr("shortcut.need_symbol"))?;
                if !qingjian_core::is_valid_aux_code_key(key, config.general.page_keys()) {
                    return Err(tr_args("shortcut.bad_trigger", &[("key", &key)]));
                }
                if let Some(other) = [Self::CommitCandidate, Self::CommitRaw]
                    .into_iter()
                    .find(|other| other.commit_key(config) == Some(CommitKey::Symbol(key)))
                {
                    return Err(tr_args("shortcut.clash", &[("other", &other.title())]));
                }
                if let Some(other) = [
                    (Self::SelectSecond, config.shortcut.select_second),
                    (Self::SelectThird, config.shortcut.select_third),
                ]
                .into_iter()
                .find_map(|(other, bound)| (bound == Some(key)).then_some(other))
                {
                    return Err(tr_args("shortcut.clash", &[("other", &other.title())]));
                }
                Ok(key.to_string())
            }
            Self::SelectSecond | Self::SelectThird => {
                if modifiers.control || modifiers.option || modifiers.command {
                    return Err(tr("shortcut.need_symbol").to_owned());
                }
                let key = match &press.key {
                    KeyCode::Character(text) => {
                        single(text).filter(|symbol| QuickSelectKeys::is_valid_key(*symbol))
                    }
                    _ => None,
                }
                .ok_or(tr("shortcut.need_symbol"))?;
                let (previous, next) = config.general.page_keys();
                if key == previous
                    || key == next
                    || config.shortcut.extra_page_keys.step(key).is_some()
                {
                    return Err(tr_args("shortcut.is_page_key", &[("key", &key)]));
                }
                if config.aux_code.enabled {
                    let active_aux_key = match config.general.aux_code_mode() {
                        qingjian_core::AuxCodeMode::Trigger => config.general.aux_code_key(),
                        qingjian_core::AuxCodeMode::Direct => config.general.aux_code_gather_key(),
                    };
                    if key == active_aux_key {
                        return Err(tr_args("shortcut.is_aux_key", &[("key", &key)]));
                    }
                }
                if let Some(other) = [Self::CommitCandidate, Self::CommitRaw]
                    .into_iter()
                    .find(|other| other.commit_key(config) == Some(CommitKey::Symbol(key)))
                {
                    return Err(tr_args("shortcut.clash", &[("other", &other.title())]));
                }
                let (other, other_key) = if self == Self::SelectSecond {
                    (Self::SelectThird, config.shortcut.select_third)
                } else {
                    (Self::SelectSecond, config.shortcut.select_second)
                };
                if other_key == Some(key) {
                    return Err(tr_args("shortcut.clash", &[("other", &other.title())]));
                }
                Ok(key.to_string())
            }
            Self::CommitCandidate | Self::CommitRaw => {
                if modifiers.control || modifiers.option || modifiers.command {
                    return Err(tr("shortcut.shift_only").to_owned());
                }
                let key = match &press.key {
                    KeyCode::Space => CommitKey::Space {
                        shift: modifiers.shift,
                    },
                    KeyCode::Enter => CommitKey::Enter {
                        shift: modifiers.shift,
                    },
                    KeyCode::Character(text) => single(text)
                        .and_then(|symbol| symbol.to_string().parse().ok())
                        .ok_or(tr("shortcut.letters_reserved"))?,
                    _ => return Err(tr("shortcut.need_commit_key").to_owned()),
                };
                if let CommitKey::Symbol(symbol) = key {
                    let (previous, next) = config.general.page_keys();
                    if symbol == previous
                        || symbol == next
                        || config.shortcut.extra_page_keys.step(symbol).is_some()
                    {
                        return Err(tr_args("shortcut.is_page_key", &[("key", &symbol)]));
                    }
                    let active_aux_key = match config.general.aux_code_mode() {
                        qingjian_core::AuxCodeMode::Trigger => config.general.aux_code_key(),
                        qingjian_core::AuxCodeMode::Direct => config.general.aux_code_gather_key(),
                    };
                    if symbol == active_aux_key {
                        return Err(tr_args("shortcut.is_aux_key", &[("key", &symbol)]));
                    }
                    if let Some(other) = [
                        (Self::SelectSecond, config.shortcut.select_second),
                        (Self::SelectThird, config.shortcut.select_third),
                    ]
                    .into_iter()
                    .find_map(|(other, bound)| (bound == Some(symbol)).then_some(other))
                    {
                        return Err(tr_args("shortcut.clash", &[("other", &other.title())]));
                    }
                }
                let other = if self == Self::CommitCandidate {
                    Self::CommitRaw
                } else {
                    Self::CommitCandidate
                };
                if other.commit_key(config) == Some(key) {
                    return Err(tr_args("shortcut.clash", &[("other", &other.title())]));
                }
                Ok(key.key_string())
            }
            Self::Clipboard => {
                let key = match &press.key {
                    KeyCode::Character(text) => {
                        single(text).filter(|key| key.is_ascii_alphanumeric() || *key == '.')
                    }
                    _ => None,
                }
                .ok_or(tr("shortcut.need_combo"))?;
                // 全局生效：只按一个修饰键的组合（Ctrl + V 这类）一占，所有程序里都用不了了
                let held = [
                    modifiers.control,
                    modifiers.shift,
                    modifiers.option,
                    modifiers.command,
                ];
                if held.iter().filter(|on| **on).count() < 2 {
                    return Err(tr("shortcut.need_two_modifiers").to_owned());
                }
                let combo = KeyCombo {
                    modifiers,
                    key: key.to_ascii_lowercase(),
                };
                for other in [
                    Self::TranslateSelection,
                    Self::Predict,
                    Self::Pronounce,
                    Self::TranslatePanel,
                ] {
                    if other.combo(config) == Some(combo) {
                        return Err(tr_args("shortcut.clash", &[("other", &other.title())]));
                    }
                }
                Ok(combo.key_string())
            }
            Self::SingleChars | Self::NextWord | Self::PickChar => {
                let key = match &press.key {
                    KeyCode::Character(text) => {
                        single(text).filter(|key| key.is_ascii_alphanumeric())
                    }
                    _ => None,
                }
                .ok_or(tr("shortcut.need_combo"))?;
                if modifiers.is_empty() {
                    return Err(tr("shortcut.need_modifier").to_owned());
                }
                let combo = KeyCombo {
                    modifiers,
                    key: key.to_ascii_lowercase(),
                };
                for other in [
                    Self::TranslateSelection,
                    Self::Predict,
                    Self::Pronounce,
                    Self::TranslatePanel,
                    Self::Clipboard,
                ] {
                    if other.combo(config) == Some(combo) {
                        return Err(tr_args("shortcut.clash", &[("other", &other.title())]));
                    }
                }
                // 这几项都只在组句时拿走，彼此不能是同一个键
                for other in [Self::SingleChars, Self::NextWord, Self::PickChar] {
                    if other != self && other.combo(config) == Some(combo) {
                        return Err(tr_args("shortcut.clash", &[("other", &other.title())]));
                    }
                }
                // 以词定字不能与翻页键撞（缺省是 `[` `]`，用户换了哪组就避开哪组）
                if self == Self::PickChar {
                    let (previous, next) = config.general.page_keys();
                    let extra: Vec<char> = qingjian_platform::PAGE_KEY_OPTIONS
                        .iter()
                        .filter(|pair| config.shortcut.extra_page_keys.contains(pair))
                        .flat_map(|pair| pair.chars())
                        .collect();
                    if key == previous || key == next || extra.contains(&key) {
                        return Err(tr_args(
                            "shortcut.is_page_key",
                            &[("key", &key.to_string())],
                        ));
                    }
                }
                // 组句中「译词修饰键 + 数字」上屏译词
                let (first, second) = config.shortcut.translation_keys();
                if key.is_ascii_digit() && (modifiers == first || modifiers == second) {
                    let other = if modifiers == first {
                        Self::Translation
                    } else {
                        Self::TranslationSecond
                    };
                    return Err(tr_args("shortcut.clash", &[("other", &other.title())]));
                }
                Ok(combo.key_string())
            }
            Self::TranslateSelection | Self::Predict | Self::Pronounce | Self::TranslatePanel => {
                let key = match &press.key {
                    KeyCode::Character(text) => single(text).filter(|key| {
                        key.is_ascii_alphanumeric() || (self == Self::Predict && *key == '.')
                    }),
                    _ => None,
                }
                .ok_or(tr("shortcut.need_combo"))?;
                if modifiers.is_empty() {
                    return Err(tr("shortcut.need_modifier").to_owned());
                }
                let combo = KeyCombo {
                    modifiers,
                    key: key.to_ascii_lowercase(),
                };
                if Feature::Clipboard.here() && config.shortcut.clipboard == combo {
                    let other = Self::Clipboard.title();
                    return Err(tr_args("shortcut.clash", &[("other", &other)]));
                }
                if let Some(other) = [
                    Self::TranslateSelection,
                    Self::Predict,
                    Self::Pronounce,
                    Self::TranslatePanel,
                    Self::SingleChars,
                    Self::NextWord,
                ]
                .into_iter()
                .find(|other| *other != self && other.combo(config) == Some(combo))
                {
                    return Err(tr_args("shortcut.clash", &[("other", &other.title())]));
                }
                Ok(combo.key_string())
            }
            Self::Translation | Self::TranslationSecond => {
                if modifiers.is_empty() {
                    return Err(tr("shortcut.hold_modifier").to_owned());
                }
                let (first, second) = config.shortcut.translation_keys();
                let others = [
                    (Self::Translation, first),
                    (Self::TranslationSecond, second),
                ];
                if let Some((other, _)) = others
                    .iter()
                    .find(|(other, keys)| *other != self && *keys == modifiers)
                {
                    return Err(tr_args("shortcut.clash", &[("other", &other.title())]));
                }
                Ok(modifiers.key())
            }
        }
    }
}

fn single(text: &str) -> Option<char> {
    let mut chars = text.chars();
    match (chars.next(), chars.next()) {
        (Some(c), None) => Some(c),
        _ => None,
    }
}

/// 按键上按住的修饰键，换成配置的写法（Windows 上 command 记的是 Win 键）。
fn modifiers(press: &KeyPress) -> Modifiers {
    Modifiers {
        option: press.modifiers.alt,
        shift: press.modifiers.shift,
        control: press.modifiers.control,
        command: press.modifiers.logo,
    }
}

/// 修饰键的写法：macOS 用符号 ⌃⇧⌥⌘，其他平台写键名。
fn modifiers_label(modifiers: Modifiers) -> String {
    if cfg!(target_os = "macos") {
        return modifiers.label();
    }
    let mut names = Vec::new();
    if modifiers.control {
        names.push("Ctrl");
    }
    if modifiers.shift {
        names.push("Shift");
    }
    if modifiers.option {
        names.push("Alt");
    }
    if modifiers.command {
        names.push("Win");
    }
    names.join(" + ")
}

/// 修饰键配候选序号。
fn digits(modifiers: Modifiers) -> String {
    tr_args(
        "shortcut.digits",
        &[("modifiers", &modifiers_label(modifiers))],
    )
}

fn combo_label(combo: KeyCombo) -> String {
    let key = combo.key.to_ascii_uppercase();
    if cfg!(target_os = "macos") {
        format!("{}{key}", modifiers_label(combo.modifiers))
    } else {
        format!("{} + {key}", modifiers_label(combo.modifiers))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bamboo_slip::Modifiers as Held;

    fn press(key: &str, held: Held) -> KeyPress {
        KeyPress::new(KeyCode::Character(key.to_owned()), held)
    }

    fn alt() -> Held {
        Held {
            alt: true,
            ..Held::default()
        }
    }

    #[test]
    fn modifier_sets_must_be_held_and_distinct() {
        let config = Config::default();
        let (first, _) = config.shortcut.translation_keys();
        assert!(
            Shortcut::Translation
                .accept(&press("1", Held::default()), &config)
                .is_err()
        );
        // 第二组译词键不能跟第一组一样
        let same = Held {
            alt: first.option,
            shift: first.shift,
            control: first.control,
            logo: first.command,
            ..Held::default()
        };
        bamboo_slip_i18n::pin_locale("zh-Hans");
        let clash = Shortcut::TranslationSecond.accept(&press("1", same), &config);
        assert_eq!(clash, Err("跟「上屏第一个译词」重复了".to_owned()));
        // 自己跟自己不算撞
        assert_eq!(
            Shortcut::Translation.accept(&press("1", same), &config),
            Ok(first.key())
        );
    }

    #[test]
    fn translate_selection_needs_a_letter_and_aux_key_a_symbol() {
        let config = Config::default();
        assert_eq!(
            Shortcut::TranslateSelection.accept(&press("T", alt()), &config),
            Ok("option+t".to_owned())
        );
        assert!(
            Shortcut::TranslateSelection
                .accept(&press("t", Held::default()), &config)
                .is_err()
        );
        assert_eq!(
            Shortcut::AuxCodeKey.accept(&press("/", Held::default()), &config),
            Ok("/".to_owned())
        );
        assert!(
            Shortcut::AuxCodeKey
                .accept(&press("a", Held::default()), &config)
                .is_err()
        );
        assert!(
            Shortcut::AuxCodeKey
                .accept(&press("[", Held::default()), &config)
                .is_err()
        );
        assert!(
            Shortcut::AuxCodeKey
                .accept(&press(";", alt()), &config)
                .is_err()
        );
    }

    #[test]
    fn commit_keys_take_space_enter_or_symbols_and_must_not_clash() {
        bamboo_slip_i18n::pin_locale("zh-Hans");
        let config = Config::default();
        let shift = Held {
            shift: true,
            ..Held::default()
        };
        let enter = |held| KeyPress::new(KeyCode::Enter, held);
        assert_eq!(
            Shortcut::CommitRaw.accept(&enter(shift), &config),
            Ok("shift+enter".to_owned())
        );
        // 回车已经是「上屏敲的字母」，先得把它挪走
        assert_eq!(
            Shortcut::CommitCandidate.accept(&enter(Held::default()), &config),
            Err("跟「上屏敲的字母」重复了".to_owned())
        );
        assert_eq!(
            Shortcut::CommitCandidate.accept(&press(";", Held::default()), &config),
            Err("「;」已经是辅码触发键".to_owned())
        );
        assert_eq!(
            Shortcut::CommitCandidate.accept(&press("/", Held::default()), &config),
            Ok("/".to_owned())
        );
        for bad in [
            press("a", Held::default()),
            press("1", Held::default()),
            press("[", Held::default()),
            KeyPress::new(KeyCode::Tab, Held::default()),
            KeyPress::new(KeyCode::Space, alt()),
        ] {
            assert!(
                Shortcut::CommitCandidate.accept(&bad, &config).is_err(),
                "{bad:?}"
            );
        }
        let mut moved = Config::default();
        moved.shortcut.commit_candidate = CommitKey::Symbol('/');
        assert!(
            Shortcut::AuxCodeKey
                .accept(&press("/", Held::default()), &moved)
                .is_err()
        );
    }

    #[test]
    fn pronounce_recorder_takes_modified_letters() {
        let config = Config::default();
        let ctrl_alt = Held {
            control: true,
            alt: true,
            ..Held::default()
        };
        assert_eq!(
            Shortcut::Pronounce.accept(&press("p", ctrl_alt), &config),
            Ok("control+option+p".to_owned())
        );
        // 缺省预测键是 Ctrl+Alt+J，不能重
        assert!(
            Shortcut::Pronounce
                .accept(&press("j", ctrl_alt), &config)
                .is_err()
        );
    }

    #[test]
    fn clipboard_hotkey_needs_two_modifiers_and_must_not_clash() {
        bamboo_slip_i18n::pin_locale("zh-Hans");
        let config = Config::default();
        let ctrl_alt = Held {
            control: true,
            alt: true,
            ..Held::default()
        };
        assert_eq!(
            Shortcut::Clipboard.accept(&press("K", ctrl_alt), &config),
            Ok("control+option+k".to_owned())
        );
        for held in [
            Held::default(),
            Held {
                control: true,
                ..Held::default()
            },
            Held {
                shift: true,
                ..Held::default()
            },
        ] {
            assert!(
                Shortcut::Clipboard
                    .accept(&press("v", held), &config)
                    .is_err()
            );
        }
        assert_eq!(
            Shortcut::Clipboard.accept(&press("j", ctrl_alt), &config),
            Err(format!("跟「{}」重复了", Shortcut::Predict.title()))
        );
    }

    #[test]
    fn prediction_recorder_accepts_modified_letters_and_period() {
        let config = Config::default();
        assert_eq!(Shortcut::Predict.config_key(), ("shortcut", "predict"));
        assert_eq!(
            Shortcut::Predict.accept(&press("J", alt()), &config),
            Ok("option+j".to_owned())
        );
        assert_eq!(
            Shortcut::Predict.accept(&press(".", alt()), &config),
            Ok("option+.".to_owned())
        );
        assert!(
            Shortcut::Predict
                .accept(&press("j", Held::default()), &config)
                .is_err()
        );
    }

    #[test]
    fn quick_select_recorders_accept_symbols_and_check_conflicts() {
        bamboo_slip_i18n::pin_locale("zh-Hans");
        let mut config = Config::default();
        // 辅码关着时 `;` 可直接录成选第 2 候选，`'` 可录成选第 3 候选
        assert_eq!(
            Shortcut::SelectSecond.accept(&press(";", Held::default()), &config),
            Ok(";".to_owned())
        );
        assert_eq!(
            Shortcut::SelectThird.accept(&press("'", Held::default()), &config),
            Ok("'".to_owned())
        );
        // 辅码开着时不能与激活的辅码键撞
        config.aux_code.enabled = true;
        assert!(
            Shortcut::SelectSecond
                .accept(&press(";", Held::default()), &config)
                .is_err()
        );
        assert_eq!(
            Shortcut::SelectSecond.accept(&press(",", Held::default()), &config),
            Ok(",".to_owned())
        );
        // 不能与彼此、翻页键、字母数字或带 Ctrl 组合撞
        config.aux_code.enabled = false;
        config.shortcut.select_second = Some(';');
        assert!(
            Shortcut::SelectThird
                .accept(&press(";", Held::default()), &config)
                .is_err()
        );
        for bad in [
            press("a", Held::default()),
            press("2", Held::default()),
            press("[", Held::default()),
            press(";", alt()),
        ] {
            assert!(
                Shortcut::SelectSecond.accept(&bad, &config).is_err(),
                "{bad:?}"
            );
        }
    }
}
