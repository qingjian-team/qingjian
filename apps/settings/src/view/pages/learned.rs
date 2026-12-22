//! 「输入习惯」页：展示自造词（含形码）、选过的词、英文词、降权词、纠错与已删除的联想；
//! 支持按分类筛选、搜索、单删 / 批量删除 + 50 步撤销、`.qjz` 导入导出与全部清空。

use bamboo_slip::taffy::{AlignItems, Dimension, FlexDirection, FlexWrap, NodeId, Size, Style};
use bamboo_slip::{
    Button, CommandBar, CommandBarLabels, DataTable, Link, Look, RenderError, RowMeta, TableColumn,
    TableEvent, TableLabels, Ui, Visual, paragraph, table_cell,
};
use qingjian_learning::HabitKind;

use crate::i18n::{tr, tr_args};
use crate::message::{FieldId, Message, Popup};
use crate::page_id::PageId;
use crate::settings::learned::{format_habit_day, habit_kind_label};
use crate::stats::group_digits;
use crate::view::Page;
use crate::view::parts::controls::select;
use crate::view::parts::dialogs::confirm_danger;
use crate::view::parts::menus::anchor;
use crate::view::parts::search_box::search_box;

pub fn learned(ui: &mut Ui<Message>, page: &Page) -> Result<Vec<NodeId>, RenderError> {
    let theme = &page.theme;
    let settings = page.settings;
    let total = settings.learned_entries.len();
    let visible = settings.visible_learned_indices();
    let selected_count = visible
        .iter()
        .filter(|&&idx| {
            settings
                .learned_table
                .is_selected(settings.learned_ids[idx])
        })
        .count();

    let selected_text = tr_args(
        "table.selected",
        &[("n", &group_digits(selected_count as u64))],
    );
    let mut out = Vec::new();
    out.push(toolbar(
        ui,
        page,
        selected_count,
        &selected_text,
        total == 0,
    )?);

    let columns = [
        TableColumn::flex(tr("learned.word"), 1.0).min_width(120.0),
        TableColumn::flex(tr("learned.keys"), 1.2),
        TableColumn::fixed(tr("learned.kind"), 92.0).hide_order(1),
        TableColumn::fixed(tr("learned.last"), 86.0).hide_order(0),
    ];
    let empty_text = if total == 0 {
        tr("learned.empty")
    } else {
        tr("learned.no_match")
    };
    let status_text = if visible.len() == total {
        tr_args("common.count", &[("n", &group_digits(total as u64))])
    } else {
        tr_args(
            "common.found",
            &[
                ("n", &group_digits(visible.len() as u64)),
                ("total", &group_digits(total as u64)),
            ],
        )
    };
    let labels = TableLabels {
        empty: empty_text,
        status: &status_text,
        notice: settings.learned_undo.notice(),
        notice_separator: tr("common.notice_separator"),
        undo: tr("common.undo"),
        selected_count: &selected_text,
        enable: tr("table.enable"),
        disable: tr("table.disable"),
        delete: tr("common.delete"),
        enable_column: "",
    };

    let entries = &settings.learned_entries;
    let ids = &settings.learned_ids;
    let table_node = DataTable::new(
        visible.len(),
        &columns,
        &settings.learned_table,
        selected_count,
        labels,
    )
    .editable_rows(false)
    .undo_offered(settings.learned_undo.offered())
    .width(page.content_width / page.scale)
    .min_rows(if theme.look == Look::Mac { 8 } else { 7 })
    .build(
        ui,
        theme,
        "learned-table",
        Message::LearnedTable,
        |vis_idx| RowMeta::new(ids[visible[vis_idx]], true),
        |ui, vis_idx, _meta, _selected| {
            let entry = &entries[visible[vis_idx]];
            let word = table_cell(ui, theme, &entry.word, false, false)?;
            let keys = table_cell(ui, theme, &entry.keys, true, false)?;
            let kind = table_cell(ui, theme, habit_kind_label(Some(entry.kind)), true, false)?;
            let day = table_cell(ui, theme, &format_habit_day(entry.day), true, false)?;
            Ok(vec![word, keys, kind, day])
        },
    )?;
    out.push(table_node);
    out.push(footer(ui, page)?);

    if let Some(pending) = &settings.learned_delete_confirm {
        confirm_danger(
            ui,
            page,
            "learned-delete-confirm",
            &tr_args(
                "table.delete_title",
                &[("n", &group_digits(pending.len() as u64))],
            ),
            tr("table.delete_info"),
            tr("common.delete"),
            Message::ConfirmDeleteLearned,
            Message::CancelDeleteLearned,
        )?;
    }

    if settings.learned_clear_confirm {
        confirm_danger(
            ui,
            page,
            "learned-clear-confirm",
            tr("learned.clear_title"),
            tr("learned.clear_info"),
            tr("common.clear"),
            Message::ConfirmClearLearned,
            Message::CancelClearLearned,
        )?;
    }

    Ok(out)
}

