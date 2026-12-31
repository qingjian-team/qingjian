//! 视图：竹青侧栏（logo、搜索、线性图标的导航、竹节标记）+ 右边当前页的设置项，整页可滚。
//! 哪页放哪些项见 docs/design/settings.md。

mod content;
mod help;
pub mod icons;
pub mod look;
mod page;
mod pages;
pub mod palette;
mod parts;
pub mod previews;
mod sidebar;
mod titlebar;

pub use page::Page;
#[cfg(test)]
pub use pages::{about::new_version, more_themes::more_themes};

use bamboo_slip::FontSpec;
use bamboo_slip::taffy::{Dimension, FlexDirection, LengthPercentageAuto, NodeId, Size, Style};
use bamboo_slip::{
    Interact, Interaction, KeyCode, Look, RenderError, Ui, Visual, WidgetColors, WidgetTheme,
};

use crate::i18n::tr;
use crate::message::Message;
use crate::page_id::PageId;
use crate::search::Entry;
use crate::settings::Settings;
use palette::palette;

/// 照系统设置的两套用系统的字号；竹青那套比引擎缺省大一档：13 点的正文在设置里读着吃力。
fn widget_theme(look: Look, colors: WidgetColors, scale: f32) -> WidgetTheme {
    match look {
        Look::Mac => WidgetTheme::mac(colors, scale),
        Look::Fluent => WidgetTheme::fluent(colors, scale),
        Look::Plain => WidgetTheme {
            font: FontSpec::new(15.0, 21.0),
            small: 12.5,
            control_height: 28.0,
            ..WidgetTheme::new(colors, scale)
        },
    }
}

pub fn view(
    ui: &mut Ui<Message>,
    settings: &Settings,
    scale: f32,
    (width, height): (u32, u32),
) -> Result<NodeId, RenderError> {
    let look = look::current();
    let palette = palette(look, settings.system_dark, settings.backdrop);
    let page = Page {
        settings,
        theme: widget_theme(look, palette.widgets, scale),
        palette: &palette,
        scale,
        content_width: content_width(look, width as f32 / scale) * scale,
        window: (width as f32, height as f32),
        expand_all: false,
    };
    let current = settings.page;
    match look {
        Look::Plain => ui.info_links(tr("common.info_hint"), move |title| {
            crate::docs::link(current, title).map(Message::OpenDoc)
        }),
        Look::Mac | Look::Fluent => {
            let hint = if look == Look::Mac {
                tr("common.learn_more")
            } else {
                tr("common.learn_more_details")
            };
            ui.info_links(hint, move |title| {
                crate::docs::inline_link(current, title).map(Message::OpenDoc)
            });
        }
    }
    ui.row_icons(move |title| icons::row_icon(current, title));
    let sidebar = sidebar::sidebar(ui, &page)?;
    let content = content::content(ui, &page)?;
    let (direction, children) = if look == Look::Fluent {
        let bar = titlebar::titlebar(ui, &page)?;
        let body = ui.scene().node(
            Style {
                flex_grow: 1.0,
                flex_direction: FlexDirection::Row,
                size: Size {
                    width: Dimension::percent(1.0),
                    height: Dimension::auto(),
                },
                min_size: Size {
                    width: LengthPercentageAuto::auto(),
                    height: LengthPercentageAuto::length(0.0),
                },
                ..Style::default()
            },
            Visual::Group,
            &[sidebar, content],
        )?;
        (FlexDirection::Column, vec![bar, body])
    } else {
        (FlexDirection::Row, vec![sidebar, content])
    };
    if let Some(popup) = settings.menu
        && let Some(menu) = parts::menus::menu(ui, &page, popup, (width as f32, height as f32))?
    {
        // 菜单挂在浮层队列末尾，盖在当前页打开的弹窗之上（如短语弹窗里的候选位置下拉）
        ui.overlay(menu);
    }
    let root = ui.scene().node(
        Style {
            size: Size {
                width: Dimension::length(width as f32),
                height: Dimension::length(height as f32),
            },
            flex_direction: direction,
            ..Style::default()
        },
        Visual::solid(palette.window, 0.0),
        &children,
    )?;
    let key = ui.key("root");
    let menu_open = settings.menu.is_some();
    let modal_open = settings.phrase.is_some()
        || settings.phrase_delete_confirm.is_some()
        || settings.learned_delete_confirm.is_some()
        || settings.learned_clear_confirm
        || settings.blocked_delete_confirm.is_some()
        || settings.gloss_delete_confirm.is_some()
        || settings.remove_confirm.is_some()
        || settings.gallery.detail.is_some()
        || settings.gallery.removing.is_some();
    // 没存成的那一行还开着、焦点又不在它上面时，Esc 先放弃它
    let inline_cancel = if settings.blocked_edit.is_some() {
        Some(Message::CancelBlockedInline)
    } else if settings.gloss_edit.is_some() {
        Some(Message::CancelGlossInline)
    } else {
        None
    };
    let text_focused = ui.text_focused();
    ui.interact(
        root,
        key,
        Interact::new().on_key(move |press| {
            // 弹窗与菜单的 Esc 由它们自己接；菜单的锚点不在这一页、没画出来时在这里收掉
            if menu_open && press.key == KeyCode::Escape {
                return Some(Message::CloseMenu);
            }
            if press.key == KeyCode::Escape && inline_cancel.is_some() {
                return inline_cancel.clone();
            }
            if !text_focused
                && !menu_open
                && !modal_open
                && press.modifiers.command
                && !press.modifiers.alt
                && !press.modifiers.shift
                && matches!(&press.key, KeyCode::Character(ch) if ch.eq_ignore_ascii_case("z"))
            {
                return Some(Message::Undo);
            }
            let close = press.key == KeyCode::Escape
                || (press.modifiers.command && press.key == KeyCode::Character("w".to_owned()));
            close.then_some(Message::Quit)
        }),
    );
    Ok(root)
}

