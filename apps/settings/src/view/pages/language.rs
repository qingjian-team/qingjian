//! 「中英文」页：英文模式（开关、切换键、默认英文与按应用记住、英文候选、Shift + 字母），标点与中西文空格，悬浮状态条。

use bamboo_slip::taffy::{FlexDirection, NodeId, Style};
use bamboo_slip::{
    Branch, Checkbox, RenderError, SettingRow, TextField, Ui, Visual, group, section_title,
};
use qingjian_platform::{DEFAULT_ENGLISH_CANDIDATES_ON, ShiftLetter, SwitchKey, ThirdInputMethod};

use crate::i18n::tr;
use crate::message::{FieldId, Message, Popup};
use crate::support::{Feature, Platform};
use crate::view::Page;
use crate::view::parts::actions::with_notice;
use crate::view::parts::branch::{branch, nested};
use crate::view::parts::controls::{choice, percent_slider, select, switch, toggle, toggle_info};
use crate::view::parts::menus::third_input_label;

/// 全角 / 半角两档，配置里是布尔。
const WIDTHS: [bool; 2] = [true, false];

/// 「保持半角的符号」输入框的宽度（点）：放得下十来个符号。
const SYMBOLS_WIDTH: f32 = 120.0;

pub fn language(ui: &mut Ui<Message>, page: &Page) -> Result<Vec<NodeId>, RenderError> {
    let theme = &page.theme;
    let config = &page.settings.config;
    let general = &config.general;
    let mut out = Vec::new();

    let english_mode = toggle_info(
        ui,
        page,
        tr("language.english_mode"),
        Some(tr("language.english_mode_info")),
        ("general", "english_mode"),
        general.english_mode,
        false,
    )?;
    let mut rows = vec![branch(ui, page, "english-mode", english_mode, |ui| {
        english_mode_children(ui, page)
    })?];
    if Feature::ModeHintAtCaret.here() {
        rows.push(Branch::leaf(toggle_info(
            ui,
            page,
            tr("language.mode_hint_at_caret"),
            Some(tr("language.mode_hint_at_caret_info")),
            ("general", "mode_hint_at_caret"),
            general.mode_hint_at_caret,
            false,
        )?));
    }
    let third = general.double_shift_input;
    let third_names: Vec<&str> = ThirdInputMethod::ALL
        .iter()
        .map(|method| third_input_label(*method))
        .collect();
    let third_input = select(
        ui,
        page,
        Popup::ThirdInput,
        (third_input_label(third), &third_names),
        140.0,
        false,
    )?;
    rows.push(Branch::leaf(
        SettingRow::new(tr("language.double_shift_input"))
            .control(third_input)
            .build(ui, theme)?,
    ));
    let shift = choice(
        ui,
        page,
        "shift-letter",
        &ShiftLetter::ALL,
        general.shift_letter,
        ShiftLetter::label,
        |value| Message::set("general", "shift_letter", value.key()),
    )?;
    rows.push(Branch::leaf(
        SettingRow::new(tr("language.shift_letter"))
            .info(tr("language.shift_letter_info"))
            .control(shift)
            .build(ui, theme)?,
    ));
    out.push(section_title(ui, theme, tr("language.section_english"))?);
    out.push(nested(ui, page, rows)?);

    let chinese = choice(
        ui,
        page,
        "full-width",
        &WIDTHS,
        general.full_width_punctuation,
        width_label,
        |value| Message::set("general", "full_width_punctuation", value),
    )?;
    let mut rows = vec![Branch::leaf(
        SettingRow::new(tr("language.chinese_punctuation"))
            .control(chinese)
            .build(ui, theme)?,
    )];
    if Feature::EnglishPunctuation.here() {
        let english = choice(
            ui,
            page,
            "english-full-width",
            &[false, true],
            general.english_full_width_punctuation,
            width_label,
            |value| Message::set("general", "english_full_width_punctuation", value),
        )?;
        rows.push(Branch::leaf(
            SettingRow::new(tr("language.english_punctuation"))
                .control(english)
                .build(ui, theme)?,
        ));
    }
    rows.push(Branch::leaf(half_width_symbols(ui, page)?));
    rows.push(Branch::leaf(toggle_info(
        ui,
        page,
        tr("language.period_after_digit"),
        Some(tr("language.period_after_digit_info")),
        ("general", "half_width_period_after_digit"),
        general.half_width_period_after_digit,
        false,
    )?));
    rows.push(Branch::leaf(toggle_info(
        ui,
        page,
        tr("language.punct_commits"),
        Some(tr("language.punct_commits_info")),
        ("general", "punct_commits"),
        general.punct_commits,
        false,
    )?));
    if Feature::PairPunctuation.here() {
        let pair = toggle_info(
            ui,
            page,
            tr("language.pair_punctuation"),
            Some(tr("language.pair_punctuation_info")),
            ("general", "pair_punctuation"),
            general.pair_punctuation,
            false,
        )?;
        rows.push(branch(ui, page, "pair", pair, |ui| {
            Ok(vec![toggle_info(
                ui,
                page,
                tr("language.english_pair_punctuation"),
                Some(tr("language.english_pair_punctuation_info")),
                ("general", "english_pair_punctuation"),
                general.english_pair_punctuation,
                !general.pair_punctuation,
            )?])
        })?);
    }
    if Feature::AutoSpace.here() {
        rows.push(Branch::leaf(toggle_info(
            ui,
            page,
            tr("language.auto_space"),
            Some(tr("language.auto_space_info")),
            ("general", "auto_space"),
            general.auto_space,
            false,
        )?));
    }
    out.push(section_title(
        ui,
        theme,
        tr("language.section_punctuation"),
    )?);
    out.push(nested(ui, page, rows)?);

    if Feature::StatusBar.here() {
        let status = toggle(
            ui,
            page,
            tr("language.status_bar"),
            ("status_bar", "enabled"),
            config.status_bar.enabled,
        )?;
        let rows = vec![branch(ui, page, "status-bar", status, |ui| {
            Ok(vec![percent_slider(
                ui,
                page,
                (tr("language.status_bar_size"), ("status_bar", "size")),
                config.status_bar.size(),
                (60.0, 150.0),
                !config.status_bar.enabled,
            )?])
        })?];
        out.push(section_title(ui, theme, tr("language.section_status_bar"))?);
        out.push(nested(ui, page, rows)?);
    }
    if Feature::MenubarIndicator.here() {
        let indicator = toggle_info(
            ui,
            page,
            tr("language.menubar_indicator"),
            Some(tr("language.menubar_indicator_info")),
            ("general", "menubar_indicator"),
            general.menubar_indicator,
            false,
        )?;
        out.push(section_title(ui, theme, tr("language.section_menubar"))?);
        out.push(group(ui, theme, &[indicator])?);
    }
    #[cfg(windows)]
    out.extend(default_ime_section(ui, page)?);
    Ok(out)
}

