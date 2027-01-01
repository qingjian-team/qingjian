//! 「快捷键」页：翻页与模式（翻页键，平台接了的额外翻页键、高亮移动键、标点切换键，表达式、问字、? 进问字），候选上的键（平台接了的上屏键、译词上屏、删除、翻译选中文字），
//! 恢复默认，页底列组句中固定的键。

use bamboo_slip::taffy::{FlexDirection, LengthPercentage, NodeId, Rect, Style};
use bamboo_slip::{
    Branch, Button, Checkbox, KeyRecorder, RenderError, SettingRow, Ui, Visual, group, paragraph,
    section_title,
};
use qingjian_core::ModeKeys;
use qingjian_platform::{HighlightKeys, KeyCombo, PAGE_KEY_OPTIONS};

use crate::i18n::{tr, tr_args};
use crate::message::Message;
use crate::shortcut::Shortcut;
use crate::support::Feature;
use crate::view::Page;
use crate::view::parts::actions::with_notice;
use crate::view::parts::branch::{branch, nested};
use crate::view::parts::controls::{choice, pick, switch, toggle_info};

pub fn shortcuts(ui: &mut Ui<Message>, page: &Page) -> Result<Vec<NodeId>, RenderError> {
    let theme = &page.theme;
    let config = &page.settings.config;
    let mut out = Vec::new();

    let (previous, next) = config.general.page_keys();
    let pair = format!("{previous}{next}");
    let labels: Vec<String> = PAGE_KEY_OPTIONS
        .iter()
        .map(|keys| keys.chars().map(String::from).collect::<Vec<_>>().join(" "))
        .collect();
    let labels: Vec<&str> = labels.iter().map(String::as_str).collect();
    let selected = PAGE_KEY_OPTIONS
        .iter()
        .position(|keys| *keys == pair)
        .unwrap_or(0);
    let page_keys = pick(ui, page, "page-keys", (&labels, selected), false, |index| {
        Message::set("general", "page_keys", PAGE_KEY_OPTIONS[index])
    })?;
    let mode = config.shortcut.mode.sanitized();
    let mut rows = vec![
        SettingRow::new(tr("shortcuts.page_keys"))
            .info(tr("shortcuts.page_keys_info"))
            .control(page_keys)
            .build(ui, theme)?,
    ];
    rows.extend(extra_keys(ui, page, &labels)?);
    rows.extend([
        SettingRow::new(tr("shortcuts.expression"))
            .info(tr("shortcuts.expression_info"))
            .control(mode_key(ui, page, "expression", mode.expression)?)
            .build(ui, theme)?,
        SettingRow::new(tr("shortcuts.lookup"))
            .info(tr("shortcuts.lookup_info"))
            .control(mode_key(ui, page, "question", mode.question)?)
            .build(ui, theme)?,
        toggle_info(
            ui,
            page,
            tr("shortcuts.question_lookup"),
            None,
            ("shortcut", "question_mark"),
            mode.question_mark,
            false,
        )?,
        toggle_info(
            ui,
            page,
            tr("shortcuts.calendar_shortcuts"),
            Some(tr("shortcuts.calendar_shortcuts_info")),
            ("general", "calendar_shortcuts"),
            config.general.calendar_shortcuts,
            false,
        )?,
        toggle_info(
            ui,
            page,
            tr("shortcuts.calendar_first"),
            Some(tr("shortcuts.calendar_first_info")),
            ("general", "calendar_shortcuts_first"),
            config.general.calendar_shortcuts_first,
            !config.general.calendar_shortcuts,
        )?,
    ]);
    if Feature::VClipboardArg.here() {
        rows.push(toggle_info(
            ui,
            page,
            tr("shortcuts.v_clipboard_cb"),
            Some(tr("shortcuts.v_clipboard_cb_info")),
            ("general", "v_mode_clipboard_cb"),
            config.general.v_mode_clipboard_cb,
            false,
        )?);
    }
    out.push(section_title(ui, theme, tr("shortcuts.section_paging"))?);
    out.push(group(ui, theme, &rows)?);

    let mut rows = Vec::new();
    if Feature::EnterTranslation.here() {
        rows.push(toggle_info(
            ui,
            page,
            tr("shortcuts.enter_translation"),
            Some(tr("shortcuts.enter_translation_info")),
            ("shortcut", "enter_translation"),
            config.shortcut.enter_translation,
            false,
        )?);
    }
    if Feature::CommitKeys.here() {
        rows.push(recorder(ui, page, Shortcut::CommitCandidate, None, false)?);
        rows.push(recorder(ui, page, Shortcut::CommitRaw, None, false)?);
    }
    rows.extend([
        recorder(
            ui,
            page,
            Shortcut::Translation,
            Some(tr("shortcuts.translation_info")),
            false,
        )?,
        recorder(
            ui,
            page,
            Shortcut::TranslationSecond,
            Some(tr("shortcuts.translation_second_info")),
            false,
        )?,
        recorder(
            ui,
            page,
            Shortcut::TranslateSelection,
            Some(tr("shortcuts.translate_selection_info")),
            false,
        )?,
    ]);
    if Feature::CloudRequestControls.here() {
        rows.push(recorder(
            ui,
            page,
            Shortcut::Predict,
            Some(tr("shortcuts.predict_info")),
            false,
        )?);
    }
    if Feature::Pronounce.here() {
        rows.push(recorder(
            ui,
            page,
            Shortcut::Pronounce,
            Some(tr("shortcuts.pronounce_info")),
            false,
        )?);
    }
    if Feature::PickChar.here() {
        rows.push(recorder(
            ui,
            page,
            Shortcut::PickChar,
            Some(tr("shortcuts.pick_char_info")),
            false,
        )?);
    }
    if Feature::TranslatePanel.here() {
        rows.push(recorder(
            ui,
            page,
            Shortcut::TranslatePanel,
            Some(tr("shortcuts.translate_panel_info")),
            false,
        )?);
    }
    if Feature::TransposeHint.here() {
        rows.push(recorder(
            ui,
            page,
            Shortcut::AcceptTransposeHint,
            Some(tr("shortcuts.accept_transpose_hint_info")),
            false,
        )?);
    }
    let mut rows: Vec<Branch> = rows.into_iter().map(Branch::leaf).collect();
    if Feature::SingleChars.here() {
        let enabled = config.shortcut.single_chars.is_some();
        let switch = switch(page, enabled).build(
            ui,
            theme,
            "single-chars",
            Message::set(
                "shortcut",
                "single_chars",
                if enabled {
                    String::new()
                } else {
                    KeyCombo::SINGLE_CHARS_DEFAULT.key_string()
                },
            ),
        )?;
        let head = SettingRow::new(tr("shortcuts.single_chars"))
            .info(tr("shortcuts.single_chars_info"))
            .control(switch)
            .build(ui, theme)?;
        rows.push(if enabled {
            branch(ui, page, "single-chars", head, |ui| {
                Ok(vec![recorder(
                    ui,
                    page,
                    Shortcut::SingleChars,
                    None,
                    false,
                )?])
            })?
        } else {
            Branch::leaf(head)
        });
    }
    if Feature::NextWord.here() {
        let enabled = config.shortcut.next_word.is_some();
        let switch = switch(page, enabled).build(
            ui,
            theme,
            "next-word",
            Message::set(
                "shortcut",
                "next_word",
                if enabled {
                    String::new()
                } else {
                    KeyCombo::NEXT_WORD_DEFAULT.key_string()
                },
            ),
        )?;
        let head = SettingRow::new(tr("shortcuts.next_word"))
            .info(tr("shortcuts.next_word_info"))
            .control(switch)
            .build(ui, theme)?;
        rows.push(if enabled {
            branch(ui, page, "next-word", head, |ui| {
                Ok(vec![recorder(ui, page, Shortcut::NextWord, None, false)?])
            })?
        } else {
            Branch::leaf(head)
        });
    }
    if Feature::SyllableJump.here() {
        let ctrl = control_key();
        let info = tr_args("shortcuts.syllable_jump_info", &[("ctrl", &ctrl)]);
        rows.push(Branch::leaf(toggle_info(
            ui,
            page,
            tr("shortcuts.syllable_jump"),
            Some(&info),
            ("shortcut", "syllable_jump"),
            config.shortcut.syllable_jump,
            false,
        )?));
    }
    for (feature, shortcut, binding, preset, title, info) in [
        (
            Feature::SymbolPanel,
            Shortcut::SymbolPanel,
            config.shortcut.symbol_panel,
            KeyCombo::SYMBOL_PANEL_DEFAULT,
            tr("shortcuts.symbol_panel"),
            tr("shortcuts.symbol_panel_info"),
        ),
        (
            Feature::CompositionEditing,
            Shortcut::DeleteSyllable,
            config.shortcut.delete_syllable,
            KeyCombo::DELETE_SYLLABLE_DEFAULT,
            tr("shortcuts.delete_syllable"),
            tr("shortcuts.delete_syllable_info"),
        ),
        (
            Feature::CompositionEditing,
            Shortcut::CancelComposition,
            config.shortcut.cancel_composition,
            KeyCombo::CANCEL_COMPOSITION_DEFAULT,
            tr("shortcuts.cancel_composition"),
            tr("shortcuts.cancel_composition_info"),
        ),
    ] {
        if !feature.here() {
            continue;
        }
        let (section, key) = shortcut.config_key();
        let enabled = binding.is_some();
        let combo = binding.unwrap_or(preset);
        let clash = shortcut.composing_clash(combo, config);
        // 预设已占用时不能一键开启，直接露出录键行，换一组键就能用。
        let toggle = switch(page, enabled)
            .disabled(!enabled && clash.is_some())
            .build(
                ui,
                theme,
                key,
                Message::set(
                    section,
                    key,
                    if enabled {
                        String::new()
                    } else {
                        preset.key_string()
                    },
                ),
            )?;
        let mut head = SettingRow::new(title).info(info).control(toggle);
        if let Some(reason) = &clash {
            let text = format!("{} {reason}", crate::shortcut::combo_label(combo));
            head = head.below(paragraph(ui, theme, &text, None)?);
        }
        let head = head.build(ui, theme)?;
        rows.push(if enabled || clash.is_some() {
            branch(ui, page, key, head, |ui| {
                Ok(vec![recorder(ui, page, shortcut, None, false)?])
            })?
        } else {
            Branch::leaf(head)
        });
    }
    let second_enabled = config.shortcut.select_second.is_some();
    let second_default = [";", ",", "\\"]
        .into_iter()
        .find(|s| {
            let c = s.chars().next();
            config.shortcut.select_third != c && config.shortcut.separator != c
        })
        .unwrap_or(";");
    let second_switch = switch(page, second_enabled).build(
        ui,
        theme,
        "select-second",
        Message::set(
            "shortcut",
            "select_second",
            if second_enabled { "" } else { second_default },
        ),
    )?;
    let second_head = SettingRow::new(tr("shortcuts.select_second"))
        .info(tr("shortcuts.select_second_info"))
        .control(second_switch)
        .build(ui, theme)?;
    rows.push(if second_enabled {
        branch(ui, page, "select-second", second_head, |ui| {
            Ok(vec![recorder(
                ui,
                page,
                Shortcut::SelectSecond,
                None,
                false,
            )?])
        })?
    } else {
        Branch::leaf(second_head)
    });

    let third_enabled = config.shortcut.select_third.is_some();
    let third_default = ["'", ",", "\\"]
        .into_iter()
        .find(|s| {
            let c = s.chars().next();
            config.shortcut.select_second != c && config.shortcut.separator != c
        })
        .unwrap_or("'");
    let third_switch = switch(page, third_enabled).build(
        ui,
        theme,
        "select-third",
        Message::set(
            "shortcut",
            "select_third",
            if third_enabled { "" } else { third_default },
        ),
    )?;
    let third_head = SettingRow::new(tr("shortcuts.select_third"))
        .info(tr("shortcuts.select_third_info"))
        .control(third_switch)
        .build(ui, theme)?;
    rows.push(if third_enabled {
        branch(ui, page, "select-third", third_head, |ui| {
            Ok(vec![recorder(
                ui,
                page,
                Shortcut::SelectThird,
                None,
                false,
            )?])
        })?
    } else {
        Branch::leaf(third_head)
    });

    let separator_enabled = config.shortcut.separator.is_some();
    let separator_default = ["'", "\\", "`"]
        .into_iter()
        .find(|s| {
            let c = s.chars().next();
            config.shortcut.select_second != c && config.shortcut.select_third != c
        })
        .unwrap_or("'");
    let separator_switch = switch(page, separator_enabled).build(
        ui,
        theme,
        "separator-key",
        Message::set(
            "shortcut",
            "separator",
            if separator_enabled {
                ""
            } else {
                separator_default
            },
        ),
    )?;
    let separator_head = SettingRow::new(tr("shortcuts.separator"))
        .info(tr("shortcuts.separator_info"))
        .control(separator_switch)
        .build(ui, theme)?;
    rows.push(if separator_enabled {
        branch(ui, page, "separator-key", separator_head, |ui| {
            Ok(vec![recorder(ui, page, Shortcut::Separator, None, false)?])
        })?
    } else {
        Branch::leaf(separator_head)
    });
    out.push(section_title(
        ui,
        theme,
        tr("shortcuts.section_candidates"),
    )?);
    out.push(nested(ui, page, rows)?);

    let reset = Button::new(tr("shortcuts.reset")).build(
        ui,
        theme,
        "reset-shortcuts",
        Message::ResetShortcuts,
    )?;
    let reset = SettingRow::new(tr("shortcuts.shortcuts"))
        .control(reset)
        .build(ui, theme)?;
    let fixed = if Feature::EnterTranslation.here() && config.shortcut.enter_translation {
        tr("shortcuts.fixed_enter_translation")
    } else if Feature::CommitKeys.here() {
        tr("shortcuts.fixed_without_commit")
    } else {
        tr("shortcuts.fixed")
    };
    let fixed = paragraph(ui, theme, fixed, None)?;
    // 与分组标题一样往里缩一点
    let inset = LengthPercentage::length(page.px(4.0));
    let fixed = ui.scene().node(
        Style {
            padding: Rect {
                left: inset,
                right: inset,
                top: LengthPercentage::length(0.0),
                bottom: LengthPercentage::length(0.0),
            },
            ..Style::default()
        },
        Visual::Group,
        &[fixed],
    )?;
    out.push(group(ui, theme, &[reset])?);
    out.push(fixed);
    Ok(out)
}