fn toolbar(
    ui: &mut Ui<Message>,
    page: &Page,
    selected_count: usize,
    selected_text: &str,
    empty: bool,
) -> Result<NodeId, RenderError> {
    let theme = &page.theme;
    let settings = page.settings;
    let search = search_box(ui, page, FieldId::LearnedSearch, tr("learned.search"))?;

    let options = settings.learned_kind_options();
    let names: Vec<&str> = options.iter().map(|&k| habit_kind_label(k)).collect();
    let current = habit_kind_label(settings.learned_filter);
    let kind_picker = select(
        ui,
        page,
        Popup::LearnedKind,
        (current, &names),
        112.0,
        false,
    )?;

    if theme.look == Look::Mac {
        let more = Button::new("⋯").build(
            ui,
            theme,
            anchor(Popup::LearnedTransfer),
            Message::OpenMenu(Popup::LearnedTransfer),
        )?;
        let mut children = Vec::new();
        children.extend(search);
        children.push(kind_picker);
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

    let import = Button::new(tr("common.import")).build(
        ui,
        theme,
        "import-learned",
        Message::ImportLearned,
    )?;
    let export = Button::new(tr("common.export")).build(
        ui,
        theme,
        "export-learned",
        Message::ExportLearned,
    )?;
    let clear = Button::new(tr("learned.clear_all")).disabled(empty).build(
        ui,
        theme,
        "clear-learned",
        Message::RequestClearLearned,
    )?;
    let tools: Vec<NodeId> = std::iter::once(kind_picker).chain(search).collect();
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
        &[import, export, clear],
        &tools,
        None,
        Message::LearnedTable(TableEvent::DeleteSelected),
        Message::LearnedTable(TableEvent::ClearSelection),
    )
}

fn footer(ui: &mut Ui<Message>, page: &Page) -> Result<NodeId, RenderError> {
    let theme = &page.theme;
    let settings = page.settings;
    if settings.learned_filter == Some(HabitKind::CloudBlocked) {
        return paragraph(
            ui,
            theme,
            tr("learned.info_cloud"),
            Some(theme.colors.secondary),
        );
    }
    let hint = format!(
        "{}{}{}",
        tr("learned.info"),
        tr("common.sentence_separator"),
        if settings.config.general.learning {
            tr("learned.turn_off")
        } else {
            tr("learned.turn_on")
        }
    );
    let text = paragraph(ui, theme, &hint, Some(theme.colors.secondary))?;
    let link = Link::new(tr("learned.open_candidates"))
        .points(theme.small)
        .build(
            ui,
            theme,
            "learned-open-candidates",
            Message::Page(PageId::Candidates),
        )?;
    ui.scene().node(
        Style {
            flex_direction: FlexDirection::Row,
            flex_wrap: FlexWrap::Wrap,
            align_items: AlignItems::CENTER,
            gap: page.gap(6.0),
            size: Size {
                width: Dimension::percent(1.0),
                height: Dimension::auto(),
            },
            ..Style::default()
        },
        Visual::Group,
        &[text, link],
    )
}
