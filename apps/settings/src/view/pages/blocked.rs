//! 「词库与短语 › 屏蔽词」页：虚拟滚动单列数据表格，支持行内双击/新增编辑、搜索、50 步撤销、以及 `.tsv` / `.txt` 导入导出。

use bamboo_slip::taffy::{AlignItems, FlexDirection, NodeId, Style};
use bamboo_slip::{
    Button, CommandBar, CommandBarLabels, DataTable, Look, RenderError, RowMeta, TableColumn,
    TableEvent, TableLabels, TextField, Ui, Visual, paragraph, table_cell, table_row_key,
};

use crate::i18n::{tr, tr_args};
use crate::message::{FieldId, Message, Popup};
use crate::stats::group_digits;
use crate::view::Page;
use crate::view::parts::dialogs::confirm_danger;
use crate::view::parts::menus::{anchor, field_context_menu};
use crate::view::parts::search_box::search_box;

/// 「匹配」一列的宽度（点）：放得下各语言里较长的那种写法。
const MATCH_WIDTH: f32 = 150.0;

fn match_label(exact: bool) -> &'static str {
    if exact {
        tr("blocked.match_exact")
    } else {
        tr("blocked.match_contains")
    }
}

pub fn blocked(ui: &mut Ui<Message>, page: &Page) -> Result<Vec<NodeId>, RenderError> {
    let theme = &page.theme;
    let settings = page.settings;
    let words = &settings.config.blocked_words;
    let mut out = Vec::new();

    if !page.expand_all {
        let matched = settings.matching_blocked_indices();
        let ids = settings.matching_blocked_ids(&matched);
        let adding_new = settings
            .blocked_edit
            .as_ref()
            .is_some_and(|e| e.index.is_none());
        let selected_count = settings.blocked_table.selected_count(&ids);
        let selected_text = tr_args(
            "table.selected",
            &[("n", &group_digits(selected_count as u64))],
        );

        out.push(top_bar(ui, page, selected_count, &selected_text)?);

        let query_empty = settings
            .fields
            .get(&FieldId::BlockedSearch)
            .map(|e| e.text().trim().is_empty())
            .unwrap_or(true);
        let status = if query_empty {
            tr_args("common.count", &[("n", &group_digits(words.len() as u64))])
        } else {
            tr_args(
                "common.found",
                &[
                    ("n", &group_digits(matched.len() as u64)),
                    ("total", &group_digits(words.len() as u64)),
                ],
            )
        };
        let inline_error = settings
            .blocked_edit
            .as_ref()
            .and_then(|e| e.error.as_deref());
        let notice = inline_error.or_else(|| settings.blocked_undo.notice());
        let columns = [
            TableColumn::flex(tr("blocked.word"), 1.0),
            TableColumn::fixed(tr("blocked.match"), MATCH_WIDTH),
        ];
        let labels = TableLabels {
            empty: if query_empty {
                tr("blocked.empty")
            } else {
                tr("blocked.no_match")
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
        let edit_id = settings.blocked_edit.as_ref().map(|e| e.id);
        let table = DataTable::new(
            total_rows,
            &columns,
            &settings.blocked_table,
            selected_count,
            labels,
        )
        .editable_rows(true)
        .notice_first(inline_error.is_some())
        .undo_offered(inline_error.is_none() && settings.blocked_undo.offered())
        .width(page.content_width / page.scale)
        .min_rows(if theme.look == Look::Mac { 8 } else { 7 })
        .build(
            ui,
            theme,
            "blocked-table",
            Message::BlockedTable,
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
                    && let Some(edit) = settings.fields.get(&FieldId::BlockedWord)
                {
                    let epoch = settings.blocked_edit.as_ref().map(|e| e.focus_epoch);
                    let input = TextField::new(edit)
                        .context_menu(field_context_menu(FieldId::BlockedWord))
                        .stretch()
                        .autofocus_at(epoch)
                        .blur_scope(table_row_key(ui, meta.id))
                        .placeholder(tr("blocked.word"))
                        .build(
                            ui,
                            theme,
                            ("blocked-inline-word", meta.id),
                            |e| Message::Edit(FieldId::BlockedWord, e),
                            Some(Message::CommitBlockedInline),
                            Some(Message::CancelBlockedInline),
                        )?;
                    let exact = settings.blocked_edit_exact();
                    return Ok(vec![
                        input,
                        table_cell(ui, theme, match_label(exact), true, false)?,
                    ]);
                }
                let m = vis - usize::from(adding_new);
                let word = &words[matched[m]];
                Ok(vec![
                    table_cell(ui, theme, &word.text, false, false)?,
                    table_cell(ui, theme, match_label(word.exact), true, false)?,
                ])
            },
        )?;
        out.push(table);
        out.push(paragraph(
            ui,
            theme,
            tr("blocked.info"),
            Some(theme.colors.secondary),
        )?);
    }

    if let Some(deleting) = &settings.blocked_delete_confirm {
        let title = tr_args(
            "table.delete_title",
            &[("n", &group_digits(deleting.len() as u64))],
        );
        confirm_danger(
            ui,
            page,
            "blocked-delete-confirm",
            &title,
            tr("table.delete_info"),
            tr("common.delete"),
            Message::ConfirmDeleteBlocked,
            Message::CancelDeleteBlocked,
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
    let search = search_box(ui, page, FieldId::BlockedSearch, tr("blocked.search"))?;
    if theme.look == Look::Mac {
        let add = Button::new(tr("common.new")).build(
            ui,
            theme,
            "add-blocked",
            Message::AddBlockedInline,
        )?;
        let more = Button::new("⋯").build(
            ui,
            theme,
            anchor(Popup::BlockedTransfer),
            Message::OpenMenu(Popup::BlockedTransfer),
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
        "add-blocked",
        Message::AddBlockedInline,
    )?;
    let import = Button::new(tr("common.import")).build(
        ui,
        theme,
        "import-blocked",
        Message::ImportBlocked,
    )?;
    let export = Button::new(tr("common.export")).build(
        ui,
        theme,
        "export-blocked",
        Message::ExportBlocked,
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
        Message::BlockedTable(TableEvent::DeleteSelected),
        Message::BlockedTable(TableEvent::ClearSelection),
    )
}