/// 额外翻页键、高亮移动键、切换全半角标点与简繁，平台的输入法接了哪个显示哪个。
fn extra_keys(
    ui: &mut Ui<Message>,
    page: &Page,
    labels: &[&str],
) -> Result<Vec<NodeId>, RenderError> {
    let theme = &page.theme;
    let shortcut = &page.settings.config.shortcut;
    let mut rows = Vec::new();
    if Feature::ExtraPageKeys.here() {
        rows.push(
            SettingRow::new(tr("shortcuts.extra_page_keys"))
                .info(tr("shortcuts.extra_page_keys_info"))
                .control(page_key_boxes(ui, page, labels)?)
                .build(ui, theme)?,
        );
    }
    if Feature::HighlightKeys.here() {
        let highlight = choice(
            ui,
            page,
            "highlight-keys",
            &HighlightKeys::ALL,
            shortcut.highlight_keys,
            HighlightKeys::label,
            |value| Message::set("shortcut", "highlight_keys", value.key()),
        )?;
        rows.push(
            SettingRow::new(tr("shortcuts.highlight_keys"))
                .info(tr("shortcuts.highlight_keys_info"))
                .control(highlight)
                .build(ui, theme)?,
        );
    }
    if Feature::ExtraCandidateNavigation.here() {
        let enabled = shortcut.extra_candidate_navigation;
        let ctrl = control_key();
        let keys = format!("{}F/B/N/P/A/E", key_prefix(&ctrl));
        let info = tr_args(
            "shortcuts.extra_candidate_navigation_info",
            &[("ctrl", &ctrl)],
        );
        let checkbox = Checkbox::new(enabled, &keys).build(
            ui,
            theme,
            "extra-candidate-navigation",
            Message::set("shortcut", "extra_candidate_navigation", !enabled),
        )?;
        rows.push(
            SettingRow::new(tr("shortcuts.extra_candidate_navigation"))
                .info(&info)
                .control(checkbox)
                .build(ui, theme)?,
        );
    }
    if Feature::TogglePunctuation.here() {
        let punctuation_title = tr_args(
            "shortcuts.punctuation_width",
            &[("key", &format!("{}.", key_prefix(&control_key())))],
        );
        let punctuation = shortcut.toggle_punctuation.is_some();
        let switch = switch(page, punctuation).build(
            ui,
            theme,
            "toggle-punctuation",
            Message::set(
                "shortcut",
                "toggle_punctuation",
                if punctuation { "" } else { "ctrl+." },
            ),
        )?;
        rows.push(
            SettingRow::new(&punctuation_title)
                .control(switch)
                .build(ui, theme)?,
        );
    }
    if Feature::ToggleTraditional.here() {
        let traditional = shortcut.toggle_traditional.is_some();
        let switch = switch(page, traditional).build(
            ui,
            theme,
            "toggle-traditional",
            Message::set(
                "shortcut",
                "toggle_traditional",
                if traditional { "" } else { "ctrl+shift+f" },
            ),
        )?;
        rows.push(
            SettingRow::new(tr("shortcuts.traditional"))
                .info(tr("shortcuts.traditional_info"))
                .control(switch)
                .build(ui, theme)?,
        );
    }
    Ok(rows)
}

