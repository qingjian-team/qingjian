//! 「自定义短语」页：按平台原生设置规范组织：
//! - 顶部搜索与操作栏：带放大镜的搜索框、按平台分流的查找方式（macOS / 竹青为分段控件，Windows 11 为下拉框）、
//!   「新增…」主按钮与「⋯」更多菜单（收起导入 / 导出）；
//! - 主体为分页标准设置行（[`SettingRow`]，每页 50 条）：标题展示「编码 → 正文」，灰字副标题用 `·` 串起候选位置、权重与释义，
//!   右侧对齐「编辑」与系统开关（Windows 自动带「开 / 关」）；
//! - 新增 / 编辑弹窗按平台分流：macOS / 竹青走系统设置 Sheet 的分组 `SettingRow` 左右排布，Windows 11 走 WinUI `ContentDialog`
//!   的标签在上排布；候选位置与权重均使用支持直输的可编辑 [`Stepper`]。

use std::sync::Arc;

use bamboo_slip::taffy::{
    AlignItems, Dimension, FlexDirection, LengthPercentageAuto, NodeId, Rect, Size, Style,
};
use bamboo_slip::{
    Button, Dialog, FieldActions, Look, RenderError, SettingRow, Stepper, StepperActions,
    TextField, Ui, Visual, group, paragraph, section_title,
};
use qingjian_core::custom_phrase::{POSITIONS, WEIGHTS};

use crate::i18n::{tr, tr_args};
use crate::message::{FieldId, Message, PhraseSearchMode, Popup};
use crate::settings::phrases::PHRASE_PAGE_SIZE;
use crate::stats::group_digits;
use crate::support::Feature;
use crate::view::Page;
use crate::view::icons::Glyph;
use crate::view::parts::controls::{pick, switch, toggle_info};
use crate::view::parts::menus::anchor;

/// 正文在列表标题里最多显示几个字。
const PREVIEW: usize = 26;

/// 注释在副标题里最多显示几个字。
const COMMENT_PREVIEW: usize = 34;

/// 对话框宽度（点）。
const DIALOG_WIDTH: f32 = 500.0;

pub fn phrases(ui: &mut Ui<Message>, page: &Page) -> Result<Vec<NodeId>, RenderError> {
    let theme = &page.theme;
    let config = &page.settings.config;
    let mut out = Vec::new();

    // 1. 顶部搜索与操作栏
    out.push(toolbar(ui, page)?);
    if let Some((owner, text)) = &page.settings.notice
        && matches!(*owner, "phrases" | "phrases-transfer")
    {
        out.push(paragraph(ui, theme, text, None)?);
    }

    // 2. 分页短语列表（离屏建全局搜索索引 `expand_all` 时跳过数据行，避免扫描海量条目）
    if !page.expand_all {
        let total = config.custom_phrases.len();
        let matched = page.settings.matching_phrase_indices();
        let query_empty = page
            .settings
            .fields
            .get(&FieldId::PhraseSearch)
            .map(|edit| edit.text().trim().is_empty())
            .unwrap_or(true);
        let heading = if query_empty {
            tr_args("phrases.list_count", &[("n", &group_digits(total as u64))])
        } else {
            tr_args(
                "phrases.matched_count",
                &[
                    ("matched", &group_digits(matched.len() as u64)),
                    ("total", &group_digits(total as u64)),
                ],
            )
        };
        out.push(section_title(ui, theme, &heading)?);

        let pages = matched.len().div_ceil(PHRASE_PAGE_SIZE).max(1);
        let current = page.settings.phrase_page.min(pages - 1);
        let mut rows = Vec::new();
        for &index in matched
            .iter()
            .skip(current * PHRASE_PAGE_SIZE)
            .take(PHRASE_PAGE_SIZE)
        {
            if let Some(phrase) = config.custom_phrases.get(index) {
                rows.push(phrase_row(ui, page, index, phrase)?);
            }
        }
        if rows.is_empty() {
            let empty = if query_empty {
                tr("phrases.empty_list")
            } else {
                tr("phrases.no_match")
            };
            rows.push(SettingRow::new(empty).build(ui, theme)?);
        }
        if pages > 1 {
            rows.push(pager(ui, page, current, pages)?);
        }
        out.push(group(ui, theme, &rows)?);
    }

    // 3. 系统文本替换放页面底部
    if Feature::SystemTextReplacements.here() {
        let replacements = toggle_info(
            ui,
            page,
            tr("phrases.system_replacements"),
            Some(tr("phrases.system_replacements_info")),
            ("general", "system_text_replacements"),
            config.general.system_text_replacements,
            false,
        )?;
        out.push(section_title(ui, theme, tr("phrases.section_system"))?);
        out.push(group(ui, theme, &[replacements])?);
    }

    if page.settings.phrase.is_some() {
        editor(ui, page)?;
    }
    Ok(out)
}

