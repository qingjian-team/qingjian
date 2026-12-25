//! 主题详情窗：各显示面的截图（浅色、深色），介绍、作者、版本等信息，下面是移除、关闭与下载 / 更新 / 使用。
//! 自己导入的主题不在清单里，没有截图，用本机的渲染器画横排与竖排。

use bamboo_slip::taffy::{
    AlignItems, Dimension, FlexDirection, JustifyContent, NodeId, Size, Style,
};
use bamboo_slip::{
    BoxPaint, Button, Color, Dialog, Fill, Link, Look, RenderError, Segmented, Ui, Visual,
    paragraph,
};
use qingjian_download::themes::ThemeEntry;
use qingjian_download::{Item, Stage};
use qingjian_render::Theme;

use super::card::version;
use crate::i18n::{tr, tr_args};
use crate::jobs::theme_images::Picture;
use crate::message::{Message, Surface, ThemeMessage};
use crate::settings::themes::gallery::{ThemeDetail, needs_newer_app};
use crate::view::Page;
use crate::view::pages::appearance::themes::picture;
use crate::view::parts::download::{DownloadStatus, megabytes};
use crate::view::parts::lists::{license_label, secondary_text};
use crate::view::previews::TextLook;

/// 窗口宽、截图区高与里面留的边（点）。
const WIDTH: f32 = 620.0;

const STAGE_HEIGHT: f32 = 250.0;

const STAGE_PADDING: f32 = 12.0;

/// 截图带透明边，底下垫一块与所看外观相配的底色。
const STAGE_LIGHT: Color = Color::rgb(0xE6, 0xEA, 0xEF);

const STAGE_DARK: Color = Color::rgb(0x2E, 0x32, 0x38);

pub fn detail(ui: &mut Ui<Message>, page: &Page, open: &ThemeDetail) -> Result<(), RenderError> {
    let settings = page.settings;
    let entry = settings.gallery.index.entry(&open.id);
    let local = settings.user_theme(&open.id);
    let name = match (&entry, local) {
        (Some(entry), _) => entry.name.as_str(),
        (None, Some(local)) => local.name(),
        (None, None) => return Ok(()),
    };
    let theme = &page.theme;
    // 窗口缩到最小时跟着窄
    let width = WIDTH.min(page.window.0 / page.scale - 40.0);
    let title = ui.scene().node(
        Style::default(),
        Visual::Text {
            text: name.to_owned(),
            style: theme.text(
                if theme.look == Look::Mac { 15.0 } else { 20.0 },
                600,
                theme.colors.text,
            ),
        },
        &[],
    )?;
    let (surfaces, looks) = choices(entry.as_ref(), local);
    let surface = if surfaces.contains(&open.surface) {
        open.surface
    } else {
        surfaces.first().copied().unwrap_or(Surface::Horizontal)
    };
    let dark = match looks {
        Looks::Both => open.dark,
        Looks::Only(dark) => dark,
    };
    let inner = page.px(width - 40.0);
    let mut body = vec![
        stage(ui, page, (entry.as_ref(), &open.id), (surface, dark), inner)?,
        switches(ui, page, (&surfaces, surface), (looks, dark))?,
    ];
    if let Some(entry) = &entry
        && !entry.description.is_empty()
    {
        let text = entry.description.trim_end_matches(['。', '.']);
        body.push(paragraph(ui, theme, text, Some(theme.colors.text))?);
    }
    body.push(facts(ui, page, entry.as_ref(), local, looks, inner)?);
    if let Some(entry) = &entry {
        let link = Link::new(tr("more_themes.site_one")).build(
            ui,
            theme,
            "theme-site-one",
            Message::OpenDoc(format!("{}/{}", super::SITE, entry.id)),
        )?;
        body.push(ui.scene().node(
            Style {
                flex_direction: FlexDirection::Row,
                ..Style::default()
            },
            Visual::Group,
            &[link],
        )?);
    }
    let status = DownloadStatus::of(page, &Item::Theme(open.id.clone()));
    if let Some(reason) = status.failed_reason() {
        body.push(paragraph(ui, theme, reason, Some(theme.colors.danger))?);
    }
    let actions = buttons(ui, page, &open.id, entry.as_ref(), local.is_some())?;
    Dialog {
        width,
        title,
        body: &body,
        actions,
    }
    .build(
        ui,
        theme,
        "theme-detail",
        None,
        Message::Theme(ThemeMessage::CloseDetail),
    )
}

/// 主题有哪几种外观。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Looks {
    Both,

    /// 只有一种，`true` 是深色。
    Only(bool),
}

/// 能看哪些显示面、哪几种外观：清单里的看有哪些截图，自己导入的本机能画的两个。
fn choices(entry: Option<&ThemeEntry>, local: Option<&Theme>) -> (Vec<Surface>, Looks) {
    match entry {
        Some(entry) => {
            let surfaces = Surface::ALL
                .into_iter()
                .filter(|surface| entry.screenshot(&surface.file(false)).is_some())
                .collect();
            let looks = match entry.appearance.as_deref() {
                Some("dark") => Looks::Only(true),
                Some(_) => Looks::Only(false),
                None => Looks::Both,
            };
            (surfaces, looks)
        }
        None => {
            let looks = local
                .and_then(Theme::locked_dark)
                .map_or(Looks::Both, Looks::Only);
            (vec![Surface::Horizontal, Surface::Vertical], looks)
        }
    }
}