/// 额外翻页键的九个勾选排成一行。
fn page_key_boxes(
    ui: &mut Ui<Message>,
    page: &Page,
    labels: &[&str],
) -> Result<NodeId, RenderError> {
    let extra = page.settings.config.shortcut.extra_page_keys;
    let mut boxes = Vec::new();
    for (pair, label) in PAGE_KEY_OPTIONS.into_iter().zip(labels) {
        let on = extra.contains(pair);
        boxes.push(Checkbox::new(on, label).build(
            ui,
            &page.theme,
            ("extra-page-keys", pair),
            Message::SetList("shortcut", "extra_page_keys", extra.with(pair, !on).into()),
        )?);
    }
    ui.scene().node(
        Style {
            flex_direction: FlexDirection::Row,
            gap: page.gap(12.0),
            ..Style::default()
        },
        Visual::Group,
        &boxes,
    )
}

fn mode_key(
    ui: &mut Ui<Message>,
    page: &Page,
    key: &'static str,
    current: char,
) -> Result<NodeId, RenderError> {
    let mut labels: Vec<String> = Vec::with_capacity(1 + ModeKeys::CANDIDATES.len());
    labels.push(tr("shortcuts.mode_off").to_owned());
    labels.extend(ModeKeys::CANDIDATES.iter().map(char::to_string));
    let labels: Vec<&str> = labels.iter().map(String::as_str).collect();
    let selected = if current == ModeKeys::DISABLED {
        0
    } else {
        ModeKeys::CANDIDATES
            .iter()
            .position(|letter| *letter == current)
            .map_or(0, |index| index + 1)
    };
    let local = match key {
        "expression" => "mode-key-expression",
        _ => "mode-key-lookup",
    };
    pick(ui, page, local, (&labels, selected), false, move |index| {
        let letter = if index == 0 {
            ModeKeys::DISABLED
        } else {
            ModeKeys::CANDIDATES[index - 1]
        };
        Message::ModeKey(key, letter)
    })
}