/// 顶部搜索与操作栏：
/// 左侧自适应宽度的放大镜搜索框；右侧按平台分流的查找方式（macOS/竹青分段、Windows 下拉框）+「新增…」+「⋯」。
fn toolbar(ui: &mut Ui<Message>, page: &Page) -> Result<NodeId, RenderError> {
    let theme = &page.theme;
    let mut children = Vec::new();
    if let Some(edit) = page.settings.fields.get(&FieldId::PhraseSearch) {
        let id = FieldId::PhraseSearch;
        let mut field = TextField::new(edit)
            .placeholder(tr("phrases.search_placeholder"))
            .icon(Arc::new(Glyph::Search))
            .stretch();
        if theme.look != Look::Fluent {
            field = field.filled();
        }
        let input = field.build(
            ui,
            theme,
            ("field", id),
            move |edit| Message::Edit(id, edit),
            None,
            Some(Message::Cancel(id)),
        )?;
        let search_box = ui.scene().node(
            Style {
                flex_direction: FlexDirection::Column,
                flex_grow: 1.0,
                flex_shrink: 1.0,
                min_size: Size {
                    width: LengthPercentageAuto::length(0.0),
                    height: LengthPercentageAuto::auto(),
                },
                ..Style::default()
            },
            Visual::Group,
            &[input],
        )?;
        children.push(search_box);
    }

    let mode_labels = [
        tr("phrases.search_mode_fuzzy"),
        tr("phrases.search_mode_exact"),
    ];
    let mode_index = PhraseSearchMode::ALL
        .iter()
        .position(|&m| m == page.settings.phrase_search_mode)
        .unwrap_or(0);
    let mode = pick(
        ui,
        page,
        "phrase-search-mode",
        (&mode_labels, mode_index),
        false,
        |index| Message::PhraseSearchMode(PhraseSearchMode::ALL[index]),
    )?;
    let add = Button::new(tr("phrases.add")).primary().build(
        ui,
        theme,
        "add-phrase",
        Message::OpenPhrase(None),
    )?;
    let more = Button::new("⋯").build(
        ui,
        theme,
        anchor(Popup::PhrasesTransfer),
        Message::OpenMenu(Popup::PhrasesTransfer),
    )?;
    let actions = ui.scene().node(
        Style {
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::CENTER,
            gap: page.gap(8.0),
            flex_shrink: 0.0,
            ..Style::default()
        },
        Visual::Group,
        &[mode, add, more],
    )?;
    children.push(actions);

    ui.scene().node(
        Style {
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::CENTER,
            gap: page.gap(10.0),
            ..Style::default()
        },
        Visual::Group,
        &children,
    )
}

fn pager(
    ui: &mut Ui<Message>,
    page: &Page,
    current: usize,
    pages: usize,
) -> Result<NodeId, RenderError> {
    let theme = &page.theme;
    let prev = Button::new(tr("vocabulary.previous"))
        .disabled(current == 0)
        .build(
            ui,
            theme,
            "phrase-prev-page",
            Message::PhrasePage(current.saturating_sub(1)),
        )?;
    let next = Button::new(tr("vocabulary.next"))
        .disabled(current + 1 >= pages)
        .build(
            ui,
            theme,
            "phrase-next-page",
            Message::PhrasePage((current + 1).min(pages - 1)),
        )?;
    let controls = ui.scene().node(
        Style {
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::CENTER,
            gap: page.gap(8.0),
            ..Style::default()
        },
        Visual::Group,
        &[prev, next],
    )?;
    let label = tr_args(
        "vocabulary.page",
        &[("current", &(current + 1)), ("total", &pages)],
    );
    SettingRow::new(&label).control(controls).build(ui, theme)
}

