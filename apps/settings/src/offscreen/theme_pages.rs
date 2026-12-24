//! 测试：「获取更多主题」页按缓存里的清单列主题、筛选与搜索；三套外观都建得出来。

use std::path::PathBuf;

use bamboo_slip::{App, Edit, Interaction, Look, TextInput, Ui, WidgetTheme};

use crate::message::{FieldId, Message, ThemeMessage};
use crate::page_id::PageId;
use crate::settings::Settings;
use crate::settings::themes::gallery::ThemeGallery;
use crate::view;

const INDEX: &str = r#"{
  "format": 1,
  "tags": {"温暖": {"en": "Warm"}},
  "themes": [
    {"id": "dawn", "name": "晨曦", "author": {"name": "青简", "url": "https://qingjian.app"}, "license": "GPL-3.0-or-later",
     "description": "破晓时分", "version": "0.1.0", "tag": "dawn-v0.1.0", "bytes": 27000, "tags": ["温暖", "风景"],
     "cover": "covers/dawn.webp", "screenshots": ["horizontal.webp"]},
    {"id": "amber", "name": "琥珀", "version": "0.1.0", "tag": "amber-v0.1.0", "bytes": 8000, "tags": ["温暖"],
     "cover": "covers/amber.webp", "min_qingjian": "99.0.0"}
  ]
}"#;

/// 清单写进临时目录当缓存；丢掉时清目录。
struct Fixture {
    settings: Settings,

    dir: PathBuf,
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn fixture(name: &str) -> Fixture {
    let dir = std::env::temp_dir().join(format!("qingjian-themes-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("theme-index.json"), INDEX).unwrap();
    let mut settings = Settings::load(dir.join("config.toml"));
    settings.gallery = ThemeGallery::new(Some(dir.clone()));
    Fixture { settings, dir }
}

fn listed(settings: &Settings) -> Vec<String> {
    settings
        .listed_themes()
        .into_iter()
        .map(|entry| entry.id)
        .collect()
}

#[test]
fn search_and_tags_narrow_the_list() {
    let mut fixture = fixture("filter");
    let settings = &mut fixture.settings;
    assert_eq!(listed(settings), ["dawn", "amber"]);
    settings.update(Message::Theme(ThemeMessage::Tag(Some("风景".to_owned()))));
    assert_eq!(listed(settings), ["dawn"]);
    settings.update(Message::Theme(ThemeMessage::Tag(None)));
    settings.update(Message::Edit(
        FieldId::ThemeSearch,
        Edit::Text(TextInput::Insert("琥".to_owned())),
    ));
    assert_eq!(listed(settings), ["amber"]);
}

/// `expand_all`（建搜索索引用的那种）时不去取图；三套外观、开着详情窗都建得出来。
#[test]
fn page_and_detail_build_in_every_look() {
    let mut fixture = fixture("looks");
    let settings = &mut fixture.settings;
    settings.page = PageId::MoreThemes;
    settings.update(Message::Theme(ThemeMessage::Open("dawn".to_owned())));
    for look in [Look::Mac, Look::Fluent, Look::Plain] {
        let palette = view::palette::palette(look, false, false);
        let theme = match look {
            Look::Mac => WidgetTheme::mac(palette.widgets, 1.0),
            Look::Fluent => WidgetTheme::fluent(palette.widgets, 1.0),
            Look::Plain => WidgetTheme::new(palette.widgets, 1.0),
        };
        let page = view::Page {
            settings,
            theme,
            palette: &palette,
            scale: 1.0,
            content_width: 600.0,
            window: (900.0, 640.0),
            expand_all: true,
        };
        let interaction = Interaction::new();
        let mut ui = Ui::new(&interaction);
        let nodes = view::more_themes(&mut ui, &page).unwrap();
        assert!(!nodes.is_empty(), "{look:?}");
    }
}