/// 搜索索引：离屏把每页建一遍，收各页登记的可搜索项（key 与真建时一致），再加上页名本身。
pub fn index(settings: &Settings) -> Vec<Entry> {
    let interaction = Interaction::new();
    let look = look::current();
    let palette = palette(look, false, false);
    let page = Page {
        settings,
        theme: widget_theme(look, palette.widgets, 1.0),
        palette: &palette,
        scale: 1.0,
        content_width: content_width(look, look::window_size(look).0),
        window: look::window_size(look),
        expand_all: true,
    };
    let mut entries = Vec::new();
    for id in PageId::ALL.into_iter().filter(|id| id.shown()) {
        entries.push(Entry {
            page: id,
            key: None,
            title: id.label().to_owned(),
            detail: id.description().map(str::to_owned),
            keywords: Vec::new(),
            region: None,
        });
        let mut ui = Ui::new(&interaction);
        if let Err(error) = page_children(&mut ui, &page, id) {
            tracing::warn!(%error, page = id.label(), "建搜索索引时这页建失败");
        }
        entries.extend(ui.take_searchables().into_iter().map(|item| Entry {
            page: id,
            key: Some(item.key),
            title: item.title,
            detail: item.detail,
            keywords: item.keywords,
            region: item.region,
        }));
    }
    entries
}

