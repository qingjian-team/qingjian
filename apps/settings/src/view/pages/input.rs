//! 「输入」页：方案（拼音、双拼显示按键、形码），模糊音，辅码。

use bamboo_slip::taffy::LengthPercentage;
use bamboo_slip::taffy::{Dimension, FlexDirection, FlexWrap, NodeId, Rect, Size, Style};
use bamboo_slip::{
    Branch, Checkbox, RenderError, SettingRow, TextField, Ui, Visual, group, section_title,
};
use qingjian_core::FuzzyRules;
use qingjian_platform::{KeyHintMode, Scheme, code_schemes};

use super::shortcuts;
use crate::i18n::{tr, tr_args};
use crate::message::{FieldId, Message, Popup};
use crate::page_id::PageId;
use crate::shortcut::Shortcut;
use crate::stats::group_digits;
use crate::support::Feature;
use crate::view::Page;
use crate::view::parts::actions::with_notice;
use crate::view::parts::branch::{branch, nested};
use crate::view::parts::controls::{percent_slider, select, switch, toggle_info, toggle_with};
use crate::view::parts::menus::{code_options, scheme_options};

/// 自定义模糊音输入框的宽：放得下三四条规则。
const FUZZY_CUSTOM_WIDTH: f32 = 220.0;

pub fn input(ui: &mut Ui<Message>, page: &Page) -> Result<Vec<NodeId>, RenderError> {
    let theme = &page.theme;
    let config = &page.settings.config;
    let general = &config.general;
    let mut out = Vec::new();

    let scheme = general.scheme();
    let options = scheme_options(page);
    let current = match general.custom_shuangpin() {
        // 配置里写的方案找不到（目录删了）时照写 id，引擎这时按全拼
        Some(id) => options.iter().find(|(_, key)| *key == id).map_or_else(
            || tr_args("input.missing", &[("id", &id)]),
            |(label, _)| label.clone(),
        ),
        None => scheme.label().to_owned(),
    };
    let names: Vec<&str> = options.iter().map(|(label, _)| label.as_str()).collect();
    let control = select(ui, page, Popup::Scheme, (&current, &names), 160.0, false)?;
    let pinyin = SettingRow::new(tr("input.pinyin"))
        .info(if Feature::Schemes.here() {
            tr("input.pinyin_info")
        } else {
            tr("input.pinyin_info_keys")
        })
        .control(control)
        .build(ui, theme)?;
    let mut rows = vec![if scheme.is_shuangpin() {
        branch(ui, page, "shuangpin", pinyin, |ui| shuangpin(ui, page))?
    } else {
        Branch::leaf(pinyin)
    }];
    // 零声母简写只走全拼切分（纯双拼、注音或关闭拼音时不生效）
    let full_pinyin =
        scheme == Scheme::Pinyin || (scheme.is_shuangpin() && general.shuangpin_full_pinyin);
    rows.push(Branch::leaf(toggle_info(
        ui,
        page,
        tr("input.zero_initial_abbreviation"),
        Some(tr("input.zero_initial_abbreviation_info")),
        ("general", "zero_initial_abbreviation"),
        general.zero_initial_abbreviation,
        !full_pinyin,
    )?));
    rows.push(Branch::leaf(toggle_info(
        ui,
        page,
        tr("input.hold_selections"),
        Some(tr("input.hold_selections_info")),
        ("general", "hold_selections"),
        general.hold_selections,
        false,
    )?));
    if Feature::Schemes.here() {
        rows.push(code(ui, page)?);
    }
    // 字根图只有 86 五笔有
    let roots = general.code().as_deref() == Some(code_schemes::WUBI86);
    if (scheme.is_shuangpin() || roots) && Feature::KeyHint.here() {
        rows.push(key_hint(ui, page)?);
    }
    out.push(section_title(ui, theme, tr("input.section_scheme"))?);
    out.push(nested(ui, page, rows)?);
    if Feature::AutoPhrase.here() {
        let auto_phrase = &config.auto_phrase;
        let enabled = toggle_info(
            ui,
            page,
            tr("input.auto_phrase"),
            Some(tr("input.auto_phrase_info")),
            ("auto_phrase", "enabled"),
            auto_phrase.enabled,
            false,
        )?;
        let labels: Vec<String> = (2..=10)
            .map(|n| tr_args("input.phrase_chars", &[("n", &n)]))
            .collect();
        let names: Vec<&str> = labels.iter().map(String::as_str).collect();
        let current = &labels[auto_phrase.max_chars.clamp(2, 10) - 2];
        let control = select(
            ui,
            page,
            Popup::AutoPhraseLength,
            (current, &names),
            120.0,
            !auto_phrase.enabled,
        )?;
        let length = SettingRow::new(tr("input.auto_phrase_length"))
            .info(tr("input.auto_phrase_length_info"))
            .control(control);
        let rows = vec![branch(ui, page, "auto-phrase", enabled, |ui| {
            Ok(vec![length.build(ui, theme)?])
        })?];
        out.push(section_title(ui, theme, tr("input.section_auto_phrase"))?);
        out.push(nested(ui, page, rows)?);
    }

    // 拼音关着时模糊音没有意义
    let pinyin_off = scheme == Scheme::Off;
    let fuzzy = fuzzy(ui, page, pinyin_off)?;
    let custom = fuzzy_custom(ui, page)?;
    out.push(section_title(ui, theme, tr("input.section_fuzzy"))?);
    out.push(group(ui, theme, &[fuzzy, custom])?);

    let correction = toggle_info(
        ui,
        page,
        tr("input.spelling_correction"),
        Some(tr("input.spelling_correction_info")),
        ("general", "spelling_correction"),
        general.spelling_correction,
        pinyin_off,
    )?;
    let misreading = toggle_info(
        ui,
        page,
        tr("input.misreading_correction"),
        Some(tr("input.misreading_correction_info")),
        ("general", "misreading_correction"),
        general.misreading_correction,
        pinyin_off,
    )?;
    let mut correction_rows = vec![correction, misreading];
    if Feature::TransposeHint.here() {
        correction_rows.push(toggle_info(
            ui,
            page,
            tr("input.transpose_hint"),
            Some(tr("input.transpose_hint_info")),
            ("general", "transpose_hint"),
            general.transpose_hint,
            scheme != Scheme::Pinyin,
        )?);
    }
    out.push(section_title(ui, theme, tr("input.section_correction"))?);
    out.push(group(ui, theme, &correction_rows)?);

    if Feature::AuxCode.here() {
        out.extend(aux_code(ui, page)?);
    }
    Ok(out)
}

