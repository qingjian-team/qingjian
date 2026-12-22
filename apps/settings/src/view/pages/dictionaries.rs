//! 「已安装的词库」页：内置词库、自己导入的拼音 / 形码词库、下载的词库统一列在一张表里，每行开关与「⋯」菜单；顶部放导入入口。

use bamboo_slip::taffy::{AlignItems, FlexDirection, NodeId, Style};
use bamboo_slip::{Button, RenderError, SettingRow, Ui, Visual, group, paragraph};
use qingjian_dictionary::GENERAL_DICTIONARY;
use qingjian_download::{Item, Stage};

use crate::i18n::{tr, tr_args};
use crate::library::{Entry, Kind};
use crate::message::{Message, Popup};
use crate::view::Page;
use crate::view::parts::controls::switch;
use crate::view::parts::dialogs::confirm_danger;
use crate::view::parts::lists::{
    action_spacer, entry_count, import_row, join_details, license_label, secondary_text,
    toggle_disabled,
};
use crate::view::parts::menus::anchor;

/// 内置领域词库名字的统一前缀。
const DOMAIN_PREFIX: &str = "青简领域词库：";

pub fn dictionaries(ui: &mut Ui<Message>, page: &Page) -> Result<Vec<NodeId>, RenderError> {
    let theme = &page.theme;
    let library = &page.settings.library;
    let config = &page.settings.config.dictionaries;
    let mut out = Vec::new();

    if let Some(("dicts_download", error)) = &page.settings.notice {
        out.push(paragraph(ui, theme, error, None)?);
    }

    let mut rows = Vec::new();

    if let Some(base) = &library.base {
        let toggle = Message::Set("dictionaries", "base", toml_edit::Value::from(!config.base));
        rows.push(builtin_row(
            ui,
            page,
            tr("dictionaries.base"),
            base,
            config.base,
            toggle,
        )?);
    }

    for entry in &library.domains {
        let (on, toggle) = if entry.stem == GENERAL_DICTIONARY {
            (
                config.is_enabled(&entry.stem),
                toggle_disabled(Kind::Dictionary, &config.disabled, &entry.stem),
            )
        } else {
            let on = config.is_domain_enabled(&entry.stem);
            let domains: Vec<String> = if on {
                config
                    .domains
                    .iter()
                    .filter(|stem| **stem != entry.stem)
                    .cloned()
                    .collect()
            } else {
                config
                    .domains
                    .iter()
                    .cloned()
                    .chain(std::iter::once(entry.stem.clone()))
                    .collect()
            };
            (on, Message::SetList("dictionaries", "domains", domains))
        };
        let name = entry
            .name
            .strip_prefix(DOMAIN_PREFIX)
            .unwrap_or(&entry.name);
        rows.push(builtin_row(ui, page, name, entry, on, toggle)?);
    }

    for (index, entry) in library.dictionaries.iter().enumerate() {
        let toggle = toggle_disabled(Kind::Dictionary, &config.disabled, &entry.stem);
        rows.push(user_row(
            ui,
            page,
            Kind::Dictionary,
            index,
            entry,
            config.is_enabled(&entry.stem),
            toggle,
        )?);
    }

    for (index, entry) in library.code_words.iter().enumerate() {
        let toggle = toggle_disabled(Kind::CodeWords, &config.disabled, &entry.stem);
        rows.push(user_row(
            ui,
            page,
            Kind::CodeWords,
            index,
            entry,
            config.is_enabled(&entry.stem),
            toggle,
        )?);
    }

    let import = import_row(
        ui,
        page,
        Kind::Dictionary,
        tr("dictionaries.import"),
        tr("dictionaries.import_info"),
    )?;
    out.push(group(ui, theme, &[import])?);
    if !rows.is_empty() {
        out.push(group(ui, theme, &rows)?);
    }

    if let Some(confirm) = &page.settings.remove_confirm
        && confirm.kind != Kind::CodeTable
    {
        confirm_danger(
            ui,
            page,
            "remove-dict-confirm",
            &tr_args("common.remove_title", &[("name", &confirm.name)]),
            tr("common.remove_info"),
            tr("common.remove"),
            Message::ConfirmRemove,
            Message::CancelRemove,
        )?;
    }

    Ok(out)
}