fn page_children(
    ui: &mut Ui<Message>,
    page: &Page,
    id: PageId,
) -> Result<Vec<NodeId>, RenderError> {
    Ok(match id {
        PageId::Input => pages::input::input(ui, page)?,
        PageId::Candidates => pages::candidates::candidates(ui, page)?,
        PageId::Language => pages::language::language(ui, page)?,
        PageId::Appearance => pages::appearance::appearance(ui, page)?,
        PageId::MoreThemes => pages::more_themes::more_themes(ui, page)?,
        PageId::Shortcuts => pages::shortcuts::shortcuts(ui, page)?,
        PageId::Words => pages::words::words(ui, page)?,
        PageId::Phrases => pages::phrases::phrases(ui, page)?,
        PageId::Learned => pages::learned::learned(ui, page)?,
        PageId::Blocked => pages::blocked::blocked(ui, page)?,
        PageId::Dictionaries => pages::dictionaries::dictionaries(ui, page)?,
        PageId::MoreDicts => pages::more_dicts::more_dicts(ui, page)?,
        PageId::Glossaries => pages::glossaries::glossaries(ui, page)?,
        PageId::ChineseGloss => pages::chinese_gloss::chinese_gloss(ui, page)?,
        PageId::Codes => pages::codes::codes(ui, page)?,
        PageId::Cloud => pages::cloud::cloud(ui, page)?,
        PageId::Stats => pages::stats::stats(ui, page)?,
        PageId::Vocabulary => pages::vocabulary::vocabulary(ui, page)?,
        PageId::Advanced => pages::advanced::advanced(ui, page)?,
        PageId::Experimental => pages::experimental::experimental(ui, page)?,
        PageId::About => pages::about::about(ui, page)?,
    })
}

/// 右边内容一栏扣掉左右边距后的宽度（点），`window` 是窗口宽（点）。
fn content_width(look: Look, window: f32) -> f32 {
    let width = window - sidebar::width(look) - content::padding(look) * 2.0;
    content::max_width(look).map_or(width, |max| width.min(max))
}

#[cfg(test)]
mod tests {
    use bamboo_slip::{App, Event, FontLibrary, Interaction, Key, TextPainter, Ui};

    use super::{parts, view};
    use crate::message::{Message, Popup};
    use crate::page_id::PageId;
    use crate::settings::Settings;

    #[test]
    fn menu_opened_inside_dialog_sits_above_dialog_overlay() {
        let dir = std::env::temp_dir().join(format!("qingjian-dialog-menu-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let config = dir.join("config.toml");
        std::fs::write(&config, "").unwrap();
        let mut settings = Settings::load(config);
        let _ = std::fs::remove_dir_all(&dir);

        settings.update(Message::Page(PageId::Phrases));
        settings.update(Message::OpenPhrase(None));

        let mut interaction = Interaction::new();
        let mut text = TextPainter::new(FontLibrary::system("zh-CN").unwrap());
        let size = (960, 720);

        let rebuild = |settings: &Settings,
                       interaction: &mut Interaction<Message>,
                       text: &mut TextPainter| {
            let mut ui = Ui::new(interaction);
            let root = view(&mut ui, settings, 1.0, size).unwrap();
            ui.attach_overlays(root).unwrap();
            let (mut scene, elements) = ui.finish();
            scene.layout(root, text).unwrap();
            interaction.attach(&scene, root, elements).unwrap();
        };

        // 第一帧：弹窗先布局，记录「候选位置」按钮的矩形
        rebuild(&settings, &mut interaction, &mut text);
        assert!(
            interaction
                .rect(Key::ROOT.child(parts::menus::anchor(Popup::PhrasePosition)))
                .is_some()
        );

        // 第二帧：打开「候选位置」菜单，确认第 1 项（原本被弹窗盖住）能被命中并选中
        settings.update(Message::OpenMenu(Popup::PhrasePosition));
        rebuild(&settings, &mut interaction, &mut text);
        let (x, y, w, h) = interaction
            .rect(Key::ROOT.child("menu").child(0_usize))
            .expect("候选位置菜单第 1 项应已渲染");
        interaction.handle(&Event::PointerMoved {
            x: x + w / 2.0,
            y: y + h / 2.0,
        });
        interaction.handle(&Event::PointerDown);
        let msgs = interaction.handle(&Event::PointerUp).messages;
        assert!(
            matches!(msgs.as_slice(), [Message::SetPhrasePosition(None)]),
            "点击菜单第 1 项应命中菜单而非被弹窗遮挡，实际收到: {msgs:?}"
        );
    }
}
