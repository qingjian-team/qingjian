//! 「外语释义」页：内置与可下载的释义表，标出当前「候选 → 译文」正在使用的语言。
//! 下载来的释义表可随时重新下载，移除不弹窗；macOS 收进「⋯」菜单，Windows / Linux 只有一项操作直接放「移除」按钮。

use bamboo_slip::taffy::NodeId;
use bamboo_slip::{
    Button, DownloadRow, Look, RenderError, SettingRow, Ui, group, paragraph, toolbar,
};
use qingjian_core::Language;
use qingjian_download::dicts::DictEntry;
use qingjian_download::{Item, Status};

use crate::i18n::tr;
use crate::library::Entry;
use crate::message::{Message, Popup};
use crate::stats::language_name;
use crate::view::Page;
use crate::view::parts::download::{DownloadStatus, labels, megabytes};
use crate::view::parts::lists::{
    entry_count, index_status_text, join_details, license_label, remote_caption,
};
use crate::view::parts::menus::anchor;

pub fn glossaries(ui: &mut Ui<Message>, page: &Page) -> Result<Vec<NodeId>, RenderError> {
    let theme = &page.theme;
    let settings = page.settings;
    let index = settings.dict_index.state();
    let mut out = Vec::new();

    if let Some(("dicts_download", error)) = &settings.notice {
        out.push(paragraph(ui, theme, error, None)?);
    }

    let remote_glossaries: Vec<&DictEntry> = index
        .items
        .iter()
        .filter(|entry| entry.glossary_language().is_some())
        .collect();
    let text = index_status_text(
        &index,
        remote_glossaries.is_empty(),
        tr("dictionaries.no_glossaries"),
    );
    let note = paragraph(ui, theme, &text, None)?;
    let action_label = if matches!(index.status, Status::Failed(_)) && remote_glossaries.is_empty()
    {
        tr("experimental.retry")
    } else {
        tr("dictionaries.refresh")
    };
    let refresh = Button::new(action_label)
        .disabled(index.status == Status::Loading)
        .build(ui, theme, "glossary-index", Message::FetchDictIndex)?;
    out.push(toolbar(ui, theme, &[note, refresh])?);

    let mut rows = Vec::new();
    // 随包自带的外语释义表（如英语）：清单里没列或离线时也始终可见；已被本地下载覆盖的走下面已下载分支，好提供移除入口
    for &lang in &settings.library.bundled_glossary_languages {
        if lang == Language::Chinese {
            continue;
        }
        if remote_glossaries
            .iter()
            .any(|entry| entry.glossary_language() == Some(lang))
        {
            continue;
        }
        if settings
            .library
            .glossaries
            .iter()
            .any(|entry| glossary_stem_language(&entry.stem) == Some(lang))
        {
            continue;
        }
        let current = lang.code() == settings.config.general.learning_language;
        let mut row = SettingRow::new(language_name(lang))
            .id(lang.code())
            .detail(tr("common.builtin"));
        if current {
            row = row.highlight(tr("common.in_use"));
        }
        rows.push(row.build(ui, theme)?);
    }

    // 没取到在线列表（或清单里未涵盖）时，已下载的外语释义表照常显示并保留移除操作
    for (idx, entry) in settings.library.glossaries.iter().enumerate() {
        let lang = glossary_stem_language(&entry.stem);
        if lang == Some(Language::Chinese) {
            continue;
        }
        if remote_glossaries
            .iter()
            .any(|remote| remote.stem() == entry.stem)
        {
            continue;
        }
        rows.push(downloaded_glossary_row(ui, page, idx, entry, lang)?);
    }

    for entry in remote_glossaries {
        rows.push(glossary_row(ui, page, entry)?);
    }

    if !rows.is_empty() {
        out.push(group(ui, theme, &rows)?);
    }

    out.push(paragraph(
        ui,
        theme,
        tr("glossaries.footer"),
        Some(theme.colors.secondary),
    )?);

    Ok(out)
}

/// 从下载释义表的文件名主干（如 `glossary-ja`）还原对应语言。
fn glossary_stem_language(stem: &str) -> Option<Language> {
    stem.strip_prefix("glossary-")?.parse().ok()
}