/// 双拼的四个细项：输入框、候选窗显示按键，同时用全拼，始终允许简拼。
fn shuangpin(ui: &mut Ui<Message>, page: &Page) -> Result<Vec<NodeId>, RenderError> {
    let general = &page.settings.config.general;
    let mut rows = vec![toggle_info(
        ui,
        page,
        tr("input.raw_preedit"),
        Some(tr("input.raw_preedit_info")),
        ("general", "shuangpin_raw_preedit"),
        general.shuangpin_raw_preedit,
        false,
    )?];
    if Feature::ShuangpinRawWindow.here() {
        rows.push(toggle_info(
            ui,
            page,
            tr("input.raw_window"),
            Some(tr("input.raw_window_info")),
            ("general", "shuangpin_raw_window"),
            general.shuangpin_raw_window,
            false,
        )?);
    }
    rows.push(toggle_info(
        ui,
        page,
        tr("input.full_pinyin"),
        Some(tr("input.full_pinyin_info")),
        ("general", "shuangpin_full_pinyin"),
        general.shuangpin_full_pinyin,
        false,
    )?);
    rows.push(toggle_info(
        ui,
        page,
        tr("input.shuangpin_abbreviation"),
        Some(tr("input.shuangpin_abbreviation_info")),
        ("general", "shuangpin_abbreviation"),
        general.shuangpin_abbreviation,
        false,
    )?);
    Ok(rows)
}

