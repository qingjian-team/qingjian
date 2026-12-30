//! 「词库与短语 › 自定义短语」页：
//! - 虚拟滚动单行数据表格（不翻页，十万条流畅滚动，撑满窗口剩余高度）；
//! - 统一搜索框（输入码完全匹配排最前）；左侧勾选选中、右侧开关启用；批量操作 macOS 在底部状态行，Windows / Linux 在顶部命令栏；
//! - 新增 / 编辑弹窗按输入码、上屏内容（日期变量写在占位文字里）、候选位置（1–9 下拉）、竞争权重（同码同位置冲突时才显示）、备注排列；
//! - 删一条直接删并支持 50 步撤销，一次删多条弹出危险确认框。

use bamboo_slip::taffy::{
    AlignItems, Dimension, FlexDirection, JustifyContent, NodeId, Size, Style,
};
use bamboo_slip::{
    Button, CommandBar, CommandBarLabels, DataTable, Dialog, FieldActions, Look, RenderError,
    RowMeta, SettingRow, Stepper, StepperActions, TableColumn, TableEvent, TableLabels, TextField,
    Ui, Visual, group, paragraph, section_title, table_cell,
};
use qingjian_core::custom_phrase::WEIGHTS;

use crate::i18n::{tr, tr_args};
use crate::message::{FieldId, Message, Popup};
use crate::stats::group_digits;
use crate::support::Feature;
use crate::view::Page;
use crate::view::parts::controls::{select, toggle_info};
use crate::view::parts::dialogs::confirm_danger;
use crate::view::parts::menus::{anchor, field_context_menu};
use crate::view::parts::search_box::search_box;

/// 编辑弹窗宽度（点）。
const DIALOG_WIDTH: f32 = 460.0;

pub fn phrases(ui: &mut Ui<Message>, page: &Page) -> Result<Vec<NodeId>, RenderError> {
    let theme = &page.theme;
    let settings = page.settings;
    let config = &settings.config;
    let mut out = Vec::new();

    if !page.expand_all {
        let matched = settings.matching_phrase_indices();
        let ids = settings.matching_phrase_ids(&matched);
        let selected_count = settings.phrase_table.selected_count(&ids);
        let selected_text = tr_args(
            "table.selected",
            &[("n", &group_digits(selected_count as u64))],
        );

        out.push(top_bar(ui, page, selected_count, &selected_text)?);

        let query_empty = settings
            .fields
            .get(&FieldId::PhraseSearch)
            .map(|e| e.text().trim().is_empty())
            .unwrap_or(true);
        let total = config.custom_phrases.len();
        let status = if query_empty {
            tr_args("common.count", &[("n", &group_digits(total as u64))])
        } else {
            tr_args(
                "common.found",
                &[
                    ("n", &group_digits(matched.len() as u64)),
                    ("total", &group_digits(total as u64)),
                ],
            )
        };
        let is_mac = theme.look == Look::Mac;
        let columns = [
            TableColumn::fixed(tr("phrases.code"), if is_mac { 72.0 } else { 88.0 }),
            TableColumn::flex(tr("phrases.column_text"), 1.0).min_width(120.0),
            TableColumn::fixed(
                tr("phrases.column_position"),
                if is_mac { 36.0 } else { 44.0 },
            )
            .hide_order(1),
            TableColumn::fixed(tr("phrases.note"), if is_mac { 112.0 } else { 120.0 })
                .hide_order(0),
        ];
        let labels = TableLabels {
            empty: if query_empty {
                tr("phrases.empty")
            } else {
                tr("phrases.no_match")
            },
            status: &status,
            notice: settings.phrase_undo.notice(),
            notice_separator: tr("common.notice_separator"),
            undo: tr("common.undo"),
            selected_count: &selected_text,
            enable: tr("table.enable"),
            disable: tr("table.disable"),
            delete: tr("common.delete"),
            enable_column: tr("table.enable"),
        };
        let table = DataTable::new(
            matched.len(),
            &columns,
            &settings.phrase_table,
            selected_count,
            labels,
        )
        .enable_column()
        .editable_rows(true)
        .undo_offered(settings.phrase_undo.offered())
        .width(page.content_width / page.scale)
        .min_rows(if theme.look == Look::Mac { 8 } else { 7 })
        .build(
            ui,
            theme,
            "phrases-table",
            Message::PhrasesTable,
            |vis| {
                let real = matched[vis];
                let id = ids[vis];
                let enabled = config.custom_phrases[real].enabled;
                RowMeta::new(id, enabled)
            },
            |ui, vis, meta, _selected| {
                let phrase = &config.custom_phrases[matched[vis]];
                let dimmed = !meta.enabled;
                let text = phrase.text.replace('\n', " ↵ ");
                let pos = phrase.position.unwrap_or(1).to_string();
                let note = phrase.comment.as_deref().unwrap_or("");
                Ok(vec![
                    table_cell(ui, theme, &phrase.code, false, dimmed)?,
                    table_cell(ui, theme, &text, false, dimmed)?,
                    table_cell(ui, theme, &pos, true, dimmed)?,
                    table_cell(ui, theme, note, true, dimmed)?,
                ])
            },
        )?;
        out.push(table);
    }

    // macOS 独有的系统文本替换开关留在页面底部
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

    if settings.phrase.is_some() {
        editor(ui, page)?;
    }
    if let Some(deleting) = &settings.phrase_delete_confirm {
        let title = tr_args(
            "table.delete_title",
            &[("n", &group_digits(deleting.len() as u64))],
        );
        confirm_danger(
            ui,
            page,
            "phrases-delete-confirm",
            &title,
            tr("table.delete_info"),
            tr("common.delete"),
            Message::ConfirmDeletePhrases,
            Message::CancelDeletePhrases,
        )?;
    }
    Ok(out)
}