/// 离线兜底展示一张已下载的外语释义表，附带与在线列表一致的移除操作。
fn downloaded_glossary_row(
    ui: &mut Ui<Message>,
    page: &Page,
    idx: usize,
    entry: &Entry,
    lang: Option<Language>,
) -> Result<NodeId, RenderError> {
    let theme = &page.theme;
    let settings = page.settings;
    let title = if !entry.broken && !entry.name.is_empty() {
        entry.name.as_str()
    } else if let Some(lang) = lang {
        language_name(lang)
    } else {
        entry.stem.as_str()
    };
    let detail = if entry.broken {
        tr("lists.broken").to_owned()
    } else {
        let count = (entry.entries > 0).then(|| entry_count(entry.entries));
        let license = if entry.license.is_empty() {
            tr("lists.license_unknown").to_owned()
        } else {
            license_label(&entry.license)
        };
        join_details(theme.look, &[count.as_deref().unwrap_or(""), &license])
    };
    let current = !entry.broken
        && lang.is_some_and(|l| l.code() == settings.config.general.learning_language);
    let remove_ctrl = if theme.look == Look::Mac {
        let popup = Popup::GlossaryRow(idx);
        Button::new("⋯").build(ui, theme, anchor(popup), Message::OpenMenu(popup))?
    } else {
        Button::new(tr("lists.remove")).build(
            ui,
            theme,
            ("remove-glossary", entry.stem.as_str()),
            Message::RemoveGlossary(entry.stem.clone()),
        )?
    };
    let mut row = SettingRow::new(title)
        .id(&entry.stem)
        .detail(&detail)
        .control(remove_ctrl);
    if current {
        row = row.highlight(tr("common.in_use"));
    }
    row.build(ui, theme)
}

fn glossary_row(
    ui: &mut Ui<Message>,
    page: &Page,
    entry: &DictEntry,
) -> Result<NodeId, RenderError> {
    let theme = &page.theme;
    let settings = page.settings;
    let library = &settings.library;
    let id = entry.id.as_str();
    let stem = entry.stem();
    let lang = entry.glossary_language();
    let is_bundled = lang.is_some_and(|l| library.bundled_glossary_languages.contains(&l));
    let downloaded_index = library.glossaries.iter().position(|g| g.stem == stem);
    let is_installed = downloaded_index.is_some() || is_bundled;
    let current =
        is_installed && lang.is_some_and(|l| l.code() == settings.config.general.learning_language);

    if downloaded_index.is_none() && is_bundled {
        let mut row = SettingRow::new(&entry.name)
            .id(id)
            .detail(tr("common.builtin"));
        if current {
            row = row.highlight(tr("common.in_use"));
        }
        return row.build(ui, theme);
    }

    let outdated = downloaded_index.map(|idx| library.glossaries[idx].version != entry.version);
    let status = DownloadStatus::of(page, &Item::Dict(entry.id.clone()));
    let size = megabytes(entry.bytes);
    let license = if entry.license.is_empty() {
        tr("lists.license_unknown").to_owned()
    } else {
        license_label(&entry.license)
    };
    let extra = match downloaded_index {
        Some(idx) => Some(if theme.look == Look::Mac {
            let popup = Popup::GlossaryRow(idx);
            Button::new("⋯").build(ui, theme, anchor(popup), Message::OpenMenu(popup))?
        } else {
            Button::new(tr("lists.remove")).build(
                ui,
                theme,
                ("remove-glossary", id),
                Message::RemoveGlossary(stem.clone()),
            )?
        }),
        None => None,
    };

    DownloadRow::new(&entry.name, status.state(outdated), labels())
        .detail(entry.description.trim_end_matches(['。', '.']))
        .badge((!entry.official).then(|| tr("dictionaries.third_party")))
        .highlight(current.then(|| tr("common.in_use")))
        .removable(false)
        .caption(|ui| remote_caption(ui, page, id, &entry.author, &[&size, &license]))
        .blocked(entry.needs_newer_app())
        .extra(extra)
        .build(
            ui,
            theme,
            ("glossary", id),
            (
                Message::DownloadDict(entry.id.clone()),
                Message::CancelDownload(Item::Dict(entry.id.clone())),
                Message::CloseMenu,
            ),
        )
}

#[cfg(test)]
mod tests {
    use bamboo_slip::taffy::{Dimension, FlexDirection, Size, Style};
    use bamboo_slip::{
        Event, FontLibrary, Interaction, Key, Look, TextPainter, Ui, Visual, WidgetTheme,
    };
    use qingjian_core::Language;

    use super::glossaries;
    use crate::library::Entry;
    use crate::message::{Message, Popup};
    use crate::settings::Settings;
    use crate::view::Page;
    use crate::view::palette::palette;
    use crate::view::parts::menus::anchor;