/// 一行录键：标题、ⓘ、录键按钮，录得不对时下面一行说原因。
pub fn recorder(
    ui: &mut Ui<Message>,
    page: &Page,
    shortcut: Shortcut,
    info: Option<&str>,
    disabled: bool,
) -> Result<NodeId, RenderError> {
    let current = shortcut.current(&page.settings.config);
    let control = KeyRecorder::new(&current)
        .prompt(shortcut.prompt())
        .disabled(disabled)
        .recording(page.settings.recording == Some(shortcut))
        .build(
            ui,
            &page.theme,
            ("recorder", shortcut),
            Message::Record(shortcut),
            move |press| Message::Recorded(shortcut, press.clone()),
            Message::StopRecording,
        )?;
    with_notice(
        ui,
        page,
        match info {
            Some(info) => SettingRow::new(shortcut.title()).info(info),
            None => SettingRow::new(shortcut.title()),
        }
        .control(control),
        shortcut.title(),
    )
}

/// 修饰键接在按键前的写法：macOS 直接连写（⌃.），别的平台加「 + 」（Ctrl + .）。
fn key_prefix(modifier: &str) -> String {
    if cfg!(target_os = "macos") {
        modifier.to_owned()
    } else {
        format!("{modifier} + ")
    }
}

/// 按键名里的 Control：macOS 写 ⌃，别的平台按界面语言写键帽上的名字（德语是 Strg）。
fn control_key() -> String {
    if cfg!(target_os = "macos") {
        "⌃".to_owned()
    } else {
        tr("shortcuts.ctrl_key").to_owned()
    }
}