/// 一本内置词库：名称 + 「内置，条数」（Windows / Linux 用 ` | `），右边开关加占位空隙与带「⋯」的行对齐。
fn builtin_row(
    ui: &mut Ui<Message>,
    page: &Page,
    name: &str,
    entry: &Entry,
    on: bool,
    toggle: Message,
) -> Result<NodeId, RenderError> {
    let theme = &page.theme;
    let detail = if entry.broken {
        tr("lists.broken").to_owned()
    } else {
        join_details(
            theme.look,
            &[tr("common.builtin"), &entry_count(entry.entries)],
        )
    };
    let toggle_ctrl = switch(page, on && !entry.broken)
        .disabled(entry.broken)
        .build(ui, theme, ("domain", entry.stem.as_str()), toggle)?;
    let spacer = action_spacer(ui, page)?;
    let controls = ui.scene().node(
        Style {
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::CENTER,
            gap: page.gap(10.0),
            ..Style::default()
        },
        Visual::Group,
        &[toggle_ctrl, spacer],
    )?;
    SettingRow::new(name)
        .id(&entry.stem)
        .detail(&detail)
        .control(controls)
        .build(ui, theme)
}

/// 一本导入或下载的词库：可选内联「更新 / 正在更新」状态 + 开关 + 「⋯」菜单。
fn user_row(
    ui: &mut Ui<Message>,
    page: &Page,
    kind: Kind,
    index: usize,
    entry: &Entry,
    on: bool,
    toggle: Message,
) -> Result<NodeId, RenderError> {
    let theme = &page.theme;
    let detail = if entry.broken {
        join_details(theme.look, &[&entry.scheme, tr("lists.broken")])
    } else {
        let license = if entry.license.is_empty() {
            tr("lists.license_unknown").to_owned()
        } else {
            license_label(&entry.license)
        };
        join_details(
            theme.look,
            &[&entry.scheme, &entry_count(entry.entries), &license],
        )
    };
    // 用户的一本可能与内置的、或导入与下载的两本同名，按序号认
    let row_id = format!("{kind:?}-{index}");
    let mut controls = Vec::new();
    if kind == Kind::Dictionary
        && let Some(update_ctrl) = update_control(ui, page, entry)?
    {
        controls.push(update_ctrl);
    }
    controls.push(
        switch(page, on && !entry.broken)
            .disabled(entry.broken)
            .build(ui, theme, ("entry", kind, index), toggle)?,
    );
    let popup = Popup::Entry(kind, index);
    controls.push(Button::new("⋯").build(ui, theme, anchor(popup), Message::OpenMenu(popup))?);
    let control = ui.scene().node(
        Style {
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::CENTER,
            gap: page.gap(10.0),
            ..Style::default()
        },
        Visual::Group,
        &controls,
    )?;
    SettingRow::new(&entry.name)
        .id(&row_id)
        .detail(&detail)
        .control(control)
        .build(ui, theme)
}