/// 标准系统设置行：标题「编码 → 正文」，灰字副标题用 `·` 串起候选位置、权重与释义；
/// 右侧对齐「编辑」按钮与原生开关（与全页其他开关对齐同一条右边缘）。
fn phrase_row(
    ui: &mut Ui<Message>,
    page: &Page,
    index: usize,
    phrase: &qingjian_core::CustomPhrase,
) -> Result<NodeId, RenderError> {
    let theme = &page.theme;
    let title = format!("{}  →  {}", phrase.code, preview(&phrase.text, PREVIEW));
    let mut parts = Vec::new();
    if let Some(pos) = phrase.position {
        parts.push(tr_args("phrases.position_value", &[("pos", &pos)]));
    }
    parts.push(tr_args(
        "phrases.weight_value",
        &[("weight", &phrase.weight)],
    ));
    if let Some(comment) = &phrase.comment {
        parts.push(preview(comment, COMMENT_PREVIEW));
    }
    let detail = parts.join(" · ");

    let edit = Button::new(tr("phrases.edit")).build(
        ui,
        theme,
        ("phrase-edit", index),
        Message::OpenPhrase(Some(index)),
    )?;
    let toggle = switch(page, phrase.enabled).build(
        ui,
        theme,
        ("phrase-on", index),
        Message::TogglePhrase(index),
    )?;
    let controls = ui.scene().node(
        Style {
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::CENTER,
            gap: page.gap(12.0),
            flex_shrink: 0.0,
            ..Style::default()
        },
        Visual::Group,
        &[edit, toggle],
    )?;

    let row_id = format!("phrase-{index}");
    SettingRow::new(&title)
        .id(&row_id)
        .detail(&detail)
        .control(controls)
        .build(ui, theme)
}

/// 弹窗里「小标题 + 输入控件」的竖排块（Windows Fluent ContentDialog 用）。
fn field_block(
    ui: &mut Ui<Message>,
    page: &Page,
    label: &str,
    hint: Option<&str>,
    control: NodeId,
) -> Result<NodeId, RenderError> {
    let theme = &page.theme;
    let title = ui.scene().node(
        Style::default(),
        Visual::Text {
            text: label.to_owned(),
            style: theme.text(theme.small, 600, theme.colors.text),
        },
        &[],
    )?;
    let mut items = vec![title, control];
    if let Some(hint) = hint {
        items.push(small(ui, page, hint)?);
    }
    ui.scene().node(
        Style {
            flex_direction: FlexDirection::Column,
            gap: page.gap(5.0),
            flex_grow: 1.0,
            flex_shrink: 1.0,
            ..Style::default()
        },
        Visual::Group,
        &items,
    )
}

