use crate::{
    CommitKey, CommitKeySet, CommitKeys, HighlightKeys, KeyCombo, Modifiers, QuickSelectKeys,
    ShortcutConfig, SwitchKeys,
};

#[test]
fn symbol_panel_defaults_on_windows_and_respects_existing_bindings() {
    let mut keys: ShortcutConfig = toml::from_str("").unwrap();
    let default = "ctrl+shift+z".parse::<KeyCombo>().unwrap();
    assert_eq!(keys.symbol_panel_key(), cfg!(windows).then_some(default));
    keys.symbol_panel = Some(default);
    keys.pronounce = Some(default);
    assert_eq!(keys.symbol_panel_key(), None);
    keys.pronounce = None;
    keys.symbol_panel = Some(keys.translate_panel);
    assert_eq!(keys.symbol_panel_key(), None);
    for text in ["", "shift+z", "win+.", "ctrl+alt+g"] {
        let source = format!("symbol_panel = {text:?}");
        let keys: ShortcutConfig = toml::from_str(&source).unwrap();
        let saved: ShortcutConfig = toml::from_str(&toml::to_string(&keys).unwrap()).unwrap();
        assert_eq!(saved.symbol_panel, keys.symbol_panel);
        assert_eq!(saved.symbol_panel_key().is_some(), text == "ctrl+alt+g");
    }
    assert!(toml::from_str::<ShortcutConfig>("symbol_panel = 'z'").is_err());
}

#[test]
fn symbol_panel_yields_only_to_an_effective_transpose_hint_key() {
    let mut keys = ShortcutConfig {
        symbol_panel: Some(KeyCombo::SYMBOL_PANEL_DEFAULT),
        ..ShortcutConfig::default()
    };
    assert_eq!(
        keys.symbol_panel_key(),
        Some(KeyCombo::SYMBOL_PANEL_DEFAULT)
    );
    assert_eq!(
        keys.accept_transpose_hint_key(),
        Some(KeyCombo::TRANSPOSE_HINT_DEFAULT)
    );

    // 升级前把换位提示改成了面板的缺省键；手改成同一组自定义键时也只保留换位提示。
    for combo in [
        KeyCombo::SYMBOL_PANEL_DEFAULT,
        KeyCombo::TRANSPOSE_HINT_DEFAULT,
        "ctrl+shift+k".parse().unwrap(),
    ] {
        keys.symbol_panel = Some(combo);
        keys.accept_transpose_hint = Some(combo);
        assert_eq!(keys.accept_transpose_hint_key(), Some(combo));
        assert_eq!(keys.symbol_panel_key(), None);
        keys.accept_transpose_hint = None;
        assert_eq!(keys.symbol_panel_key(), Some(combo));
    }

    // 带 Alt 的组合不能采用换位提示，不应因此占住空闲键。
    let alt: KeyCombo = "ctrl+alt+g".parse().unwrap();
    keys.symbol_panel = Some(alt);
    keys.accept_transpose_hint = Some(alt);
    assert_eq!(keys.accept_transpose_hint_key(), None);
    assert_eq!(keys.symbol_panel_key(), Some(alt));
}

#[test]
fn enter_translation_defaults_off_and_round_trips() {
    let old: ShortcutConfig = toml::from_str("expression = 'i'").unwrap();
    assert!(!old.enter_translation);
    for enabled in [false, true] {
        let config: ShortcutConfig =
            toml::from_str(&format!("enter_translation = {enabled}")).unwrap();
        let restored: ShortcutConfig = toml::from_str(&toml::to_string(&config).unwrap()).unwrap();
        assert_eq!(restored.enter_translation, enabled);
        assert_eq!(restored.commit_raw, old.commit_raw);
        assert_eq!(restored.commit_candidate, old.commit_candidate);
    }
    assert!(toml::from_str::<ShortcutConfig>("enter_translation = 'yes'").is_err());
}