/// 若这本已装词库在远端清单里有更新或正在下载更新，返回放在开关前面的状态或「更新」按钮。
fn update_control(
    ui: &mut Ui<Message>,
    page: &Page,
    entry: &Entry,
) -> Result<Option<NodeId>, RenderError> {
    let index = page.settings.dict_index.state();
    let Some(remote) = index
        .items
        .iter()
        .find(|item| item.glossary_language().is_none() && item.stem() == entry.stem)
    else {
        return Ok(None);
    };
    let item = Item::Dict(remote.id.clone());
    match page.settings.download.stage_of(&item) {
        Some(Stage::Downloading { done, total }) => {
            let label = match done.saturating_mul(100).checked_div(total) {
                Some(percent) => {
                    tr_args("dictionaries.updating", &[("percent", &percent.min(100))])
                }
                None => tr("experimental.connecting").to_owned(),
            };
            Ok(Some(secondary_text(ui, page, &label)?))
        }
        Some(Stage::Queued) => Ok(Some(secondary_text(ui, page, tr("download.queued"))?)),
        Some(Stage::Installing) => Ok(Some(secondary_text(
            ui,
            page,
            tr("experimental.installing"),
        )?)),
        _ if remote.version != entry.version && !remote.needs_newer_app() => {
            Ok(Some(Button::new(tr("dictionaries.update")).build(
                ui,
                &page.theme,
                ("dict-update", remote.id.as_str()),
                Message::DownloadDict(remote.id.clone()),
            )?))
        }
        _ => Ok(None),
    }
}

#[cfg(test)]
mod tests {
    use bamboo_slip::taffy::{Dimension, FlexDirection, Size, Style};
    use bamboo_slip::{FontLibrary, Interaction, Key, Look, TextPainter, Ui, Visual, WidgetTheme};

    use super::dictionaries;
    use crate::library::{Entry, Kind};
    use crate::message::Message;
    use crate::settings::Settings;
    use crate::view::Page;
    use crate::view::palette::palette;

    #[test]
    fn switches_align_between_builtin_and_user_rows_across_looks() {
        let dir = std::env::temp_dir().join(format!("qingjian-dict-align-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let config = dir.join("config.toml");
        std::fs::write(&config, "").unwrap();
        let mut settings = Settings::load(config);
        let _ = std::fs::remove_dir_all(&dir);

        settings.library.base = Some(Entry {
            stem: "base".to_owned(),
            name: "基础词库".to_owned(),
            entries: 340_000,
            license: String::new(),
            version: String::new(),
            scheme: String::new(),
            broken: false,
        });
        settings.library.code_words = vec![Entry {
            stem: "custom-wb".to_owned(),
            name: "custom-wb".to_owned(),
            entries: 9_840,
            license: String::new(),
            version: String::new(),
            scheme: "五笔（86）".to_owned(),
            broken: false,
        }];

        let mut text = TextPainter::new(FontLibrary::system("zh-CN").unwrap());
        for look in [Look::Mac, Look::Fluent, Look::Plain] {
            let palette = palette(look, false, false);
            let theme = match look {
                Look::Mac => WidgetTheme::mac(palette.widgets, 1.0),
                Look::Fluent => WidgetTheme::fluent(palette.widgets, 1.0),
                Look::Plain => WidgetTheme::new(palette.widgets, 1.0),
            };
            let page = Page {
                settings: &settings,
                theme,
                palette: &palette,
                scale: 1.0,
                content_width: 600.0,
                window: (800.0, 640.0),
                expand_all: false,
            };
            let mut interaction: Interaction<Message> = Interaction::new();
            let mut ui = Ui::new(&interaction);
            let nodes = dictionaries(&mut ui, &page).unwrap();
            let root = ui
                .scene()
                .node(
                    Style {
                        flex_direction: FlexDirection::Column,
                        size: Size {
                            width: Dimension::length(600.0),
                            height: Dimension::length(640.0),
                        },
                        ..Style::default()
                    },
                    Visual::Group,
                    &nodes,
                )
                .unwrap();
            let (mut scene, elements) = ui.finish();
            scene.layout(root, &mut text).unwrap();
            interaction.attach(&scene, root, elements).unwrap();

            let (builtin_x, ..) = interaction
                .rect(Key::ROOT.child(("domain", "base")))
                .unwrap();
            let (user_x, ..) = interaction
                .rect(Key::ROOT.child(("entry", Kind::CodeWords, 0_usize)))
                .unwrap();
            assert!(
                (builtin_x - user_x).abs() <= 0.5,
                "look={look:?}: builtin switch x={builtin_x} != user switch x={user_x}"
            );
        }
    }
}
