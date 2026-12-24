//! 一张主题卡片：封面（点了看详情），下面是名字、作者与版本，右边是下载 / 进度 / 更新 / 使用。

use bamboo_slip::taffy::{
    AlignItems, Dimension, FlexDirection, JustifyContent, LengthPercentage, LengthPercentageAuto,
    NodeId, Rect, Size, Style,
};
use bamboo_slip::{
    BoxPaint, Button, Cursor, Fill, Interact, ProgressBar, RenderError, Ui, Visual, paragraph,
};
use qingjian_download::themes::ThemeEntry;
use qingjian_download::{Item, Stage};

use crate::i18n::{tr, tr_args};
use crate::jobs::theme_images::Picture;
use crate::message::{Message, ThemeMessage};
use crate::settings::themes::gallery::needs_newer_app;
use crate::view::Page;
use crate::view::pages::appearance::themes::picture;
use crate::view::parts::download::DownloadStatus;
use crate::view::parts::lists::{remote_caption, secondary_text};

/// 卡片最窄多少点：一排放得下几张放几张，再一起拉宽铺满。
const MIN_WIDTH: f32 = 230.0;

const GAP: f32 = 12.0;

/// 封面的高宽比（1200×630）。
const COVER_RATIO: f32 = 630.0 / 1200.0;

pub const GRID: &str = "theme-grid";

pub fn grid(
    ui: &mut Ui<Message>,
    page: &Page,
    entries: &[ThemeEntry],
) -> Result<NodeId, RenderError> {
    let (min, gap) = (page.px(MIN_WIDTH), page.px(GAP));
    let columns = ((page.content_width + gap) / (min + gap)).floor().max(1.0);
    let width = ((page.content_width - gap * (columns - 1.0)) / columns).floor();
    let mut cards = Vec::new();
    for entry in entries {
        cards.push(card(ui, page, entry, width)?);
    }
    let node = ui
        .scene()
        .node(super::wrapping(page, GAP), Visual::Group, &cards)?;
    let key = ui.key(GRID);
    ui.interact(node, key, Interact::new());
    Ok(node)
}

fn card(
    ui: &mut Ui<Message>,
    page: &Page,
    entry: &ThemeEntry,
    width: f32,
) -> Result<NodeId, RenderError> {
    let theme = &page.theme;
    let colors = &theme.colors;
    let cover = cover(ui, page, entry, width)?;
    let name = ui.scene().node(
        Style::default(),
        Visual::Text {
            text: entry.name.clone(),
            style: theme.text(theme.font.size, 500, colors.text).truncated(),
        },
        &[],
    )?;
    let status = DownloadStatus::of(page, &Item::Theme(entry.id.clone()));
    let caption = match status.failed_reason() {
        Some(reason) => paragraph(ui, theme, reason, None)?,
        None => {
            let version = version(page, entry);
            remote_caption(ui, page, &entry.id, &entry.author, &[&version])?
        }
    };
    let text = ui.scene().node(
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
        &[name, caption],
    )?;
    let mut line = vec![text];
    line.extend(actions(ui, page, entry, status.failed_reason().is_some())?);
    let (side, edge) = (
        LengthPercentage::length(page.px(12.0)),
        LengthPercentage::length(page.px(8.0)),
    );
    let bottom = ui.scene().node(
        Style {
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::CENTER,
            gap: page.gap(8.0),
            padding: Rect {
                left: side,
                right: side,
                top: edge,
                bottom: edge,
            },
            ..Style::default()
        },
        Visual::Group,
        &line,
    )?;
    let used = page.settings.config.general.theme_id() == entry.id;
    let border = if used {
        (page.px(2.0), colors.accent)
    } else {
        (page.px(1.0), colors.line)
    };
    let radius = page.px(theme.radius * 1.6);
    let node = ui.scene().node(
        Style {
            flex_direction: FlexDirection::Column,
            flex_shrink: 0.0,
            size: Size {
                width: Dimension::length(width),
                height: Dimension::auto(),
            },
            ..Style::default()
        },
        Visual::Box(BoxPaint {
            fill: Some(Fill::Solid(colors.surface)),
            border: Some(border),
            radius,
        }),
        &[cover, bottom],
    )?;
    let key = ui.key(("theme-card", entry.id.as_str()));
    ui.interact(node, key, Interact::new());
    Ok(node)
}