#[test]
fn optional_punctuation_and_extra_page_keys_round_trip() {
    let default: ShortcutConfig = toml::from_str("").unwrap();
    assert_eq!(default.toggle_punctuation, None);
    assert_eq!(default.extra_page_keys.step('.'), None);
    let config: ShortcutConfig =
        toml::from_str("toggle_punctuation = 'ctrl+.'\nextra_page_keys = ['[]', ',.', '-=']")
            .unwrap();
    assert_eq!(config.toggle_punctuation.unwrap().key, '.');
    for key in ['[', ',', '-'] {
        assert_eq!(config.extra_page_keys.step(key), Some(-1));
    }
    for key in [']', '.', '='] {
        assert_eq!(config.extra_page_keys.step(key), Some(1));
    }
    let round_trip: ShortcutConfig = toml::from_str(&toml::to_string(&config).unwrap()).unwrap();
    assert_eq!(round_trip, config);
    assert_eq!(
        toml::from_str::<ShortcutConfig>("toggle_punctuation = ''")
            .unwrap()
            .toggle_punctuation,
        None
    );
    assert!(toml::from_str::<ShortcutConfig>("extra_page_keys = ['ab']").is_err());
    assert!(toml::from_str::<ShortcutConfig>("toggle_punctuation = 'ctrl+unknown'").is_err());
}

#[test]
fn traditional_shortcut_roundtrips_and_can_be_disabled() {
    let default: ShortcutConfig = toml::from_str("").unwrap();
    assert_eq!(default.toggle_traditional, None);
    for text in ["", "ctrl+shift+f", "ctrl+alt+g"] {
        let source = format!("toggle_traditional = {text:?}");
        let config: ShortcutConfig = toml::from_str(&source).unwrap();
        let restored: ShortcutConfig = toml::from_str(&toml::to_string(&config).unwrap()).unwrap();
        assert_eq!(restored.toggle_traditional, config.toggle_traditional);
        assert_eq!(config.toggle_traditional.is_none(), text.is_empty());
    }
    assert!(toml::from_str::<ShortcutConfig>("toggle_traditional = \"f\"").is_err());
}

#[test]
fn single_chars_shortcut_defaults_on_and_can_be_disabled() {
    let default: ShortcutConfig = toml::from_str("").unwrap();
    assert_eq!(default.single_chars, Some(KeyCombo::SINGLE_CHARS_DEFAULT));
    for text in ["", "ctrl+d", "ctrl+shift+d"] {
        let config: ShortcutConfig = toml::from_str(&format!("single_chars = {text:?}")).unwrap();
        let restored: ShortcutConfig = toml::from_str(&toml::to_string(&config).unwrap()).unwrap();
        assert_eq!(restored.single_chars, config.single_chars);
        assert_eq!(config.single_chars.is_none(), text.is_empty());
    }
}

#[test]
fn next_word_shortcut_defaults_to_ctrl_v_and_can_be_disabled() {
    let default: ShortcutConfig = toml::from_str("").unwrap();
    assert_eq!(default.next_word, Some(KeyCombo::NEXT_WORD_DEFAULT));
    assert!(default.syllable_jump);
    for text in ["", "ctrl+v", "ctrl+shift+j"] {
        let config: ShortcutConfig = toml::from_str(&format!("next_word = {text:?}")).unwrap();
        let restored: ShortcutConfig = toml::from_str(&toml::to_string(&config).unwrap()).unwrap();
        assert_eq!(restored.next_word, config.next_word);
        assert_eq!(config.next_word.is_none(), text.is_empty());
    }
    let off: ShortcutConfig = toml::from_str("syllable_jump = false").unwrap();
    assert!(!off.syllable_jump);
    let restored: ShortcutConfig = toml::from_str(&toml::to_string(&off).unwrap()).unwrap();
    assert!(!restored.syllable_jump);
}

#[test]
fn transpose_hint_shortcut_defaults_to_ctrl_shift_j_and_can_be_disabled() {
    let default: ShortcutConfig = toml::from_str("").unwrap();
    assert_eq!(
        default.accept_transpose_hint,
        Some(KeyCombo::TRANSPOSE_HINT_DEFAULT)
    );
    for text in ["", "ctrl+shift+j", "ctrl+shift+k", "ctrl+."] {
        let config: ShortcutConfig =
            toml::from_str(&format!("accept_transpose_hint = {text:?}")).unwrap();
        let restored: ShortcutConfig = toml::from_str(&toml::to_string(&config).unwrap()).unwrap();
        assert_eq!(restored.accept_transpose_hint, config.accept_transpose_hint);
        assert_eq!(config.accept_transpose_hint.is_none(), text.is_empty());
    }
}