fn stage(
    ui: &mut Ui<Message>,
    page: &Page,
    (entry, id): (Option<&ThemeEntry>, &str),
    (surface, dark): (Surface, bool),
    width: f32,
) -> Result<NodeId, RenderError> {
    let settings = page.settings;
    let room = (
        width - page.px(STAGE_PADDING * 2.0),
        page.px(STAGE_HEIGHT - STAGE_PADDING * 2.0),
    );
    let image = match entry {
        // 建搜索索引时不去取图
        _ if page.expand_all => Picture::Loading,
        Some(entry) => {
            // 锁定外观的主题只有一份截图，文件名不带 -dark；个别显示面没做深色的退回浅色
            let path = entry
                .screenshot(&surface.file(dark))
                .or_else(|| entry.screenshot(&surface.file(false)));
            match path {
                Some(path) => settings.gallery.images.borrow_mut().get(entry, &path, room),
                None => Picture::Failed,
            }
        }
        None => settings
            .previews
            .borrow_mut()
            .fitted(
                &settings.themes.resolve(id, dark),
                dark,
                surface == Surface::Horizontal,
                5,
                page.scale,
                &TextLook::default(),
                room,
            )
            .map_or(Picture::Failed, Picture::Ready),
    };
    let child = match image {
        Picture::Ready(pixmap) => picture(ui, pixmap)?,
        Picture::Loading => secondary_text(ui, page, tr("more_themes.loading_picture"))?,
        Picture::Failed => secondary_text(ui, page, tr("more_themes.no_picture"))?,
    };
    ui.scene().node(
        Style {
            align_items: AlignItems::CENTER,
            justify_content: JustifyContent::CENTER,
            flex_shrink: 0.0,
            size: Size {
                width: Dimension::percent(1.0),
                height: Dimension::length(page.px(STAGE_HEIGHT)),
            },
            ..Style::default()
        },
        Visual::Box(BoxPaint {
            fill: Some(Fill::Solid(if dark { STAGE_DARK } else { STAGE_LIGHT })),
            border: None,
            radius: page.px(page.theme.radius),
        }),
        &[child],
    )
}

fn switches(
    ui: &mut Ui<Message>,
    page: &Page,
    (surfaces, surface): (&[Surface], Surface),
    (looks, dark): (Looks, bool),
) -> Result<NodeId, RenderError> {
    let theme = &page.theme;
    let labels: Vec<&str> = surfaces.iter().map(|surface| surface.label()).collect();
    let selected = surfaces.iter().position(|have| *have == surface);
    let all = surfaces.to_vec();
    let mut nodes = vec![Segmented::new(&labels, selected.unwrap_or(0)).build(
        ui,
        theme,
        "theme-surface",
        move |index| Message::Theme(ThemeMessage::Surface(all[index])),
    )?];
    if looks == Looks::Both {
        let labels = [
            qingjian_platform::Appearance::Light.label(),
            qingjian_platform::Appearance::Dark.label(),
        ];
        nodes.push(Segmented::new(&labels, usize::from(dark)).build(
            ui,
            theme,
            "theme-look",
            |index| Message::Theme(ThemeMessage::Dark(index == 1)),
        )?);
    }
    ui.scene().node(
        Style {
            justify_content: JustifyContent::SPACE_BETWEEN,
            ..super::wrapping(page, 8.0)
        },
        Visual::Group,
        &nodes,
    )
}

