//! 「关于」页：版本与链接，更新，许可，数据来源，隐私。

use std::sync::Arc;

use bamboo_slip::taffy::{
    AlignItems, Dimension, FlexDirection, LengthPercentage, NodeId, Rect, Size, Style,
};
use bamboo_slip::{
    BoxPaint, Button, Fill, FontSpec, FontWeight, Look, ProgressBar, RenderError, SettingRow,
    TextStyle, Ui, Visual, group, paragraph, section_title,
};
use qingjian_platform::UpdateChannel;
use qingjian_update::{Available, Target, short_note};

use crate::i18n::{tr, tr_args};
use crate::jobs::update_check::version_label;
use crate::jobs::update_package::{Step, updated_text};
use crate::message::Message;
use crate::system::action::Action;
use crate::system::installer;
use crate::view::Page;
use crate::view::parts::actions::{actions, with_notice};
use crate::view::parts::controls::{choice, toggle_info};
use crate::view::parts::download::megabytes;

/// 随包数据的来源与许可（与旧设置程序「关于」页一致）：（标题, 正文）的文案键。
const SOURCES: [(&str, &str); 9] = [
    ("about.source_dictionary", "about.source_dictionary_text"),
    ("about.source_lm", "about.source_lm_text"),
    ("about.source_glossary", "about.source_glossary_text"),
    ("about.source_emoji", "about.source_emoji_text"),
    ("about.source_english", "about.source_english_text"),
    ("about.source_levels", "about.source_levels_text"),
    ("about.source_wubi", "about.source_wubi_text"),
    ("about.source_chaizi", "about.source_chaizi_text"),
    ("about.source_stroke", "about.source_stroke_text"),
];

pub fn about(ui: &mut Ui<Message>, page: &Page) -> Result<Vec<NodeId>, RenderError> {
    let theme = &page.theme;
    let update = &page.settings.config.update;
    let mut out = vec![header(ui, page)?];

    let channel = choice(
        ui,
        page,
        "update-channel",
        &UpdateChannel::ALL,
        update.channel,
        UpdateChannel::label,
        |value| Message::set("update", "channel", value.key()),
    )?;
    let running = page.settings.update.running();
    let check = Button::new(if running {
        tr("about.checking")
    } else {
        tr("about.check_now")
    })
    .disabled(running)
    .build(ui, theme, "check-update", Message::CheckUpdate)?;
    let mut rows = vec![
        toggle_info(
            ui,
            page,
            tr("about.auto_check"),
            Some(tr("about.auto_check_info")),
            ("update", "check"),
            update.check,
            false,
        )?,
        SettingRow::new(tr("about.channel"))
            .info(tr("about.channel_info"))
            .control(channel)
            .build(ui, theme)?,
        with_notice(
            ui,
            page,
            SettingRow::new(tr("about.check_update")).control(check),
            "update",
        )?,
    ];
    if let Some(found) = page.settings.update.available(update) {
        rows.push(new_version(ui, page, &found)?);
    } else if let Some(version) = &page.settings.update_package.updated {
        rows.push(note(ui, page, None, &updated_text(version))?);
    }
    out.push(section_title(ui, theme, tr("about.section_update"))?);
    out.push(group(ui, theme, &rows)?);

    out.push(section_title(ui, theme, tr("about.section_license"))?);
    let license = note(ui, page, None, tr("about.license"))?;
    out.push(group(ui, theme, &[license])?);

    let open = page.settings.sources_open;
    let toggle_button = Button::new(if open {
        tr("about.collapse")
    } else {
        tr("about.expand")
    })
    .build(ui, theme, "sources", Message::ToggleSources)?;
    let mut rows = vec![
        SettingRow::new(tr("about.sources"))
            .control(toggle_button)
            .build(ui, theme)?,
    ];
    if open {
        for (title, text) in SOURCES {
            rows.push(note(ui, page, Some(tr(title)), tr(text))?);
        }
    }
    out.push(section_title(ui, theme, tr("about.section_sources"))?);
    out.push(group(ui, theme, &rows)?);

    out.push(section_title(ui, theme, tr("about.section_privacy"))?);
    let privacy = note(ui, page, None, tr("about.privacy"))?;
    out.push(group(ui, theme, &[privacy])?);
    Ok(out)
}