    fn build_offline_page(
        settings: &Settings,
        look: Look,
        interaction: &mut Interaction<Message>,
        text: &mut TextPainter,
    ) {
        let palette = palette(look, false, false);
        let theme = match look {
            Look::Mac => WidgetTheme::mac(palette.widgets, 1.0),
            Look::Fluent => WidgetTheme::fluent(palette.widgets, 1.0),
            Look::Plain => WidgetTheme::new(palette.widgets, 1.0),
        };
        let page = Page {
            settings,
            theme,
            palette: &palette,
            scale: 1.0,
            content_width: 600.0,
            window: (800.0, 640.0),
            expand_all: false,
        };
        let mut ui = Ui::new(interaction);
        let nodes = glossaries(&mut ui, &page).unwrap();
        let root = ui
            .scene()
            .node(
                Style {
                    flex_direction: FlexDirection::Column,
                    size: Size {
                        width: Dimension::length(640.0),
                        height: Dimension::length(640.0),
                    },
                    ..Style::default()
                },
                Visual::Group,
                &nodes,
            )
            .unwrap();
        let (mut scene, elements) = ui.finish();
        scene.layout(root, text).unwrap();
        interaction.attach(&scene, root, elements).unwrap();
    }

    #[test]
    fn offline_downloaded_glossaries_appear_with_remove_controls() {
        let dir = std::env::temp_dir().join(format!(
            "qingjian-glossaries-offline-{}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let config = dir.join("config.toml");
        std::fs::write(&config, "").unwrap();
        let mut settings = Settings::load(config);
        let _ = std::fs::remove_dir_all(&dir);

        // 模拟离线（无在线清单），同时有内置英语 + 已下载日语与覆盖内置的英语
        settings.library.bundled_glossary_languages = vec![Language::Chinese, Language::English];
        settings.library.glossaries = vec![
            Entry {
                stem: "glossary-en".to_owned(),
                name: "英语释义".to_owned(),
                entries: 50_000,
                license: "MIT".to_owned(),
                version: "1.0.0".to_owned(),
                scheme: String::new(),
                broken: false,
            },
            Entry {
                stem: "glossary-ja".to_owned(),
                name: "日语释义".to_owned(),
                entries: 12_000,
                license: "CC-BY-SA-4.0".to_owned(),
                version: "1.0.0".to_owned(),
                scheme: String::new(),
                broken: false,
            },
        ];

        let mut text = TextPainter::new(FontLibrary::system("zh-CN").unwrap());

        // macOS：显示两行已下载释义，内置英语不重复，每行都有「⋯」菜单触发移除
        let mut mac_interaction = Interaction::new();
        build_offline_page(&settings, Look::Mac, &mut mac_interaction, &mut text);
        for idx in [0_usize, 1] {
            let key = Key::ROOT.child(anchor(Popup::GlossaryRow(idx)));
            let (x, y, w, h) = mac_interaction
                .rect(key)
                .unwrap_or_else(|| panic!("macOS 缺少已下载释义表第 {idx} 行的操作按钮"));
            mac_interaction.handle(&Event::PointerMoved {
                x: x + w / 2.0,
                y: y + h / 2.0,
            });
            mac_interaction.handle(&Event::PointerDown);
            let msgs = mac_interaction.handle(&Event::PointerUp).messages;
            assert!(
                matches!(msgs.as_slice(), [Message::OpenMenu(Popup::GlossaryRow(i))] if *i == idx),
                "unexpected macOS messages for row {idx}: {msgs:?}"
            );
        }

        // Windows / Linux：每行直接给出「移除」按钮
        for look in [Look::Fluent, Look::Plain] {
            let mut interaction = Interaction::new();
            build_offline_page(&settings, look, &mut interaction, &mut text);
            for stem in ["glossary-en", "glossary-ja"] {
                let key = Key::ROOT.child(("remove-glossary", stem));
                let (x, y, w, h) = interaction
                    .rect(key)
                    .unwrap_or_else(|| panic!("{look:?} 缺少 {stem} 的移除按钮"));
                interaction.handle(&Event::PointerMoved {
                    x: x + w / 2.0,
                    y: y + h / 2.0,
                });
                interaction.handle(&Event::PointerDown);
                let msgs = interaction.handle(&Event::PointerUp).messages;
                assert!(
                    matches!(msgs.as_slice(), [Message::RemoveGlossary(s)] if s == stem),
                    "unexpected {look:?} messages for {stem}: {msgs:?}"
                );
            }
        }
    }
}