/// 形码方案，单用形码时下面带满码上屏与顶字两条规则（混输下满码后的字母可能在接着打拼音）。
fn code(ui: &mut Ui<Message>, page: &Page) -> Result<Branch, RenderError> {
    let config = &page.settings.config;
    let general = &config.general;
    let schemes = &page.settings.library.code_schemes;
    let code = general.code();
    // 配置里写的方案找不到（目录删了）时照写 id，让人知道选的是什么
    let current = match &code {
        None => tr("common.off").to_owned(),
        Some(id) => schemes.iter().find(|entry| entry.id == *id).map_or_else(
            || tr_args("input.missing", &[("id", &id)]),
            |entry| entry.label.clone(),
        ),
    };
    let options = code_options(page);
    let names: Vec<&str> = options.iter().map(|(label, _)| label.as_str()).collect();
    let control = select(ui, page, Popup::Code, (&current, &names), 160.0, false)?;
    let head = SettingRow::new(tr("input.code"))
        .info(tr("input.code_info"))
        .control(control)
        .build(ui, &page.theme)?;
    let entry = code.and_then(|id| {
        let rules = config.code_rules(&id);
        schemes
            .iter()
            .find(|entry| entry.id == id)
            .map(|entry| entry.clone().with_rules(rules))
    });
    let Some(entry) = entry else {
        return Ok(Branch::leaf(head));
    };
    let (auto_key, top_key, auto_on, top_on) = if general.scheme() == Scheme::Off {
        ("auto_commit", "top", entry.auto_commit, entry.top)
    } else {
        (
            "mixed_auto_commit",
            "mixed_top",
            entry.mixed_auto_commit,
            entry.mixed_top,
        )
    };
    branch(ui, page, "code", head, |ui| {
        let mut children = vec![
            code_rule(ui, page, auto_key, auto_on)?,
            code_rule(ui, page, top_key, top_on)?,
        ];
        if general.scheme() == Scheme::Off {
            children.push(code_rule(ui, page, "clear_on_empty", entry.clear_on_empty)?);
        }
        children.push(code_rule(ui, page, "show_code", entry.show_code)?);
        Ok(children)
    })
}

/// 键位提示（双拼键位、五笔字根图）：什么时候弹出、键盘大小、窗口透明度（关着时后两项不能调）。
fn key_hint(ui: &mut Ui<Message>, page: &Page) -> Result<Branch, RenderError> {
    let theme = &page.theme;
    let general = &page.settings.config.general;
    let names: Vec<&str> = KeyHintMode::ALL.iter().map(|mode| mode.label()).collect();
    let control = select(
        ui,
        page,
        Popup::KeyHint,
        (general.key_hint.label(), &names),
        120.0,
        false,
    )?;
    let mode = SettingRow::new(tr("input.key_hint"))
        .info(tr("input.key_hint_info"))
        .control(control)
        .build(ui, theme)?;
    let off = general.key_hint == KeyHintMode::Off;
    branch(ui, page, "key-hint", mode, |ui| {
        let size = percent_slider(
            ui,
            page,
            (tr("input.key_hint_size"), ("general", "key_hint_size")),
            general.key_hint_size(),
            (60.0, 150.0),
            off,
        )?;
        let opacity = percent_slider(
            ui,
            page,
            (
                tr("input.key_hint_opacity"),
                ("general", "key_hint_opacity"),
            ),
            general.key_hint_opacity(),
            (30.0, 100.0),
            off,
        )?;
        Ok(vec![size, opacity])
    })
}