/// 作者、版本、外观、风格、大小、许可，三列一排；没有的那一项不列。
fn facts(
    ui: &mut Ui<Message>,
    page: &Page,
    entry: Option<&ThemeEntry>,
    local: Option<&Theme>,
    looks: Looks,
    width: f32,
) -> Result<NodeId, RenderError> {
    let theme = &page.theme;
    let (author, link, shown, license) = match (entry, local) {
        (Some(entry), _) => (
            entry.author.name.as_str(),
            entry.author.link(),
            version(page, entry),
            entry.license.as_str(),
        ),
        (None, Some(local)) => (
            local.author(),
            None,
            local.version().to_owned(),
            local.license(),
        ),
        (None, None) => ("", None, String::new(), ""),
    };
    let looks = match looks {
        Looks::Both => tr("more_themes.both"),
        Looks::Only(true) => tr("more_themes.only_dark"),
        Looks::Only(false) => tr("more_themes.only_light"),
    };
    let locale = bamboo_slip_i18n::locale();
    let tags = entry.map_or_else(String::new, |entry| {
        entry
            .tags
            .iter()
            .map(|tag| tag.label(locale))
            .collect::<Vec<_>>()
            .join(tr("more_themes.tag_separator"))
    });
    let size = entry.map_or_else(String::new, |entry| megabytes(entry.bytes));
    let cells = [
        (tr("more_themes.author"), author.to_owned()),
        (tr("more_themes.version"), shown),
        (tr("appearance.appearance"), looks.to_owned()),
        (tr("more_themes.tags"), tags),
        (tr("more_themes.size"), size),
        (tr("more_themes.license"), license_label(license)),
    ];
    let mut nodes = Vec::new();
    for (index, (label, value)) in cells.into_iter().enumerate() {
        if value.is_empty() {
            continue;
        }
        let label = secondary_text(ui, page, label)?;
        let value = match link {
            Some(url) if index == 0 => Link::new(&value).build(
                ui,
                theme,
                "theme-author",
                Message::OpenLink(url.to_owned()),
            )?,
            _ => ui.scene().node(
                Style::default(),
                Visual::Text {
                    text: value,
                    style: theme
                        .text(theme.font.size, 400, theme.colors.text)
                        .wrapped(),
                },
                &[],
            )?,
        };
        nodes.push(ui.scene().node(
            Style {
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::FLEX_START,
                size: Size {
                    width: Dimension::length(((width - page.px(24.0)) / 3.0).floor()),
                    height: Dimension::auto(),
                },
                ..Style::default()
            },
            Visual::Group,
            &[label, value],
        )?);
    }
    ui.scene()
        .node(super::wrapping(page, 12.0), Visual::Group, &nodes)
}

/// macOS：移除在左，关闭与主操作在右；Windows / Linux：主操作、移除、关闭依次排开。
fn buttons(
    ui: &mut Ui<Message>,
    page: &Page,
    id: &str,
    entry: Option<&ThemeEntry>,
    installed: bool,
) -> Result<NodeId, RenderError> {
    let theme = &page.theme;
    let settings = page.settings;
    let used = settings.config.general.theme_id() == id;
    let stage = settings.download.stage_of(&Item::Theme(id.to_owned()));
    let outdated = entry.and_then(|entry| settings.theme_outdated(entry));
    let download = ThemeMessage::Download(id.to_owned());
    let status = DownloadStatus::of(page, &Item::Theme(id.to_owned()));
    let blocked = entry.filter(|entry| needs_newer_app(entry));
    let (label, message) = match (&stage, blocked) {
        (Some(Stage::Downloading { done, total }), _) => {
            let percent = done * 100 / (*total).max(1);
            (
                tr_args("more_themes.percent", &[("percent", &percent)]),
                None,
            )
        }
        (Some(Stage::Queued), _) => (tr("download.queued").to_owned(), None),
        (Some(Stage::Installing), _) => (tr("experimental.installing").to_owned(), None),
        (_, Some(entry)) => {
            let version = entry.min_qingjian.as_deref().unwrap_or_default();
            (tr_args("more_themes.needs", &[("version", &version)]), None)
        }
        _ if status.failed_reason().is_some() => {
            (tr("experimental.retry").to_owned(), Some(download))
        }
        _ if !installed => (tr("experimental.download").to_owned(), Some(download)),
        _ if outdated == Some(true) => (tr("dictionaries.update").to_owned(), Some(download)),
        _ if used => (tr("more_themes.in_use").to_owned(), None),
        _ => (
            tr("more_themes.use").to_owned(),
            Some(ThemeMessage::Use(id.to_owned())),
        ),
    };
    let main = Button::new(&label)
        .primary()
        .disabled(message.is_none())
        .build(
            ui,
            theme,
            "theme-main",
            Message::Theme(message.unwrap_or(ThemeMessage::CloseDetail)),
        )?;
    let close = Button::new(tr("more_themes.close")).build(
        ui,
        theme,
        "theme-close",
        Message::Theme(ThemeMessage::CloseDetail),
    )?;
    let remove = if installed {
        Some(Button::new(tr("lists.remove")).build(
            ui,
            theme,
            "theme-remove-button",
            Message::Theme(ThemeMessage::RequestRemove(id.to_owned())),
        )?)
    } else {
        None
    };
    let row = |justify| Style {
        flex_direction: FlexDirection::Row,
        align_items: AlignItems::CENTER,
        justify_content: justify,
        gap: page.gap(8.0),
        size: Size {
            width: Dimension::auto(),
            height: Dimension::auto(),
        },
        ..Style::default()
    };
    if theme.look != Look::Mac {
        let children: Vec<NodeId> = std::iter::once(main).chain(remove).chain([close]).collect();
        return ui
            .scene()
            .node(row(JustifyContent::FLEX_END), Visual::Group, &children);
    }
    let left = ui.scene().node(
        row(JustifyContent::FLEX_START),
        Visual::Group,
        &remove.into_iter().collect::<Vec<_>>(),
    )?;
    let right = ui
        .scene()
        .node(row(JustifyContent::FLEX_END), Visual::Group, &[close, main])?;
    ui.scene().node(
        row(JustifyContent::SPACE_BETWEEN),
        Visual::Group,
        &[left, right],
    )
}