#[test]
fn old_files_without_modifier_keys_still_parse_and_get_defaults() {
    // 缺省值分平台（Windows 用 Ctrl 系、其余用 Option 系），断言跟着平台的 Default 走
    let default = ShortcutConfig::default();
    let parsed: ShortcutConfig = toml::from_str("expression = \"i\"\n").unwrap();
    assert_eq!(parsed.mode.expression, 'i');
    assert_eq!(parsed.switch_mode, SwitchKeys::default());
    assert_eq!(
        parsed.translation_keys(),
        (default.translation, default.translation_second)
    );
    let same: ShortcutConfig =
        toml::from_str("translation = \"option\"\ntranslation_second = \"option\"\n").unwrap();
    assert_eq!(
        same.translation_keys(),
        (default.translation, default.translation_second)
    );
    let swapped: ShortcutConfig =
        toml::from_str("translation = \"control+option\"\ntranslation_second = \"option\"\n")
            .unwrap();
    assert_eq!(swapped.translation_keys().1, Modifiers::OPTION);
}

#[test]
fn switch_mode_parses_and_falls_back_to_the_platform_default() {
    let parsed: ShortcutConfig = toml::from_str("switch_mode = [\"ctrl\"]\n").unwrap();
    assert!(parsed.switch_mode.control && !parsed.switch_mode.shift);
    let off: ShortcutConfig = toml::from_str("switch_mode = \"none\"\n").unwrap();
    assert_eq!(off.switch_mode, crate::SwitchKeys::NONE);
    let missing: ShortcutConfig = toml::from_str("").unwrap();
    assert_eq!(missing.switch_mode, SwitchKeys::default());
}

#[test]
fn extra_candidate_navigation_defaults_and_round_trips() {
    let old: ShortcutConfig = toml::from_str("expression = 'i'").unwrap();
    assert!(!old.extra_candidate_navigation);
    for enabled in [false, true] {
        let config: ShortcutConfig =
            toml::from_str(&format!("extra_candidate_navigation = {enabled}")).unwrap();
        assert_eq!(config.extra_candidate_navigation, enabled);
        let restored: ShortcutConfig = toml::from_str(&toml::to_string(&config).unwrap()).unwrap();
        assert_eq!(restored.extra_candidate_navigation, enabled);
    }
    assert!(toml::from_str::<ShortcutConfig>("extra_candidate_navigation = 'yes'").is_err());
}

#[test]
fn highlight_keys_parses_and_defaults_to_updown() {
    let parsed: ShortcutConfig = toml::from_str("highlight_keys = \"leftright\"\n").unwrap();
    assert_eq!(parsed.highlight_keys, HighlightKeys::LeftRight);
    // 老配置没有这一项，行为保持以前：↑ / ↓ 移高亮
    let missing: ShortcutConfig = toml::from_str("").unwrap();
    assert_eq!(missing.highlight_keys, HighlightKeys::UpDown);
}

#[test]
fn quick_select_keys_default_off_round_trip_and_reject_conflicts() {
    let default: ShortcutConfig = toml::from_str("").unwrap();
    assert_eq!(default.select_second, None);
    assert_eq!(default.select_third, None);
    assert_eq!(default.quick_select_keys(), QuickSelectKeys::default());

    let config: ShortcutConfig =
        toml::from_str("select_second = \";\"\nselect_third = \"'\"\n").unwrap();
    let keys = config.quick_select_keys();
    assert_eq!(keys.slot(';'), Some(2));
    assert_eq!(keys.slot('\''), Some(3));
    assert_eq!(keys.offset(';'), Some(1));
    assert_eq!(keys.offset('\''), Some(2));
    assert_eq!(keys.slot(','), None);
    let restored: ShortcutConfig = toml::from_str(&toml::to_string(&config).unwrap()).unwrap();
    assert_eq!(restored.select_second, Some(';'));
    assert_eq!(restored.select_third, Some('\''));

    let clash: ShortcutConfig =
        toml::from_str("select_second = \";\"\nselect_third = \";\"\n").unwrap();
    assert_eq!(clash.quick_select_keys(), QuickSelectKeys::default());

    for bad in [
        "select_second = \"a\"",
        "select_second = \"2\"",
        "select_third = \";'\"",
        "separator = \"a\"",
        "separator = \"''\"",
    ] {
        assert!(toml::from_str::<ShortcutConfig>(bad).is_err(), "{bad}");
    }
}

