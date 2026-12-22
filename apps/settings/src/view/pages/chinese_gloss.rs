//! 「候选 → 中文词条释义」内嵌管理子视图：
//! 与「自定义短语」保持同一套分页搜索与弹窗编辑交互，支持搜索、每页 50 条浏览、单条新增/编辑/删除、
//! 以及 `⋯` 菜单（导入、导出）与底部二次确认清空。

use std::sync::Arc;

use bamboo_slip::taffy::{
    AlignItems, Dimension, FlexDirection, LengthPercentageAuto, NodeId, Rect, Size, Style,
};
use bamboo_slip::{
    Button, Dialog, Look, RenderError, SettingRow, TextField, Ui, Visual, group, paragraph,
    section_title,
};

use crate::i18n::{tr, tr_args};
use crate::message::{FieldId, Message, Popup};
use crate::settings::gloss::GLOSS_PAGE_SIZE;
use crate::stats::group_digits;
use crate::view::Page;
use crate::view::icons::Glyph;
use crate::view::parts::menus::anchor;

/// 释义副标题在列表里最多显示几个字。
const GLOSS_PREVIEW: usize = 42;

/// 对话框宽度（点）。
const DIALOG_WIDTH: f32 = 480.0;

pub fn chinese_gloss(ui: &mut Ui<Message>, page: &Page) -> Result<Vec<NodeId>, RenderError> {
    let theme = &page.theme;
    let mut out = Vec::new();

    // 1. 顶部栏：返回 + 搜索框 + 新增 + ⋯（导入/导出）
    out.push(toolbar(ui, page)?);
    if let Some((owner, text)) = &page.settings.notice
        && *owner == "chinese-gloss"
    {
        out.push(paragraph(ui, theme, text, None)?);
    }

    // 2. 分页列表
    let total = page.settings.chinese_gloss_entries.len();
    let matched = page.settings.matching_gloss_indices();
    let query_empty = page
        .settings
        .fields
        .get(&FieldId::GlossSearch)
        .map(|edit| edit.text().trim().is_empty())
        .unwrap_or(true);
    let heading = if query_empty {
        tr_args(
            "candidates.chinese_gloss_list_count",
            &[("n", &group_digits(total as u64))],
        )
    } else {
        tr_args(
            "candidates.chinese_gloss_matched_count",
            &[
                ("matched", &group_digits(matched.len() as u64)),
                ("total", &group_digits(total as u64)),
            ],
        )
    };
    out.push(section_title(ui, theme, &heading)?);

    let pages = matched.len().div_ceil(GLOSS_PAGE_SIZE).max(1);
    let current = page.settings.chinese_gloss_page.min(pages - 1);
    let mut rows = Vec::new();
    for &index in matched
        .iter()
        .skip(current * GLOSS_PAGE_SIZE)
        .take(GLOSS_PAGE_SIZE)
    {
        if let Some((word, gloss)) = page.settings.chinese_gloss_entries.get(index) {
            rows.push(gloss_row(ui, page, index, word, gloss)?);
        }
    }
    if rows.is_empty() {
        let empty = if query_empty {
            tr("candidates.chinese_gloss_empty_list")
        } else {
            tr("candidates.chinese_gloss_no_match")
        };
        rows.push(SettingRow::new(empty).build(ui, theme)?);
    }
    if pages > 1 {
        rows.push(pager(ui, page, current, pages)?);
    }
    out.push(group(ui, theme, &rows)?);

    // 3. 清空入口放底部并二次确认，防误删大词表
    if total > 0 {
        let clear = Button::new(if page.settings.chinese_gloss_clear_armed {
            tr("candidates.chinese_gloss_clear_confirm")
        } else {
            tr("candidates.chinese_gloss_clear")
        })
        .build(ui, theme, "clear-chinese-gloss", Message::ClearChineseGloss)?;
        let row = SettingRow::new(tr("candidates.chinese_gloss_clear_section"))
            .info(tr("candidates.chinese_gloss_clear_info"))
            .control(clear)
            .build(ui, theme)?;
        out.push(group(ui, theme, &[row])?);
    }

    if page.settings.gloss_editor.is_some() {
        editor(ui, page)?;
    }
    Ok(out)
}

