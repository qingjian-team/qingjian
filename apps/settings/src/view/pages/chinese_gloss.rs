//! 「词库与短语 › 中文释义」页：虚拟滚动双列数据表格，支持行内双击 / 新增编辑、搜索、50 步撤销与 TSV 导入导出。

use bamboo_slip::taffy::{AlignItems, FlexDirection, NodeId, Style};
use bamboo_slip::{
    Button, CommandBar, CommandBarLabels, DataTable, FieldActions, Look, RenderError, RowMeta,
    TableColumn, TableEvent, TableLabels, TextField, Ui, Visual, table_cell, table_row_key,
};

use crate::i18n::{tr, tr_args};
use crate::message::{FieldId, Message, Popup};
use crate::settings::gloss::GlossColumn;
use crate::stats::group_digits;
use crate::view::Page;
use crate::view::parts::dialogs::confirm_danger;
use crate::view::parts::menus::{anchor, field_context_menu};
use crate::view::parts::search_box::search_box;

pub fn chinese_gloss(ui: &mut Ui<Message>, page: &Page) -> Result<Vec<NodeId>, RenderError> {
    let theme = &page.theme;
    let settings = page.settings;
    let entries = &settings.chinese_gloss_entries;
    let mut out = Vec::new();

    if !page.expand_all {
        let matched = settings.matching_gloss_indices();
        let ids = settings.matching_gloss_ids(&matched);
        let adding_new = settings
            .gloss_edit
            .as_ref()
            .is_some_and(|e| e.index.is_none());
        let selected_count = settings.gloss_table.selected_count(&ids);
        let selected_text = tr_args(
            "table.selected",
            &[("n", &group_digits(selected_count as u64))],
        );

        out.push(top_bar(ui, page, selected_count, &selected_text)?);

        let query_empty = settings
            .fields
            .get(&FieldId::GlossSearch)
            .map(|e| e.text().trim().is_empty())
            .unwrap_or(true);
        let status = if query_empty {
            tr_args(
                "common.count",
                &[("n", &group_digits(entries.len() as u64))],
            )
        } else {
            tr_args(
                "common.found",
                &[
                    ("n", &group_digits(matched.len() as u64)),
                    ("total", &group_digits(entries.len() as u64)),
                ],
            )
        };
        let inline_error = settings
            .gloss_edit
            .as_ref()
            .and_then(|e| e.error.as_deref());
        let notice = inline_error.or_else(|| settings.gloss_undo.notice());
        let columns = [
            TableColumn::fixed(tr("gloss.word"), 140.0),
            TableColumn::flex(tr("gloss.text"), 1.0),
        ];
        let labels = TableLabels {
            empty: if query_empty {
                tr("gloss.empty")
            } else {
                tr("gloss.no_match")
            },
            status: &status,
            notice,
            notice_separator: tr("common.notice_separator"),
            undo: tr("common.undo"),
            selected_count: &selected_text,
            enable: tr("table.enable"),
            disable: tr("table.disable"),
            delete: tr("common.delete"),
            enable_column: tr("table.enable"),
        };
        let total_rows = matched.len() + usize::from(adding_new);
        let edit_id = settings.gloss_edit.as_ref().map(|e| e.id);
        let table = DataTable::new(
            total_rows,
            &columns,
            &settings.gloss_table,
            selected_count,
            labels,
        )
        .editable_rows(true)
        .notice_first(inline_error.is_some())
        .undo_offered(inline_error.is_none() && settings.gloss_undo.offered())
        .width(page.content_width / page.scale)
        .min_rows(if theme.look == Look::Mac { 8 } else { 7 })
        .build(
            ui,
            theme,
            "gloss-table",
            Message::GlossTable,
            |vis| {
                if adding_new && vis == 0 {
                    RowMeta::new(0, true)
                } else {
                    let m = vis - usize::from(adding_new);
                    RowMeta::new(ids[m], true)
                }
            },
            |ui, vis, meta, _selected| {
                if edit_id == Some(meta.id)
                    && let (Some(word_edit), Some(text_edit)) = (
                        settings.fields.get(&FieldId::GlossWord),
                        settings.fields.get(&FieldId::GlossText),
                    )
                {
                    let focus = |column: GlossColumn| {
                        settings
                            .gloss_edit
                            .as_ref()
                            .filter(|edit| edit.focus == column)
                            .map(|edit| edit.focus_epoch)
                    };
                    let row = table_row_key(ui, meta.id);
                    let actions = FieldActions {
                        enter: Some(Message::CommitGlossInline),
                        leave: Some(Message::LeaveGlossInline),
                        cancel: Some(Message::CancelGlossInline),
                    };
                    let word_input = TextField::new(word_edit)
                        .context_menu(field_context_menu(FieldId::GlossWord))
                        .stretch()
                        .autofocus_at(focus(GlossColumn::Word))
                        .blur_scope(row)
                        .placeholder(tr("gloss.word"))
                        .build_with(
                            ui,
                            theme,
                            ("gloss-inline-word", meta.id),
                            |e| Message::Edit(FieldId::GlossWord, e),
                            actions.clone(),
                        )?;
                    let text_input = TextField::new(text_edit)
                        .context_menu(field_context_menu(FieldId::GlossText))
                        .stretch()
                        .autofocus_at(focus(GlossColumn::Text))
                        .blur_scope(row)
                        .placeholder(tr("gloss.text"))
                        .build_with(
                            ui,
                            theme,
                            ("gloss-inline-text", meta.id),
                            |e| Message::Edit(FieldId::GlossText, e),
                            actions,
                        )?;
                    return Ok(vec![word_input, text_input]);
                }
                let m = vis - usize::from(adding_new);
                let (word, gloss) = &entries[matched[m]];
                Ok(vec![
                    table_cell(ui, theme, word, false, false)?,
                    table_cell(ui, theme, gloss, true, false)?,
                ])
            },
        )?;
        out.push(table);
    }

    if let Some(deleting) = &settings.gloss_delete_confirm {
        let title = tr_args(
            "table.delete_title",
            &[("n", &group_digits(deleting.len() as u64))],
        );
        confirm_danger(
            ui,
            page,
            "gloss-delete-confirm",
            &title,
            tr("table.delete_info"),
            tr("common.delete"),
            Message::ConfirmDeleteGloss,
            Message::CancelDeleteGloss,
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
    let search = search_box(ui, page, FieldId::GlossSearch, tr("gloss.search"))?;
    if theme.look == Look::Mac {
        let add = Button::new(tr("common.new")).build(
            ui,
            theme,
            "add-chinese-gloss",
            Message::AddGlossInline,
        )?;
        let more = Button::new("⋯").build(
            ui,
            theme,
            anchor(Popup::ChineseGlossTransfer),
            Message::OpenMenu(Popup::ChineseGlossTransfer),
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

    let add = Button::new(tr("common.new")).primary().build(
        ui,
        theme,
        "add-chinese-gloss",
        Message::AddGlossInline,
    )?;
    let import = Button::new(tr("common.import")).build(
        ui,
        theme,
        "import-gloss",
        Message::ImportChineseGloss,
    )?;
    let export = Button::new(tr("common.export")).build(
        ui,
        theme,
        "export-gloss",
        Message::ExportChineseGloss,
    )?;
    let tools: Vec<NodeId> = search.into_iter().collect();
    CommandBar::new(
        selected_count,
        false,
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
        None,
        Message::GlossTable(TableEvent::DeleteSelected),
        Message::GlossTable(TableEvent::ClearSelection),
    )
}