/// 辅码：开关、显示、触发键，再一组码表（随包的、导入的、导入按钮）。
fn aux_code(ui: &mut Ui<Message>, page: &Page) -> Result<Vec<NodeId>, RenderError> {
    let theme = &page.theme;
    let config = &page.settings.config;
    let general = &config.general;
    let mut out = Vec::new();
    let aux = &config.aux_code;
    let enabled = toggle_info(
        ui,
        page,
        tr("input.aux_enabled"),
        Some(tr("input.aux_enabled_info")),
        ("aux_code", "enabled"),
        aux.enabled,
        false,
    )?;
    let direct = general.aux_code_mode() == qingjian_core::AuxCodeMode::Direct;
    let rows = vec![branch(ui, page, "aux", enabled, |ui| {
        let mut children = vec![
            aux_mode(ui, page)?,
            toggle_with(
                ui,
                page,
                tr("input.aux_show"),
                ("general", "aux_code_show"),
                general.aux_code_show,
                !aux.enabled,
            )?,
            toggle_info(
                ui,
                page,
                tr("input.aux_weighting"),
                Some(tr("input.aux_weighting_info")),
                ("general", "aux_code_weighting"),
                general.aux_code_weighting,
                !aux.enabled,
            )?,
        ];
        if !direct {
            children.push(toggle_with(
                ui,
                page,
                tr("input.aux_keep_empty"),
                ("general", "aux_code_keep_empty"),
                general.aux_code_keep_empty,
                !aux.enabled,
            )?);
        }
        children.push(aux_scheme(ui, page)?);
        if direct {
            children.push(shortcuts::recorder(
                ui,
                page,
                Shortcut::AuxCodeGatherKey,
                Some(tr("input.aux_gather_key_info")),
                !aux.enabled,
            )?);
        } else {
            children.push(shortcuts::recorder(
                ui,
                page,
                Shortcut::AuxCodeKey,
                Some(tr("input.aux_key_info")),
                !aux.enabled,
            )?);
        }
        Ok(children)
    })?];
    out.push(section_title(ui, theme, tr("input.section_aux"))?);
    out.push(nested(ui, page, rows)?);

    let code_count = page.settings.library.aux_options().len();
    let code_summary = tr_args(
        "words.code_count",
        &[("n", &group_digits(code_count as u64))],
    );
    let codes_link = SettingRow::new(tr("words.codes"))
        .detail(tr("words.codes_info"))
        .unsearchable()
        .build_link(ui, theme, &code_summary, Message::Page(PageId::Codes))?;
    out.push(group(ui, theme, &[codes_link])?);
    Ok(out)
}

/// 辅码输入模式：引导键模式或双拼万象式直接辅码（全拼自动回退引导键）。
fn aux_mode(ui: &mut Ui<Message>, page: &Page) -> Result<NodeId, RenderError> {
    let aux = &page.settings.config.aux_code;
    let current = match page.settings.config.general.aux_code_mode() {
        qingjian_core::AuxCodeMode::Trigger => tr("input.aux_mode_trigger"),
        qingjian_core::AuxCodeMode::Direct => tr("input.aux_mode_direct"),
    };
    let names = [tr("input.aux_mode_trigger"), tr("input.aux_mode_direct")];
    let control = select(
        ui,
        page,
        Popup::AuxMode,
        (current, &names),
        160.0,
        !aux.enabled,
    )?;
    SettingRow::new(tr("input.aux_mode"))
        .info(tr("input.aux_mode_info"))
        .control(control)
        .build(ui, &page.theme)
}

/// 同一时间只用一套辅码：下拉框里列随包的、导入的与方案，选的没了时显示输入法实际退回的那套。
fn aux_scheme(ui: &mut Ui<Message>, page: &Page) -> Result<NodeId, RenderError> {
    let aux = &page.settings.config.aux_code;
    let options = page.settings.library.aux_options();
    let names: Vec<&str> = options.iter().map(|entry| entry.name.as_str()).collect();
    let current = aux
        .pick(options.iter().map(|entry| entry.stem.as_str()))
        .and_then(|id| options.iter().find(|entry| entry.stem == id))
        .map_or_else(
            || tr("input.no_code_table").to_owned(),
            |entry| entry.name.clone(),
        );
    let control = select(
        ui,
        page,
        Popup::AuxScheme,
        (&current, &names),
        160.0,
        !aux.enabled || options.is_empty(),
    )?;
    SettingRow::new(tr("input.aux_scheme"))
        .control(control)
        .build(ui, &page.theme)
}