#[test]
fn separator_key_defaults_to_apostrophe_and_supports_custom_or_off() {
    let default: ShortcutConfig = toml::from_str("").unwrap();
    assert_eq!(default.separator, Some(ShortcutConfig::SEPARATOR_DEFAULT));
    assert_eq!(default.separator_key(), Some('\''));

    let custom: ShortcutConfig = toml::from_str("separator = \"\\\\\"\n").unwrap();
    assert_eq!(custom.separator_key(), Some('\\'));
    let restored: ShortcutConfig = toml::from_str(&toml::to_string(&custom).unwrap()).unwrap();
    assert_eq!(restored.separator_key(), Some('\\'));

    let off: ShortcutConfig = toml::from_str("separator = \"\"\n").unwrap();
    assert_eq!(off.separator_key(), None);
    let restored_off: ShortcutConfig = toml::from_str(&toml::to_string(&off).unwrap()).unwrap();
    assert_eq!(restored_off.separator_key(), None);
}

#[test]
fn commit_keys_support_single_and_multiple_values_with_conflict_checks() {
    let multi: ShortcutConfig = toml::from_str(
        "commit_candidate = [\"space\", \"enter\", \"space\"]\ncommit_raw = \"shift+enter\"\n",
    )
    .unwrap();
    assert_eq!(
        multi.commit_candidate,
        CommitKeySet::from_keys([CommitKey::SPACE, CommitKey::ENTER])
    );
    assert_eq!(
        multi.commit_raw,
        CommitKeySet::single(CommitKey::Enter { shift: true })
    );
    let serialized = toml::to_string(&multi).unwrap();
    assert!(
        serialized.contains("commit_candidate = [\n")
            || serialized.contains("commit_candidate = [\"space\", \"enter\"]")
    );
    assert!(serialized.contains("commit_raw = \"shift+enter\""));
    let restored: ShortcutConfig = toml::from_str(&serialized).unwrap();
    assert_eq!(restored.commit_candidate, multi.commit_candidate);
    assert_eq!(restored.commit_raw, multi.commit_raw);

    // 两组有交集时整体退回缺省
    let overlap: ShortcutConfig =
        toml::from_str("commit_candidate = [\"space\", \"enter\"]\ncommit_raw = \"enter\"\n")
            .unwrap();
    assert_eq!(overlap.commit_keys(), CommitKeys::default());

    // 与翻页键、额外翻页键或生效的辅码触发键冲突时退回缺省
    let page_clash: ShortcutConfig =
        toml::from_str("commit_candidate = [\"space\", \"[\"]\ncommit_raw = \"enter\"\n").unwrap();
    assert_eq!(
        page_clash.commit_keys_for(('[', ']'), None),
        CommitKeys::default()
    );
    assert_eq!(
        page_clash.commit_keys_for((',', '.'), None).candidate,
        CommitKeySet::from_keys([CommitKey::SPACE, CommitKey::Symbol('[')])
    );

    let aux_clash: ShortcutConfig =
        toml::from_str("commit_candidate = [\"space\", \";\"]\ncommit_raw = \"enter\"\n").unwrap();
    assert_eq!(
        aux_clash.commit_keys_for(('[', ']'), Some(';')),
        CommitKeys::default()
    );
    assert_eq!(
        aux_clash.commit_keys_for(('[', ']'), None).candidate,
        CommitKeySet::from_keys([CommitKey::SPACE, CommitKey::Symbol(';')])
    );

    // 空数组与非法键名拒绝解析
    for bad in [
        "commit_candidate = []",
        "commit_raw = []",
        "commit_candidate = [\"space\", \"tab\"]",
    ] {
        assert!(toml::from_str::<ShortcutConfig>(bad).is_err(), "{bad}");
    }
}