/// logo、「青简」、版本，右边官网与 GitHub。
fn header(ui: &mut Ui<Message>, page: &Page) -> Result<NodeId, RenderError> {
    let theme = &page.theme;
    let mut brand = Vec::new();
    if let Some(logo) = &page.settings.logo {
        let height = page.px(44.0);
        let (width, natural) = logo.size();
        brand.push(ui.scene().node(
            Style {
                size: Size {
                    width: Dimension::length(height * width / natural),
                    height: Dimension::length(height),
                },
                ..Style::default()
            },
            Visual::Box(BoxPaint {
                fill: Some(Fill::Svg {
                    image: Arc::clone(logo),
                    slice: None,
                    px_per_unit: height / natural,
                }),
                border: None,
                radius: 0.0,
            }),
            &[],
        )?);
    }
    let font = FontSpec {
        weight: FontWeight(700),
        family: page.settings.serif,
        ..FontSpec::new(22.0, 30.0)
    };
    let name = ui.scene().node(
        Style::default(),
        Visual::Text {
            text: tr("common.app_name").to_owned(),
            style: TextStyle::new(font.scaled(page.scale), 22.0, theme.colors.text, 1.0),
        },
        &[],
    )?;
    let version = ui.scene().node(
        Style::default(),
        Visual::Text {
            text: tr_args("about.version", &[("version", &version_label())]),
            style: theme.text(theme.small, 400, theme.colors.secondary),
        },
        &[],
    )?;
    let titles = ui.scene().node(
        Style {
            flex_direction: FlexDirection::Column,
            gap: page.gap(2.0),
            ..Style::default()
        },
        Visual::Group,
        &[name, version],
    )?;
    brand.push(titles);
    let brand = ui.scene().node(
        Style {
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::CENTER,
            gap: page.gap(14.0),
            flex_grow: 1.0,
            ..Style::default()
        },
        Visual::Group,
        &brand,
    )?;
    let links = actions(
        ui,
        page,
        &[
            (tr("about.website"), Action::OpenWebsite),
            ("GitHub", Action::OpenRepository),
        ],
    )?;
    ui.scene().node(
        Style {
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::CENTER,
            padding: Rect {
                left: LengthPercentage::length(page.px(4.0)),
                right: LengthPercentage::length(page.px(4.0)),
                top: LengthPercentage::length(page.px(4.0)),
                bottom: LengthPercentage::length(page.px(8.0)),
            },
            ..Style::default()
        },
        Visual::Group,
        &[brand, links],
    )
}

/// 新版本下面每条更新日志最多留多少字，约一行。
const NOTE_CHARS: usize = 36;