/// Windows 系统集成：把青简加入当前用户的输入法列表并设为默认。
#[cfg(windows)]
fn default_ime_section(ui: &mut Ui<Message>, page: &Page) -> Result<Vec<NodeId>, RenderError> {
    use bamboo_slip::{Button, paragraph};

    use crate::system::action::Action;
    use crate::system::default_ime;

    let theme = &page.theme;
    let status = default_ime::status();
    let state = if status.is_default {
        tr("language.default_ime_is_default")
    } else if status.enabled {
        tr("language.default_ime_enabled")
    } else {
        tr("language.default_ime_missing")
    };
    let info = format!("{} {}", tr("language.default_ime_info"), state);
    let info = paragraph(ui, theme, &info, None)?;
    let button = Button::new(tr("language.set_default_ime")).build(
        ui,
        theme,
        "set-default-ime",
        Message::Run(Action::SetDefaultIme),
    )?;
    let row = with_notice(
        ui,
        page,
        SettingRow::new(tr("language.default_ime"))
            .below(info)
            .control(button),
        "default-ime",
    )?;
    Ok(vec![
        section_title(ui, theme, tr("language.section_system"))?,
        group(ui, theme, &[row])?,
    ])
}

/// 「英文模式」开关下面的细项：切换键、默认英文与按应用记、英文模式也给候选（下面挂「只在写字的应用里给」）。
fn english_mode_children(ui: &mut Ui<Message>, page: &Page) -> Result<Vec<NodeId>, RenderError> {
    let theme = &page.theme;
    let config = &page.settings.config;
    let general = &config.general;
    let mut rows = Vec::new();
    if Feature::SwitchKeys.here() {
        rows.push(switch_keys(ui, page)?);
    }
    let requires_shift = Platform::CURRENT.mode_policy_requires_shift();
    let mode_policy_disabled =
        !general.english_mode || (requires_shift && !config.shortcut.switch_mode.shift);
    if Feature::DefaultEnglish.here() {
        rows.push(toggle_info(
            ui,
            page,
            tr("language.default_english"),
            Some(if requires_shift {
                tr("language.default_english_info_shift")
            } else if Feature::RememberModePerApp.here() {
                tr("language.default_english_info")
            } else {
                tr("language.default_english_info_new_window")
            }),
            ("general", "default_english"),
            general.default_english,
            mode_policy_disabled,
        )?);
    }
    if Feature::RememberModePerApp.here() {
        rows.push(toggle_info(
            ui,
            page,
            tr("language.remember_per_app"),
            Some(if requires_shift {
                tr("language.remember_per_app_info_shift")
            } else {
                tr("language.remember_per_app_info")
            }),
            ("general", "remember_mode_per_app"),
            general.remember_mode_per_app,
            mode_policy_disabled,
        )?);
    }
    let only_in_apps = !config.apps.english_candidates_everywhere();
    let apps = if only_in_apps {
        vec!["*".to_owned()]
    } else {
        DEFAULT_ENGLISH_CANDIDATES_ON
            .iter()
            .map(|&app| app.to_owned())
            .collect()
    };
    let only = Checkbox::new(only_in_apps, tr("language.english_only_in_apps"))
        .disabled(!general.english_candidates)
        .build(
            ui,
            theme,
            "english-only-in-apps",
            Message::SetList("apps", "english_candidates_on", apps),
        )?;
    let switch = switch(page, general.english_candidates).build(
        ui,
        theme,
        "english-candidates",
        Message::set("general", "english_candidates", !general.english_candidates),
    )?;
    rows.push(
        SettingRow::new(tr("language.english_candidates"))
            .info(tr("language.english_candidates_info"))
            .control(switch)
            .below(only)
            .build(ui, theme)?,
    );
    if Feature::EnglishDigitSpace.here() {
        rows.push(toggle_info(
            ui,
            page,
            tr("language.english_digit_space"),
            Some(tr("language.english_digit_space_info")),
            ("general", "english_digit_space"),
            general.english_digit_space,
            !general.english_candidates,
        )?);
    }
    Ok(rows)
}

