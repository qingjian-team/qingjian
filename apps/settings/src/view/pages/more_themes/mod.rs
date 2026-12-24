//! 「获取更多主题」页：主题仓库里的主题一张张卡片，搜索、按风格筛选、下载、更新，点封面看详情。
//! 详情窗与移除确认「外观」页的右键菜单也用，见 [`dialogs`]。

mod card;
mod detail;
mod notice;

use bamboo_slip::taffy::{AlignItems, FlexDirection, FlexWrap, NodeId, Style};
use bamboo_slip::{Button, Link, RenderError, SettingRow, Ui, Visual, group, paragraph, toolbar};
use qingjian_download::Status;
use qingjian_download::themes::ThemeEntry;
use qingjian_platform::CandidateRenderer;

use crate::i18n::{tr, tr_args};
use crate::message::{FieldId, Message, ThemeMessage};
use crate::view::Page;
use crate::view::parts::controls::dropdown;
use crate::view::parts::dialogs::confirm_danger;
use crate::view::parts::lists::{fetched_time, index_status_text, join_details, secondary_text};
use crate::view::parts::search_box::search_box;

/// 官网的主题页，后面接 `/<id>` 是那一个的详情。
const SITE: &str = "https://qingjian.app/themes";

/// 一个标签至少几个主题用到才列进筛选：只有一个用的，选了也只剩它自己。
const TAG_MIN: usize = 2;

pub fn more_themes(ui: &mut Ui<Message>, page: &Page) -> Result<Vec<NodeId>, RenderError> {
    let theme = &page.theme;
    let settings = page.settings;
    let index = settings.gallery.index.state();
    let mut out = Vec::new();

    out.push(filters(ui, page, &index.items)?);
    out.push(status_line(ui, page)?);
    if settings.config.general.renderer != CandidateRenderer::Qingjian {
        let switch = Button::new(tr("more_themes.use_renderer")).build(
            ui,
            theme,
            "theme-renderer",
            Message::Theme(ThemeMessage::UseRenderer),
        )?;
        let row = SettingRow::new(tr("more_themes.renderer"))
            .unsearchable()
            .control(switch)
            .build(ui, theme)?;
        out.push(group(ui, theme, &[row])?);
    }
    out.extend(notice::notice(ui, page)?);

    let listed = settings.listed_themes();
    if listed.is_empty() && !index.items.is_empty() {
        out.push(paragraph(ui, theme, tr("more_themes.no_match"), None)?);
    }
    out.push(card::grid(ui, page, &listed)?);
    dialogs(ui, page)?;
    Ok(out)
}

/// 详情窗与移除前的确认框。
pub fn dialogs(ui: &mut Ui<Message>, page: &Page) -> Result<(), RenderError> {
    let gallery = &page.settings.gallery;
    if let Some(open) = &gallery.detail {
        detail::detail(ui, page, open)?;
    }
    if let Some((_, name)) = &gallery.removing {
        confirm_danger(
            ui,
            page,
            "theme-remove",
            &tr_args("common.remove_title", &[("name", name)]),
            tr("common.remove_info"),
            tr("lists.remove"),
            Message::Theme(ThemeMessage::ConfirmRemove),
            Message::Theme(ThemeMessage::CancelRemove),
        )?;
    }
    Ok(())
}

/// 搜索框、风格下拉与刷新。
fn filters(ui: &mut Ui<Message>, page: &Page, items: &[ThemeEntry]) -> Result<NodeId, RenderError> {
    let gallery = &page.settings.gallery;
    let mut left = Vec::new();
    left.extend(search_box(
        ui,
        page,
        FieldId::ThemeSearch,
        tr("more_themes.search"),
    )?);
    let tags = tags(items);
    let labels: Vec<&str> = std::iter::once(tr("more_themes.all_tags"))
        .chain(tags.iter().map(|(_, label)| label.as_str()))
        .collect();
    let selected = gallery
        .tag
        .as_ref()
        .and_then(|tag| tags.iter().position(|(name, _)| name == tag))
        .map_or(0, |index| index + 1);
    let names: Vec<String> = tags.iter().map(|(name, _)| name.clone()).collect();
    left.push(dropdown(
        ui,
        page,
        "theme-tag",
        (&labels, selected),
        false,
        move |index| {
            let tag = index.checked_sub(1).and_then(|index| names.get(index));
            Message::Theme(ThemeMessage::Tag(tag.cloned()))
        },
    )?);
    let left = ui.scene().node(
        Style {
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::CENTER,
            flex_grow: 1.0,
            flex_shrink: 1.0,
            gap: page.gap(10.0),
            ..Style::default()
        },
        Visual::Group,
        &left,
    )?;
    let index = gallery.index.state();
    let label = if matches!(index.status, Status::Failed(_)) && items.is_empty() {
        tr("experimental.retry")
    } else {
        tr("dictionaries.refresh")
    };
    let refresh = Button::new(label)
        .disabled(index.status == Status::Loading)
        .build(
            ui,
            &page.theme,
            "theme-index",
            Message::Theme(ThemeMessage::Fetch),
        )?;
    toolbar(ui, &page.theme, &[left, refresh])
}

/// 左边是共几个、什么时候取的（没取到时是原因），右边去官网。
fn status_line(ui: &mut Ui<Message>, page: &Page) -> Result<NodeId, RenderError> {
    let index = page.settings.gallery.index.state();
    let text = match (&index.status, index.fetched_at) {
        (Status::Fetched | Status::Idle, Some(time)) if !index.items.is_empty() => join_details(
            page.theme.look,
            &[
                &tr_args("more_themes.total", &[("n", &index.items.len())]),
                &tr_args("dictionaries.list_source", &[("time", &fetched_time(time))]),
            ],
        ),
        _ => index_status_text(&index, index.items.is_empty(), tr("more_themes.empty")),
    };
    let text = secondary_text(ui, page, &text)?;
    let link = Link::new(tr("more_themes.site"))
        .points(page.theme.small)
        .build(
            ui,
            &page.theme,
            "theme-site",
            Message::OpenDoc(SITE.to_owned()),
        )?;
    toolbar(ui, &page.theme, &[text, link])
}

/// 筛选的选项（原文，界面语言的写法），按用到的主题多少排，一样多的照清单先后。
fn tags(items: &[ThemeEntry]) -> Vec<(String, String)> {
    let locale = bamboo_slip_i18n::locale();
    let mut found: Vec<(String, String, usize)> = Vec::new();
    for tag in items.iter().flat_map(|entry| &entry.tags) {
        match found.iter_mut().find(|(name, ..)| *name == tag.name) {
            Some((.., count)) => *count += 1,
            None => found.push((tag.name.clone(), tag.label(locale).to_owned(), 1)),
        }
    }
    found.retain(|(.., count)| *count >= TAG_MIN);
    found.sort_by_key(|(.., count)| std::cmp::Reverse(*count));
    found
        .into_iter()
        .map(|(name, label, _)| (name, label))
        .collect()
}

/// 横排、放不下就换行的一格格。
fn wrapping(page: &Page, gap: f32) -> Style {
    Style {
        flex_direction: FlexDirection::Row,
        flex_wrap: FlexWrap::Wrap,
        gap: page.gap(gap),
        ..Style::default()
    }
}