/// 新版本那一行：更新日志前几条、大小，右边「查看详情」与这一步能做的事；下载时下面一条进度。
pub fn new_version(
    ui: &mut Ui<Message>,
    page: &Page,
    found: &Available,
) -> Result<NodeId, RenderError> {
    let theme = &page.theme;
    let title = tr_args("about.new_version", &[("version", &found.version)]);
    let notes = found
        .notes_for(Target::current().platform)
        .into_iter()
        .take(3)
        .map(|note| format!("• {}", short_note(note, NOTE_CHARS)))
        .collect::<Vec<_>>()
        .join("\n");
    let site = Message::Run(Action::OpenDownload);
    // Linux 有几种装法，旧索引没有校验值：这两种只能去下载页
    let package = found.package.as_ref().filter(|_| installer::SUPPORTED);
    let Some(package) = package else {
        let download = Button::new(tr("about.download"))
            .primary()
            .build(ui, theme, "download", site)?;
        let mut row = SettingRow::new(&title).control(download);
        if !notes.is_empty() {
            row = row.detail(&notes);
        }
        return row.build(ui, theme);
    };

    let step = page.settings.update_package.step(package);
    let failed = matches!(step, Step::Failed(_));
    let details = Button::new(if failed {
        tr("about.open_site")
    } else {
        tr("about.details")
    })
    .build(ui, theme, "update-details", site)?;
    let (label, message, primary) = match &step {
        Step::Available => (tr("about.download_update"), Message::DownloadUpdate, true),
        Step::Connecting | Step::Downloading { .. } => {
            (tr("experimental.cancel"), Message::CancelUpdate, false)
        }
        Step::Ready | Step::Opened => (tr("about.install"), Message::InstallUpdate, true),
        Step::Installing => (tr("experimental.installing"), Message::InstallUpdate, false),
        Step::Failed(_) if page.settings.update_package.has(package) => {
            (tr("experimental.retry"), Message::InstallUpdate, true)
        }
        Step::Failed(_) => (tr("experimental.retry"), Message::DownloadUpdate, true),
    };
    let mut button = Button::new(label).disabled(step == Step::Installing);
    if primary {
        button = button.primary();
    }
    let button = button.build(ui, theme, ("update", label), message)?;
    let buttons = ui.scene().node(
        Style {
            flex_direction: FlexDirection::Row,
            gap: page.gap(8.0),
            ..Style::default()
        },
        Visual::Group,
        &[details, button],
    )?;

    let size = megabytes(package.size);
    let status = match &step {
        Step::Available => size,
        Step::Connecting => tr("experimental.connecting").to_owned(),
        Step::Downloading { done, total } => tr_args(
            "experimental.downloading",
            &[("done", &megabytes(*done)), ("total", &megabytes(*total))],
        ),
        Step::Ready if cfg!(windows) => tr("about.ready_windows").to_owned(),
        Step::Ready => tr("about.ready_macos").to_owned(),
        Step::Opened => tr("about.installer_opened").to_owned(),
        Step::Installing => tr("about.installing_info").to_owned(),
        Step::Failed(error) => error.clone(),
    };
    let mut lines = Vec::new();
    if !notes.is_empty() {
        lines.push(paragraph(ui, theme, &notes, None)?);
    }
    lines.push(paragraph(ui, theme, &status, None)?);
    if let Step::Downloading { done, total } = step {
        lines.push(ProgressBar::new(done as f32 / total.max(1) as f32).build(ui, theme)?);
    }
    // Windows 的行首有图标（20 点加 16 点间距），下面这块与标题对齐
    let indent = if theme.look == Look::Fluent {
        36.0
    } else {
        0.0
    };
    let body = ui.scene().node(
        Style {
            flex_direction: FlexDirection::Column,
            size: Size {
                width: Dimension::percent(1.0),
                height: Dimension::auto(),
            },
            padding: Rect {
                left: LengthPercentage::length(page.px(indent)),
                ..Rect::zero()
            },
            gap: page.gap(8.0),
            ..Style::default()
        },
        Visual::Group,
        &lines,
    )?;
    SettingRow::new(&title)
        .accessory(buttons)
        .control(body)
        .stacked()
        .build(ui, theme)
}

/// 卡片里的一段文字，可带一个小标题。
fn note(
    ui: &mut Ui<Message>,
    page: &Page,
    title: Option<&str>,
    text: &str,
) -> Result<NodeId, RenderError> {
    let theme = &page.theme;
    let mut children = Vec::new();
    if let Some(title) = title {
        children.push(ui.scene().node(
            Style::default(),
            Visual::Text {
                text: title.to_owned(),
                style: theme.text(theme.font.size, 500, theme.colors.text),
            },
            &[],
        )?);
    }
    children.push(paragraph(ui, theme, text, None)?);
    let space = LengthPercentage::length(page.px(12.0));
    ui.scene().node(
        Style {
            flex_direction: FlexDirection::Column,
            gap: page.gap(4.0),
            padding: Rect {
                top: space,
                bottom: space,
                left: LengthPercentage::length(0.0),
                right: LengthPercentage::length(0.0),
            },
            ..Style::default()
        },
        Visual::Group,
        &children,
    )
}