/// 封面四周让出一圈，不盖住卡片的边框与圆角；没取到时是一块底色。
fn cover(
    ui: &mut Ui<Message>,
    page: &Page,
    entry: &ThemeEntry,
    width: f32,
) -> Result<NodeId, RenderError> {
    let inset = page.px(6.0);
    let size = (width - inset * 2.0, (width - inset * 2.0) * COVER_RATIO);
    let mut children = Vec::new();
    // 建搜索索引时也走这里，那时不去取图
    if !page.expand_all {
        let mut images = page.settings.gallery.images.borrow_mut();
        match images.get(entry, &entry.cover, size) {
            Picture::Ready(pixmap) => children.push(picture(ui, pixmap)?),
            Picture::Loading => {}
            Picture::Failed => {
                children.push(secondary_text(ui, page, tr("more_themes.no_picture"))?);
            }
        }
    }
    let radius = page.px(page.theme.radius);
    let node = ui.scene().node(
        Style {
            align_items: AlignItems::CENTER,
            justify_content: JustifyContent::CENTER,
            flex_shrink: 0.0,
            size: Size {
                width: Dimension::length(size.0),
                height: Dimension::length(size.1),
            },
            margin: Rect {
                left: LengthPercentageAuto::length(inset),
                right: LengthPercentageAuto::length(inset),
                top: LengthPercentageAuto::length(inset),
                bottom: LengthPercentageAuto::length(0.0),
            },
            ..Style::default()
        },
        Visual::solid(page.palette.tile, radius),
        &children,
    )?;
    ui.scene().set_clip(node, radius);
    if needs_newer_app(entry) {
        ui.scene().set_opacity(node, 0.55);
    }
    let key = ui.key(("theme-cover", entry.id.as_str()));
    ui.interact(
        node,
        key,
        Interact::new()
            .on_click(Message::Theme(ThemeMessage::Open(entry.id.clone())))
            .focusable()
            .cursor(Cursor::Pointer),
    );
    Ok(node)
}

/// 版本号；有更新时写「旧 → 新」。
pub fn version(page: &Page, entry: &ThemeEntry) -> String {
    match page.settings.user_theme(&entry.id) {
        Some(local) if page.settings.theme_outdated(entry) == Some(true) => {
            format!("{} → {}", local.version(), entry.version)
        }
        _ => entry.version.clone(),
    }
}

fn actions(
    ui: &mut Ui<Message>,
    page: &Page,
    entry: &ThemeEntry,
    failed: bool,
) -> Result<Vec<NodeId>, RenderError> {
    let theme = &page.theme;
    let id = entry.id.as_str();
    let item = Item::Theme(entry.id.clone());
    match page.settings.download.stage_of(&item) {
        Some(Stage::Downloading { done, total }) => {
            let fraction = done as f32 / total.max(1) as f32;
            return progress(ui, page, item, fraction);
        }
        Some(Stage::Queued) => return progress(ui, page, item, 0.0),
        Some(Stage::Installing) => {
            return Ok(vec![secondary_text(
                ui,
                page,
                tr("experimental.installing"),
            )?]);
        }
        Some(Stage::Done | Stage::Failed(_)) | None => {}
    }
    let installed = page.settings.theme_outdated(entry);
    let download = ThemeMessage::Download(entry.id.clone());
    let (label, message) = match installed {
        _ if needs_newer_app(entry) => {
            let version = entry.min_qingjian.as_deref().unwrap_or_default();
            let text = tr_args("more_themes.needs", &[("version", &version)]);
            return Ok(vec![secondary_text(ui, page, &text)?]);
        }
        _ if failed => (tr("experimental.retry"), download),
        None => (tr("experimental.download"), download),
        Some(true) => (tr("dictionaries.update"), download),
        Some(false) if page.settings.config.general.theme_id() == id => {
            let text = format!("✓ {}", tr("more_themes.in_use"));
            return Ok(vec![secondary_text(ui, page, &text)?]);
        }
        Some(false) => (tr("more_themes.use"), ThemeMessage::Use(entry.id.clone())),
    };
    let button =
        Button::new(label).build(ui, theme, ("theme-action", id), Message::Theme(message))?;
    Ok(vec![button])
}

fn progress(
    ui: &mut Ui<Message>,
    page: &Page,
    item: Item,
    fraction: f32,
) -> Result<Vec<NodeId>, RenderError> {
    let bar = ProgressBar::new(fraction).build(ui, &page.theme)?;
    let bar = ui.scene().node(
        Style {
            flex_shrink: 0.0,
            size: Size {
                width: Dimension::length(page.px(48.0)),
                height: Dimension::auto(),
            },
            ..Style::default()
        },
        Visual::Group,
        &[bar],
    )?;
    let Item::Theme(id) = &item else {
        return Ok(vec![bar]);
    };
    let cancel = Button::new(tr("experimental.cancel")).build(
        ui,
        &page.theme,
        ("theme-cancel", id.as_str()),
        Message::CancelDownload(item.clone()),
    )?;
    Ok(vec![bar, cancel])
}