fn top_bar(
    ui: &mut Ui<Message>,
    page: &Page,
    selected_count: usize,
    selected_text: &str,
) -> Result<NodeId, RenderError> {
    let theme = &page.theme;
    let search = search_box(ui, page, FieldId::PhraseSearch, tr("phrases.search"))?;
    if theme.look == Look::Mac {
        let add = Button::new(tr("phrases.add")).build(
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
        let mut children = Vec::new();
        children.extend(search);
        children.push(add);
        children.push(more);
        return ui.scene().node(
            Style {
                flex_direction: FlexDirection::Row,
                align_items: AlignItems::CENTER,
                gap: page.gap(8.0),
                flex_shrink: 0.0,
                ..Style::default()
            },
            Visual::Group,
            &children,
        );
    }

    let add = Button::new(tr("phrases.add")).primary().build(
        ui,
        theme,
        "add-phrase",
        Message::OpenPhrase(None),
    )?;
    let import = Button::new(tr("common.import")).build(
        ui,
        theme,
        "import-phrases",
        Message::ImportPhrases,
    )?;
    let export = Button::new(tr("common.export")).build(
        ui,
        theme,
        "export-phrases",
        Message::ExportPhrases,
    )?;
    let tools: Vec<NodeId> = search.into_iter().collect();
    CommandBar::new(
        selected_count,
        true,
        CommandBarLabels {
            selected_count: selected_text,
            enable: tr("table.enable"),
            disable: tr("table.disable"),
            delete: tr("common.delete"),
            clear_selection: tr("table.clear_selection"),
        },
    )
    .build(
        ui,
        theme,
        &[add, import, export],
        &tools,
        Some((
            Message::PhrasesTable(TableEvent::BatchEnable(true)),
            Message::PhrasesTable(TableEvent::BatchEnable(false)),
        )),
        Message::PhrasesTable(TableEvent::DeleteSelected),
        Message::PhrasesTable(TableEvent::ClearSelection),
    )
}

/// 新增 / 编辑短语弹窗：输入码、上屏内容（占位提示日期变量）、候选位置（1–9）、竞争时才显示的权重、备注。
fn editor(ui: &mut Ui<Message>, page: &Page) -> Result<(), RenderError> {
    let Some(editor) = page.settings.phrase.as_ref() else {
        return Ok(());
    };
    let theme = &page.theme;
    let is_mac = theme.look == Look::Mac;
    let is_edit = editor.index.is_some();
    let heading_text = if is_edit {
        tr("phrases.edit_phrase")
    } else {
        tr("phrases.new_phrase")
    };
    let heading = ui.scene().node(
        Style::default(),
        Visual::Text {
            text: heading_text.to_owned(),
            style: theme.text(if is_mac { 15.0 } else { 18.0 }, 600, theme.colors.text),
        },
        &[],
    )?;

    let code_field = text_input(
        ui,
        page,
        FieldId::PhraseCode,
        tr("phrases.code_placeholder"),
        false,
    )?;
    let text_field = text_input(
        ui,
        page,
        FieldId::PhraseText,
        tr("phrases.text_placeholder"),
        true,
    )?;
    let pos_label = editor.position.unwrap_or(1).to_string();
    let pos_options = ["1", "2", "3", "4", "5", "6", "7", "8", "9"];
    let pos_select = select(
        ui,
        page,
        Popup::PhrasePosition,
        (&pos_label, &pos_options),
        76.0,
        false,
    )?;
    let note_field = text_input(
        ui,
        page,
        FieldId::PhraseComment,
        tr("phrases.note_placeholder"),
        false,
    )?;

    let show_weight = page.settings.phrase_has_rivals(editor);
    let weight_control = if show_weight {
        let edit = page.settings.fields.get(&FieldId::PhraseWeight);
        let raw = edit.map(|e| e.text().trim()).unwrap_or("10");
        let parsed = raw.parse::<u32>().ok();
        let can_down = parsed.is_none_or(|v| v > *WEIGHTS.start());
        let can_up = parsed.is_none_or(|v| v < *WEIGHTS.end());
        let stepper = if let Some(edit) = edit {
            Stepper::new(raw)
                .editable(true)
                .limits(can_down, can_up)
                .build_editable(
                    ui,
                    theme,
                    "phrase-weight",
                    edit,
                    |e| Message::Edit(FieldId::PhraseWeight, e),
                    StepperActions {
                        decrease: Message::StepPhraseWeight(-1),
                        increase: Message::StepPhraseWeight(1),
                        field: field_actions(true),
                    },
                )?
        } else {
            Stepper::new(raw).limits(can_down, can_up).build(
                ui,
                theme,
                "phrase-weight",
                Message::StepPhraseWeight(-1),
                Message::StepPhraseWeight(1),
            )?
        };
        Some(stepper)
    } else {
        None
    };

    let mut form_rows = Vec::new();
    if is_mac {
        form_rows.push(
            SettingRow::new(tr("phrases.code"))
                .unsearchable()
                .control(code_field)
                .build(ui, theme)?,
        );
        form_rows.push(
            SettingRow::new(tr("phrases.text"))
                .unsearchable()
                .stacked()
                .control(text_field)
                .build(ui, theme)?,
        );
        form_rows.push(
            SettingRow::new(tr("phrases.position"))
                .unsearchable()
                .control(pos_select)
                .build(ui, theme)?,
        );
        if let Some(weight) = weight_control {
            form_rows.push(
                SettingRow::new(tr("phrases.weight"))
                    .info(tr("phrases.weight_info"))
                    .unsearchable()
                    .control(weight)
                    .build(ui, theme)?,
            );
        }
        form_rows.push(
            SettingRow::new(tr("phrases.note"))
                .unsearchable()
                .control(note_field)
                .build(ui, theme)?,
        );
    } else {
        form_rows.push(labeled_field(
            ui,
            page,
            tr("phrases.code"),
            None,
            code_field,
        )?);
        form_rows.push(labeled_field(
            ui,
            page,
            tr("phrases.text"),
            None,
            text_field,
        )?);
        form_rows.push(labeled_field(
            ui,
            page,
            tr("phrases.position"),
            None,
            pos_select,
        )?);
        if let Some(weight) = weight_control {
            form_rows.push(labeled_field(
                ui,
                page,
                tr("phrases.weight"),
                Some(tr("phrases.weight_info")),
                weight,
            )?);
        }
        form_rows.push(labeled_field(
            ui,
            page,
            tr("phrases.note"),
            None,
            note_field,
        )?);
    }

    let mut body = if is_mac {
        vec![group(ui, theme, &form_rows)?]
    } else {
        form_rows
    };
    if let Some(error) = &editor.error {
        body.push(paragraph(ui, theme, error, Some(theme.colors.danger))?);
    }

    let save = Button::new(tr("common.save")).primary().build(
        ui,
        theme,
        "phrase-save",
        Message::SavePhrase,
    )?;
    let cancel =
        Button::new(tr("common.cancel")).build(ui, theme, "phrase-cancel", Message::ClosePhrase)?;
    let mut actions = Vec::new();
    if is_edit {
        actions.push(Button::new(tr("common.delete")).danger().build(
            ui,
            theme,
            "phrase-delete",
            Message::DeletePhrase,
        )?);
    }
    actions.push(ui.scene().node(
        Style {
            flex_grow: 1.0,
            ..Style::default()
        },
        Visual::Group,
        &[],
    )?);
    if is_mac {
        actions.push(cancel);
        actions.push(save);
    } else {
        actions.push(save);
        actions.push(cancel);
    }
    let bar = ui.scene().node(
        Style {
            flex_direction: FlexDirection::Row,
            justify_content: JustifyContent::FLEX_END,
            align_items: AlignItems::CENTER,
            gap: page.gap(8.0),
            size: Size {
                width: Dimension::percent(1.0),
                height: Dimension::auto(),
            },
            ..Style::default()
        },
        Visual::Group,
        &actions,
    )?;
    Dialog {
        width: DIALOG_WIDTH,
        title: heading,
        body: &body,
        actions: bar,
    }
    .build(ui, theme, "phrase-editor", None, Message::ClosePhrase)
}

/// 弹窗里输入框的消息：只有单行框的回车与「保存」按钮才存，焦点离开什么都不做。
fn field_actions(single_line: bool) -> FieldActions<Message> {
    FieldActions {
        enter: single_line.then_some(Message::SavePhrase),
        leave: None,
        cancel: Some(Message::ClosePhrase),
    }
}

fn text_input(
    ui: &mut Ui<Message>,
    page: &Page,
    id: FieldId,
    placeholder: &str,
    multiline: bool,
) -> Result<NodeId, RenderError> {
    let theme = &page.theme;
    let empty = bamboo_slip::TextEdit::new(String::new());
    let edit = page.settings.fields.get(&id).unwrap_or(&empty);
    let mut field = TextField::new(edit)
        .context_menu(field_context_menu(id))
        .placeholder(placeholder);
    if multiline {
        field = field.stretch().rows(4).max_rows(12);
    } else if theme.look == Look::Mac {
        field = field.width(210.0);
    } else {
        field = field.stretch();
    }
    if id == FieldId::PhraseCode {
        field = field.autofocus();
    }
    let local = match id {
        FieldId::PhraseText => "phrase-text",
        FieldId::PhraseCode => "phrase-code",
        FieldId::PhraseComment => "phrase-comment",
        _ => "phrase-field",
    };
    field.build_with(
        ui,
        theme,
        local,
        move |edit| Message::Edit(id, edit),
        field_actions(!multiline),
    )
}

fn labeled_field(
    ui: &mut Ui<Message>,
    page: &Page,
    label_text: &str,
    info: Option<&str>,
    control: NodeId,
) -> Result<NodeId, RenderError> {
    let theme = &page.theme;
    let mut nodes = vec![ui.scene().node(
        Style::default(),
        Visual::Text {
            text: label_text.to_owned(),
            style: theme.text(theme.font.size, 400, theme.colors.text),
        },
        &[],
    )?];
    if let Some(info) = info {
        nodes.push(ui.scene().node(
            Style::default(),
            Visual::Text {
                text: info.to_owned(),
                style: theme.text(theme.small, 400, theme.colors.secondary),
            },
            &[],
        )?);
    }
    nodes.push(control);
    ui.scene().node(
        Style {
            flex_direction: FlexDirection::Column,
            gap: page.gap(4.0),
            ..Style::default()
        },
        Visual::Group,
        &nodes,
    )
}
