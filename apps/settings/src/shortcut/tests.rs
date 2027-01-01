//! 录快捷键的校验测试：能录什么、撞键提示与各平台写法。
use super::Shortcut;
use bamboo_slip::{KeyCode, KeyPress, Modifiers as Held};
use qingjian_platform::{CommitKey, CommitKeySet, Config, KeyCombo};

use crate::i18n::tr;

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
fn symbol_panel_rejects_typing_system_and_reserved_keys() {
    let mut config = Config::default();
    let panel = Shortcut::SymbolPanel;
    let ctrl_shift = Held {
        control: true,
        shift: true,
        ..Held::default()
    };
    assert_eq!(
        panel.accept(&press("Z", ctrl_shift), &config),
        Ok("control+shift+z".to_owned())
    );
    let ctrl_alt = Held {
        control: true,
        alt: true,
        ..Held::default()
    };
    for bad in [
        press("z", Held::default()),
        press(
            "z",
            Held {
                shift: true,
                ..Held::default()
            },
        ),
        press(
            ".",
            Held {
                logo: true,
                ..Held::default()
            },
        ),
        press(
            "z",
            Held {
                logo: true,
                ..ctrl_shift
            },
        ),
        press("y", ctrl_alt),
        press("j", ctrl_alt),
    ] {
        assert!(panel.accept(&bad, &config).is_err());
    }
    config.shortcut.toggle_traditional = Some("ctrl+shift+z".parse().unwrap());
    assert!(panel.accept(&press("z", ctrl_shift), &config).is_err());
    if cfg!(windows) {
        assert!(panel.accept(&press("v", ctrl_alt), &config).is_err());
        config.shortcut.toggle_traditional = None;
        assert!(
            Shortcut::TranslatePanel
                .accept(&press("z", ctrl_shift), &config)
                .is_err()
        );
        config.shortcut.symbol_panel = None;
        assert!(
            Shortcut::TranslatePanel
                .accept(&press("z", ctrl_shift), &config)
                .is_ok()
        );
    }
}

#[cfg(windows)]
#[test]
fn panel_and_transpose_hint_recorders_release_cleared_bindings() {
    bamboo_slip_i18n::pin_locale("zh-Hans");
    let mut config = Config::default();
    let ctrl_shift = Held {
        control: true,
        shift: true,
        ..Held::default()
    };
    let panel = Shortcut::SymbolPanel;
    let hint = Shortcut::AcceptTransposeHint;
    let clash = |other: Shortcut| Err(format!("跟「{}」重复了", other.title()));
    assert!(!config.general.transpose_hint);
    assert_eq!(panel.accept(&press("j", ctrl_shift), &config), clash(hint));
    assert_eq!(hint.accept(&press("z", ctrl_shift), &config), clash(panel));

    config.shortcut.symbol_panel = None;
    assert_eq!(
        hint.accept(&press("z", ctrl_shift), &config),
        Ok(KeyCombo::SYMBOL_PANEL_DEFAULT.key_string())
    );
    config.shortcut.accept_transpose_hint = None;
    assert_eq!(
        panel.accept(&press("j", ctrl_shift), &config),
        Ok(KeyCombo::TRANSPOSE_HINT_DEFAULT.key_string())
    );
    assert_eq!(hint.current(&config), tr("shortcuts.unset"));
    assert_eq!(panel.current(&config), tr("shortcuts.unset"));
    assert!(!config.general.transpose_hint);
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
    moved.shortcut.commit_candidate =
        CommitKeySet::from_keys([CommitKey::SPACE, CommitKey::Symbol('/')]);
    assert_eq!(Shortcut::CommitCandidate.current(&moved), "空格 / /");
    assert!(
        Shortcut::AuxCodeKey
            .accept(&press("/", Held::default()), &moved)
            .is_err()
    );
    assert!(
        Shortcut::CommitRaw
            .accept(&KeyPress::new(KeyCode::Space, Held::default()), &moved)
            .is_err()
    );
    assert!(
        Shortcut::CommitRaw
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
    // 辅码关着时 `;` 可直接录成选第 2 候选；缺省手动分词键占着 `'`，选第 3 候选录 `'` 会提示撞键，
    // 把手动分词键改到 `\` 或关闭后 `'` 才能录给选第 3 候选
    assert_eq!(
        Shortcut::SelectSecond.accept(&press(";", Held::default()), &config),
        Ok(";".to_owned())
    );
    assert_eq!(
        Shortcut::SelectThird.accept(&press("'", Held::default()), &config),
        Err(format!("跟「{}」重复了", Shortcut::Separator.title()))
    );
    assert_eq!(
        Shortcut::Separator.accept(&press("\\", Held::default()), &config),
        Ok("\\".to_owned())
    );
    config.shortcut.separator = Some('\\');
    assert_eq!(
        Shortcut::SelectThird.accept(&press("'", Held::default()), &config),
        Ok("'".to_owned())
    );
    config.shortcut.separator = Some('\'');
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

#[test]
fn transpose_hint_recorder_takes_only_ctrl_combinations_and_yields_to_existing_bindings() {
    bamboo_slip_i18n::pin_locale("zh-Hans");
    let mut config = Config::default();
    let ctrl = Held {
        control: true,
        ..Held::default()
    };
    let ctrl_shift = Held {
        control: true,
        shift: true,
        ..Held::default()
    };
    assert_eq!(
        Shortcut::AcceptTransposeHint.accept(&press("j", ctrl_shift), &config),
        Ok("control+shift+j".to_owned())
    );
    assert_eq!(
        Shortcut::AcceptTransposeHint.accept(&press(".", ctrl), &config),
        Ok("control+.".to_owned())
    );
    // 音节跳开着时纯 Ctrl + 字母让给音节跳。
    assert_eq!(
        Shortcut::AcceptTransposeHint.accept(&press("j", ctrl), &config),
        Err(format!("跟「{}」重复了", tr("shortcuts.syllable_jump")))
    );
    config.shortcut.syllable_jump = false;
    assert_eq!(
        Shortcut::AcceptTransposeHint.accept(&press("j", ctrl), &config),
        Ok("control+j".to_owned())
    );
    // 单字模式（缺省 Ctrl+D）等已有快捷键优先。
    assert_eq!(
        Shortcut::AcceptTransposeHint.accept(&press("d", ctrl), &config),
        Err(format!("跟「{}」重复了", Shortcut::SingleChars.title()))
    );
    config.shortcut.toggle_traditional = Some(KeyCombo {
        modifiers: qingjian_platform::Modifiers::SHIFT_CONTROL,
        key: 'f',
    });
    assert_eq!(
        Shortcut::AcceptTransposeHint.accept(&press("f", ctrl_shift), &config),
        Err(format!("跟「{}」重复了", tr("shortcuts.traditional")))
    );
    // 非 Ctrl 路径（无 Ctrl、带 Alt / Win）与不支持的键都拒收。
    let ctrl_alt = Held {
        control: true,
        alt: true,
        ..Held::default()
    };
    let ctrl_win = Held {
        control: true,
        logo: true,
        ..Held::default()
    };
    let shift = Held {
        shift: true,
        ..Held::default()
    };
    for bad in [
        press("k", ctrl_alt),
        press("k", ctrl_win),
        press("k", shift),
    ] {
        assert_eq!(
            Shortcut::AcceptTransposeHint.accept(&bad, &config),
            Err(tr("shortcut.transpose_ctrl_only").to_owned()),
            "{bad:?}"
        );
    }
    assert!(
        Shortcut::AcceptTransposeHint
            .accept(&press("[", ctrl_shift), &config)
            .is_err()
    );
}