/// 内置规则与自定义规则的勾选排成三列；自定义的勾掉是记进 `custom_off`，规则本身还在。
fn fuzzy(ui: &mut Ui<Message>, page: &Page, disabled: bool) -> Result<NodeId, RenderError> {
    let rules = &page.settings.config.fuzzy;
    let mut boxes = Vec::new();
    for key in FuzzyRules::NAMES {
        let on = rules.is_on(key);
        let checkbox = Checkbox::new(on, &FuzzyRules::label(key))
            .disabled(disabled)
            .build(
                ui,
                &page.theme,
                ("fuzzy", key),
                Message::set("fuzzy", key, !on),
            )?;
        boxes.push(checkbox);
    }
    for rule in &rules.custom {
        let on = !rules.custom_off.contains(rule);
        let off: Vec<&String> = if on {
            rules.custom_off.iter().chain([rule]).collect()
        } else {
            rules.custom_off.iter().filter(|r| *r != rule).collect()
        };
        let checkbox = Checkbox::new(on, &FuzzyRules::label(rule))
            .disabled(disabled)
            .build(
                ui,
                &page.theme,
                ("fuzzy-custom", rule.as_str()),
                Message::set("fuzzy", "custom_off", toml_edit::Array::from_iter(off)),
            )?;
        boxes.push(checkbox);
    }
    let mut cells = Vec::new();
    for checkbox in boxes {
        cells.push(ui.scene().node(
            Style {
                size: Size {
                    width: Dimension::percent(1.0 / 3.0),
                    height: Dimension::auto(),
                },
                ..Style::default()
            },
            Visual::Group,
            &[checkbox],
        )?);
    }
    let gap = LengthPercentage::length(page.px(14.0));
    ui.scene().node(
        Style {
            flex_direction: FlexDirection::Row,
            flex_wrap: FlexWrap::Wrap,
            gap: Size {
                width: LengthPercentage::length(0.0),
                height: gap,
            },
            padding: Rect {
                top: gap,
                bottom: gap,
                ..Rect::zero()
            },
            ..Style::default()
        },
        Visual::Group,
        &cells,
    )
}

/// 自定义模糊音：几条 `音=音` 空格隔开，回车或失焦存；认不出的在下面提示。
fn fuzzy_custom(ui: &mut Ui<Message>, page: &Page) -> Result<NodeId, RenderError> {
    let id = FieldId::FuzzyCustom;
    let row = SettingRow::new(tr("input.fuzzy_custom")).info(tr("input.fuzzy_custom_info"));
    let Some(edit) = page.settings.fields.get(&id) else {
        return row.build(ui, &page.theme);
    };
    let input = TextField::new(edit)
        .placeholder("ian=iang fa=hua")
        .width(FUZZY_CUSTOM_WIDTH)
        .build(
            ui,
            &page.theme,
            ("field", id),
            move |edit| Message::Edit(id, edit),
            Some(Message::Commit(id)),
            Some(Message::Cancel(id)),
        )?;
    with_notice(ui, page, row.control(input), "fuzzy-custom")
}

/// 当前形码方案的一条按键规则开关，写进 `[code.<id>]`。
fn code_rule(
    ui: &mut Ui<Message>,
    page: &Page,
    key: &'static str,
    on: bool,
) -> Result<NodeId, RenderError> {
    let switch = switch(page, on).build(
        ui,
        &page.theme,
        ("code", key),
        Message::SetCodeRule(key, !on),
    )?;
    let (title, info) = match key {
        "mixed_auto_commit" => (
            "input.mixed_auto_commit",
            Some("input.mixed_auto_commit_info"),
        ),
        "mixed_top" => ("input.mixed_top", Some("input.mixed_top_info")),
        "clear_on_empty" => ("input.clear_on_empty", Some("input.clear_on_empty_info")),
        "show_code" => ("input.show_code", Some("input.show_code_info")),
        "auto_commit" => ("input.auto_commit", None),
        _ => ("input.top", None),
    };
    let mut row = SettingRow::new(tr(title)).control(switch);
    if let Some(info) = info {
        row = row.info(tr(info));
    }
    row.build(ui, &page.theme)
}