fn width_label(full: bool) -> &'static str {
    if full {
        tr("language.full_width")
    } else {
        tr("language.half_width")
    }
}

/// 中英切换键可以多选，一个都不勾就只剩按钮能切；最后一个是 Windows 自己的 Ctrl + Space，改的是系统设置。
/// macOS 只有单击 Shift 一项，勾上后 Caps Lock 只管大小写。
fn switch_keys(ui: &mut Ui<Message>, page: &Page) -> Result<NodeId, RenderError> {
    let keys = page.settings.config.shortcut.switch_mode;
    let combos = Feature::SwitchKeyCombos.here();
    let mut boxes = Vec::new();
    for key in SwitchKey::ALL {
        if !combos && key != SwitchKey::Shift {
            continue;
        }
        let on = keys.contains(key);
        let values = keys
            .with(key, !on)
            .config_values()
            .into_iter()
            .map(str::to_owned)
            .collect();
        boxes.push(Checkbox::new(on, key.label()).build(
            ui,
            &page.theme,
            ("switch-key", key.key()),
            Message::SetList("shortcut", "switch_mode", values),
        )?);
    }
    if Feature::SystemCtrlSpace.here() {
        let system = page.settings.ctrl_space;
        boxes.push(
            Checkbox::new(system, tr("language.system_ctrl_space")).build(
                ui,
                &page.theme,
                "switch-key-system",
                Message::SystemCtrlSpace(!system),
            )?,
        );
    }
    let column = ui.scene().node(
        Style {
            flex_direction: FlexDirection::Column,
            align_items: bamboo_slip::taffy::AlignItems::FLEX_START,
            gap: page.gap(8.0),
            ..Style::default()
        },
        Visual::Group,
        &boxes,
    )?;
    with_notice(
        ui,
        page,
        // 能多选时不写说明（自明）；只有 Caps Lock 一项时说清它管什么
        if combos {
            SettingRow::new(tr("language.switch_keys"))
        } else {
            SettingRow::new(tr("language.switch_keys")).info(tr("language.switch_keys_caps"))
        }
        .control(column),
        "switch-keys",
    )
}

/// 中文标点开着也保持半角的符号（#893）：几个符号连写，失焦或回车存。
fn half_width_symbols(ui: &mut Ui<Message>, page: &Page) -> Result<NodeId, RenderError> {
    let id = FieldId::HalfWidthSymbols;
    let row = SettingRow::new(tr("language.half_width_symbols"))
        .info(tr("language.half_width_symbols_info"));
    let Some(edit) = page.settings.fields.get(&id) else {
        return row.build(ui, &page.theme);
    };
    let input = TextField::new(edit)
        .placeholder("`")
        .width(SYMBOLS_WIDTH)
        .build(
            ui,
            &page.theme,
            ("field", id),
            move |edit| Message::Edit(id, edit),
            Some(Message::Commit(id)),
            Some(Message::Cancel(id)),
        )?;
    row.control(input).build(ui, &page.theme)
}