fn toolbar(ui: &mut Ui<Message>, page: &Page) -> Result<NodeId, RenderError> {
    let theme = &page.theme;
    let back = Button::new(tr("candidates.chinese_gloss_back")).build(
        ui,
        theme,
        "chinese-gloss-back",
        Message::ChineseGlossView(false),
    )?;
    let mut children = vec![back];
    if let Some(edit) = page.settings.fields.get(&FieldId::GlossSearch) {
        let id = FieldId::GlossSearch;
        let mut field = TextField::new(edit)
            .placeholder(tr("candidates.chinese_gloss_search_placeholder"))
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
    let add = Button::new(tr("phrases.add")).primary().build(
        ui,
        theme,
        "add-chinese-gloss",
        Message::OpenGloss(None),
    )?;
    let more = Button::new("⋯").build(
        ui,
        theme,
        anchor(Popup::ChineseGlossTransfer),
        Message::OpenMenu(Popup::ChineseGlossTransfer),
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
        &[add, more],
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

fn gloss_row(
    ui: &mut Ui<Message>,
    page: &Page,
    index: usize,
    word: &str,
    gloss: &str,
) -> Result<NodeId, RenderError> {
    let theme = &page.theme;
    let edit = Button::new(tr("phrases.edit")).build(
        ui,
        theme,
        ("gloss-edit", index),
        Message::OpenGloss(Some(word.to_owned())),
    )?;
    let row_id = format!("gloss-{index}");
    SettingRow::new(word)
        .id(&row_id)
        .detail(&preview(gloss, GLOSS_PREVIEW))
        .control(edit)
        .build(ui, theme)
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
            "gloss-prev-page",
            Message::GlossPage(current.saturating_sub(1)),
        )?;
    let next = Button::new(tr("vocabulary.next"))
        .disabled(current + 1 >= pages)
        .build(
            ui,
            theme,
            "gloss-next-page",
            Message::GlossPage((current + 1).min(pages - 1)),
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

fn field_block(
    ui: &mut Ui<Message>,
    page: &Page,
    label: &str,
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
    ui.scene().node(
        Style {
            flex_direction: FlexDirection::Column,
            gap: page.gap(5.0),
            ..Style::default()
        },
        Visual::Group,
        &[title, control],
    )
}

fn editor(ui: &mut Ui<Message>, page: &Page) -> Result<(), RenderError> {
    let theme = &page.theme;
    let Some(editor) = &page.settings.gloss_editor else {
        return Ok(());
    };
    let (Some(word), Some(text)) = (
        page.settings.fields.get(&FieldId::GlossWord),
        page.settings.fields.get(&FieldId::GlossText),
    ) else {
        return Ok(());
    };
    let full_width = DIALOG_WIDTH - 40.0;
    let title = ui.scene().node(
        Style::default(),
        Visual::Text {
            text: if editor.original_word.is_some() {
                tr("candidates.chinese_gloss_edit")
            } else {
                tr("candidates.chinese_gloss_new")
            }
            .to_owned(),
            style: theme.text(theme.font.size + 2.0, 600, theme.colors.text),
        },
        &[],
    )?;

    let mut children = vec![title];
    if theme.look == Look::Fluent {
        let word_input = TextField::new(word)
            .placeholder(tr("candidates.chinese_gloss_word_placeholder"))
            .width(full_width)
            .build(
                ui,
                theme,
                "gloss-word",
                |edit| Message::Edit(FieldId::GlossWord, edit),
                None,
                Some(Message::CloseGloss),
            )?;
        children.push(field_block(
            ui,
            page,
            tr("candidates.chinese_gloss_word"),
            word_input,
        )?);
    } else {
        let word_input = TextField::new(word)
            .placeholder(tr("candidates.chinese_gloss_word_placeholder"))
            .width(240.0)
            .build(
                ui,
                theme,
                "gloss-word",
                |edit| Message::Edit(FieldId::GlossWord, edit),
                None,
                Some(Message::CloseGloss),
            )?;
        let row = SettingRow::new(tr("candidates.chinese_gloss_word"))
            .control(word_input)
            .build(ui, theme)?;
        children.push(group(ui, theme, &[row])?);
    }

    let text_input = TextField::new(text)
        .placeholder(tr("candidates.chinese_gloss_text_placeholder"))
        .width(full_width)
        .rows(3)
        .max_rows(6)
        .build(
            ui,
            theme,
            "gloss-text",
            |edit| Message::Edit(FieldId::GlossText, edit),
            None,
            Some(Message::CloseGloss),
        )?;
    children.push(field_block(
        ui,
        page,
        tr("candidates.chinese_gloss_text"),
        text_input,
    )?);

    if let Some(error) = &editor.error {
        children.push(paragraph(ui, theme, error, None)?);
    }

    let mut buttons = Vec::new();
    if editor.original_word.is_some() {
        let delete = Button::new(if editor.confirm_delete {
            tr("phrases.delete_confirm")
        } else {
            tr("phrases.delete")
        })
        .build(ui, theme, "gloss-delete", Message::DeleteGloss)?;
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
        "gloss-cancel",
        Message::CloseGloss,
    )?);
    buttons.push(Button::new(tr("phrases.save")).primary().build(
        ui,
        theme,
        "gloss-save",
        Message::SaveGloss,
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
    .build(ui, theme, "gloss-dialog", None, Message::CloseGloss)
}

fn preview(text: &str, max_chars: usize) -> String {
    let first = text.lines().next().unwrap_or_default();
    let more = text.contains('\n') || first.chars().count() > max_chars;
    let mut shown: String = first.chars().take(max_chars).collect();
    if more {
        shown.push('…');
    }
    shown
}