/// 新增 / 编辑对话框：macOS / 竹青走系统设置 Sheet 的分组 `SettingRow`，Windows 走 WinUI `ContentDialog`。
fn editor(ui: &mut Ui<Message>, page: &Page) -> Result<(), RenderError> {
    let theme = &page.theme;
    let Some(editor) = &page.settings.phrase else {
        return Ok(());
    };
    let fields = &page.settings.fields;
    let (Some(code), Some(weight), Some(position), Some(comment), Some(text)) = (
        fields.get(&FieldId::PhraseCode),
        fields.get(&FieldId::PhraseWeight),
        fields.get(&FieldId::PhrasePosition),
        fields.get(&FieldId::PhraseComment),
        fields.get(&FieldId::PhraseText),
    ) else {
        return Ok(());
    };
    let full_width = DIALOG_WIDTH - 40.0;

    let title = ui.scene().node(
        Style::default(),
        Visual::Text {
            text: if editor.index.is_some() {
                tr("phrases.edit_phrase")
            } else {
                tr("phrases.new_phrase")
            }
            .to_owned(),
            style: theme.text(theme.font.size + 2.0, 600, theme.colors.text),
        },
        &[],
    )?;

    let pos_text = position.text().trim();
    let (pos_can_dec, pos_can_inc) = if pos_text.is_empty() {
        (false, true)
    } else if let Ok(p) = pos_text.parse::<usize>() {
        (true, p < *POSITIONS.end())
    } else {
        (true, true)
    };
    let weight_parsed = weight.text().trim().parse::<u32>().ok();
    let weight_can_dec = weight_parsed.is_none_or(|w| w > *WEIGHTS.start());
    let weight_can_inc = weight_parsed.is_none_or(|w| w < *WEIGHTS.end());

    let mut children = vec![title];
    if theme.look == Look::Fluent {
        // Windows 11 ContentDialog：标签在控件上方，候选位置与权重并排
        let half_width = (full_width - 12.0) / 2.0;
        let code_input = TextField::new(code)
            .placeholder(tr("phrases.code_placeholder"))
            .width(full_width)
            .build(
                ui,
                theme,
                "phrase-code",
                |edit| Message::Edit(FieldId::PhraseCode, edit),
                None,
                Some(Message::ClosePhrase),
            )?;
        let pos_input = Stepper::new(pos_text)
            .placeholder(tr("phrases.position_placeholder"))
            .width(half_width)
            .limits(pos_can_dec, pos_can_inc)
            .editable(true)
            .build_editable(
                ui,
                theme,
                "phrase-position",
                position,
                |edit| Message::Edit(FieldId::PhrasePosition, edit),
                StepperActions {
                    decrease: Message::StepPhrasePosition(-1),
                    increase: Message::StepPhrasePosition(1),
                    field: FieldActions {
                        enter: None,
                        leave: None,
                        cancel: Some(Message::ClosePhrase),
                    },
                },
            )?;
        let weight_input = Stepper::new(weight.text())
            .placeholder("1–999")
            .width(half_width)
            .limits(weight_can_dec, weight_can_inc)
            .editable(true)
            .build_editable(
                ui,
                theme,
                "phrase-weight",
                weight,
                |edit| Message::Edit(FieldId::PhraseWeight, edit),
                StepperActions {
                    decrease: Message::StepPhraseWeight(-1),
                    increase: Message::StepPhraseWeight(1),
                    field: FieldActions {
                        enter: None,
                        leave: None,
                        cancel: Some(Message::ClosePhrase),
                    },
                },
            )?;
        let pos_block = field_block(ui, page, tr("phrases.position"), None, pos_input)?;
        let weight_block = field_block(ui, page, tr("phrases.weight"), None, weight_input)?;
        let pos_weight_row = ui.scene().node(
            Style {
                flex_direction: FlexDirection::Row,
                align_items: AlignItems::FLEX_START,
                gap: page.gap(12.0),
                ..Style::default()
            },
            Visual::Group,
            &[pos_block, weight_block],
        )?;
        let content_input = TextField::new(text)
            .placeholder(tr("phrases.text_placeholder_time"))
            .width(full_width)
            .rows(3)
            .max_rows(8)
            .build(
                ui,
                theme,
                "phrase-text",
                |edit| Message::Edit(FieldId::PhraseText, edit),
                None,
                Some(Message::ClosePhrase),
            )?;
        let comment_input = TextField::new(comment)
            .placeholder(tr("phrases.comment_placeholder"))
            .width(full_width)
            .build(
                ui,
                theme,
                "phrase-comment",
                |edit| Message::Edit(FieldId::PhraseComment, edit),
                None,
                Some(Message::ClosePhrase),
            )?;
        children.push(field_block(ui, page, tr("phrases.code"), None, code_input)?);
        children.push(pos_weight_row);
        children.push(field_block(
            ui,
            page,
            tr("phrases.content"),
            None,
            content_input,
        )?);
        children.push(field_block(
            ui,
            page,
            tr("phrases.comment"),
            Some(tr("phrases.comment_info")),
            comment_input,
        )?);
    } else {
        // macOS / 竹青系统设置 Sheet：分组 SettingRow 左右排布 + 下方多行正文框
        let control_width = 220.0;
        let stepper_width = control_width;
        let code_input = TextField::new(code)
            .placeholder(tr("phrases.code_placeholder"))
            .width(control_width)
            .build(
                ui,
                theme,
                "phrase-code",
                |edit| Message::Edit(FieldId::PhraseCode, edit),
                None,
                Some(Message::ClosePhrase),
            )?;
        let pos_input = Stepper::new(pos_text)
            .placeholder(tr("phrases.position_placeholder"))
            .width(stepper_width)
            .limits(pos_can_dec, pos_can_inc)
            .editable(true)
            .build_editable(
                ui,
                theme,
                "phrase-position",
                position,
                |edit| Message::Edit(FieldId::PhrasePosition, edit),
                StepperActions {
                    decrease: Message::StepPhrasePosition(-1),
                    increase: Message::StepPhrasePosition(1),
                    field: FieldActions {
                        enter: None,
                        leave: None,
                        cancel: Some(Message::ClosePhrase),
                    },
                },
            )?;
        let weight_input = Stepper::new(weight.text())
            .placeholder("1–999")
            .width(stepper_width)
            .limits(weight_can_dec, weight_can_inc)
            .editable(true)
            .build_editable(
                ui,
                theme,
                "phrase-weight",
                weight,
                |edit| Message::Edit(FieldId::PhraseWeight, edit),
                StepperActions {
                    decrease: Message::StepPhraseWeight(-1),
                    increase: Message::StepPhraseWeight(1),
                    field: FieldActions {
                        enter: None,
                        leave: None,
                        cancel: Some(Message::ClosePhrase),
                    },
                },
            )?;
        let comment_input = TextField::new(comment)
            .placeholder(tr("phrases.comment_placeholder"))
            .width(control_width)
            .build(
                ui,
                theme,
                "phrase-comment",
                |edit| Message::Edit(FieldId::PhraseComment, edit),
                None,
                Some(Message::ClosePhrase),
            )?;
        let form_rows = [
            SettingRow::new(tr("phrases.code"))
                .control(code_input)
                .build(ui, theme)?,
            SettingRow::new(tr("phrases.position"))
                .info(tr("phrases.position_info"))
                .control(pos_input)
                .build(ui, theme)?,
            SettingRow::new(tr("phrases.weight"))
                .info(tr("phrases.weight_info"))
                .control(weight_input)
                .build(ui, theme)?,
            SettingRow::new(tr("phrases.comment"))
                .info(tr("phrases.comment_info"))
                .control(comment_input)
                .build(ui, theme)?,
        ];
        children.push(group(ui, theme, &form_rows)?);

        let content_input = TextField::new(text)
            .placeholder(tr("phrases.text_placeholder_time"))
            .width(full_width)
            .rows(3)
            .max_rows(8)
            .build(
                ui,
                theme,
                "phrase-text",
                |edit| Message::Edit(FieldId::PhraseText, edit),
                None,
                Some(Message::ClosePhrase),
            )?;
        children.push(field_block(
            ui,
            page,
            tr("phrases.content"),
            None,
            content_input,
        )?);
    }

    if let Some(error) = &editor.error {
        children.push(paragraph(ui, theme, error, None)?);
    }
    let mut buttons = Vec::new();
    if editor.index.is_some() {
        let delete = Button::new(if editor.confirm_delete {
            tr("phrases.delete_confirm")
        } else {
            tr("phrases.delete")
        })
        .build(ui, theme, "phrase-delete", Message::DeletePhrase)?;
        buttons.push(delete);
    }
    let spacer = ui.scene().node(
        Style {
            flex_grow: 1.0,
            size: Size {
                width: Dimension::auto(),
                height: Dimension::auto(),
            },
            ..Style::default()
        },
        Visual::Group,
        &[],
    )?;
    buttons.push(spacer);
    buttons.push(Button::new(tr("phrases.cancel")).build(
        ui,
        theme,
        "phrase-cancel",
        Message::ClosePhrase,
    )?);
    buttons.push(Button::new(tr("phrases.save")).primary().build(
        ui,
        theme,
        "phrase-save",
        Message::SavePhrase,
    )?);
    children.push(ui.scene().node(
        Style {
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::CENTER,
            gap: page.gap(8.0),
            margin: Rect {
                top: LengthPercentageAuto::length(page.px(4.0)),
                ..Rect::zero()
            },
            ..Style::default()
        },
        Visual::Group,
        &buttons,
    )?);
    let [title, body @ .., actions] = children.as_slice() else {
        return Ok(());
    };
    Dialog {
        width: DIALOG_WIDTH,
        title: *title,
        body,
        actions: *actions,
    }
    .build(ui, theme, "phrase-dialog", None, Message::ClosePhrase)
}

fn small(ui: &mut Ui<Message>, page: &Page, text: &str) -> Result<NodeId, RenderError> {
    let theme = &page.theme;
    ui.scene().node(
        Style::default(),
        Visual::Text {
            text: text.to_owned(),
            style: theme.text(theme.small, 400, theme.colors.secondary),
        },
        &[],
    )
}

/// 列表里的内容：只取第一行，太长截断。
fn preview(text: &str, max_chars: usize) -> String {
    let first = text.lines().next().unwrap_or_default();
    let more = text.contains('\n') || first.chars().count() > max_chars;
    let mut shown: String = first.chars().take(max_chars).collect();
    if more {
        shown.push('…');
    }
    shown
}
