//! 设置程序启动：配置文件写坏了也要打得开，下线的取值改写成现在的。

use qingjian_platform::{Config, LocalModel};

use super::Settings;

fn temp_config(name: &str, text: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("qingjian-settings-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("config.toml");
    std::fs::write(&path, text).unwrap();
    path
}

/// 语法错、类型错都按缺省值打开并记下错误，文件原样不动；每页都建得出来（顶上多一条提示）。
#[test]
fn a_broken_config_still_opens_with_defaults() {
    for (name, text) in [
        ("syntax", "[general\npage_size = 5\n"),
        ("type", "[general]\npage_size = \"五\"\n"),
    ] {
        let path = temp_config(name, text);
        let settings = Settings::load(path.clone());
        assert!(settings.config_error.is_some(), "{name}");
        assert_eq!(settings.config, Config::default(), "{name}");
        let _ = crate::view::index(&settings);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), text, "{name}");
        std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }
}

#[test]
fn retired_zhiwei_is_rewritten_on_start() {
    let path = temp_config("zhiwei", "[model]\nenabled = true\nname = \"zhiwei\"\n");
    let settings = Settings::load(path.clone());
    assert!(settings.config_error.is_none());
    assert_eq!(settings.config.model.name, LocalModel::Tongbian);
    assert!(
        std::fs::read_to_string(&path)
            .unwrap()
            .contains("name = \"tongbian\"")
    );
    std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
}

#[test]
fn auto_phrase_controls_write_shared_settings_and_are_searchable() {
    use crate::message::Message;
    use bamboo_slip::App;

    let path = temp_config("auto-phrase", "");
    let mut settings = Settings::load(path.clone());
    settings.update(Message::set("auto_phrase", "enabled", false));
    settings.update(Message::set("auto_phrase", "max_chars", 10_i64));
    assert!(!settings.config.auto_phrase.enabled);
    assert_eq!(settings.config.auto_phrase.max_chars, 10);
    assert_eq!(
        Config::load(&path).unwrap().auto_phrase,
        settings.config.auto_phrase
    );
    let index = crate::view::index(&settings);
    assert_eq!(
        index
            .iter()
            .any(|entry| entry.title == crate::i18n::tr("input.auto_phrase")),
        crate::support::Feature::Schemes.here()
    );
    assert_eq!(
        index
            .iter()
            .any(|entry| entry.title == crate::i18n::tr("input.auto_phrase_length")),
        crate::support::Feature::Schemes.here()
    );
    std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
}

/// 设置开着时候选右键加的屏蔽词，在设置页再删一条之后还在。
#[test]
fn blocked_words_keep_entries_added_outside_the_settings_page() {
    use crate::message::Message;
    use bamboo_slip::App;

    let path = temp_config("blocked", "[dictionaries]\nblocked = [\"优惠券\"]\n");
    let mut settings = Settings::load(path.clone());
    let word = |text| qingjian_core::BlockedWord::containing(text).unwrap();
    Config::set_blocked_words(&path, &[word("优惠券"), word("代金券")]).unwrap();
    settings.update(Message::DeleteBlockedDirect(vec![0]));
    assert_eq!(Config::load(&path).unwrap().blocked_words, [word("代金券")]);
    std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
}

/// 切主题时把旧版 `[general] font` 迁到原主题名下，新主题回到「跟随主题」，切回原主题仍记住原字体。
#[test]
fn per_theme_font_migrates_legacy_and_remembers_each_theme() {
    use crate::message::Message;
    use bamboo_slip::App;
    use qingjian_platform::FontSlot;

    let path = temp_config(
        "per-theme-font",
        "[general]\ntheme = \"qingjian\"\nfont = \"Maple Mono NF CN\"\n",
    );
    let mut settings = Settings::load(path.clone());
    assert_eq!(
        settings.config.active_font(FontSlot::Candidate),
        "Maple Mono NF CN"
    );

    // 切去像素主题：旧全局 font 迁到 qingjian，像素主题回到「跟随主题」
    settings.update(Message::set("general", "theme", "retro-pixel"));
    assert_eq!(settings.config.general.font, "");
    assert_eq!(settings.config.active_font(FontSlot::Candidate), "");
    assert_eq!(
        settings
            .config
            .font_for_theme("qingjian", FontSlot::Candidate),
        "Maple Mono NF CN"
    );

    // 像素主题单独选一款字体，再切回 qingjian 与樱花各自独立记忆
    settings.update(Message::SetThemeFont(
        FontSlot::Candidate,
        "Helvetica".to_owned(),
    ));
    assert_eq!(
        settings.config.active_font(FontSlot::Candidate),
        "Helvetica"
    );

    settings.update(Message::set("general", "theme", "qingjian"));
    assert_eq!(
        settings.config.active_font(FontSlot::Candidate),
        "Maple Mono NF CN"
    );

    settings.update(Message::set("general", "theme", "sakura"));
    assert_eq!(settings.config.active_font(FontSlot::Candidate), "");

    std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
}

/// 译文与候选调大后，跟着变大的拼音与序号显示实际字号，加一档是在它上面加，不会反而变小。
#[test]
fn stepping_a_followed_size_starts_from_what_is_drawn() {
    use crate::message::{Message, TextKind};
    use bamboo_slip::App;

    let path = temp_config(
        "followed-sizes",
        "[general]\ntheme = \"qingjian\"\ncandidate_font_size = 32\nannotation_font_size = 24\n",
    );
    let mut settings = Settings::load(path.clone());
    assert_eq!(settings.size(TextKind::Preedit), 24.0);
    assert_eq!(settings.size(TextKind::Index), 22.0);
    settings.update(Message::Size(TextKind::Preedit, 1));
    settings.update(Message::Size(TextKind::Index, 1));
    assert_eq!(settings.size(TextKind::Preedit), 25.0);
    assert_eq!(settings.size(TextKind::Index), 23.0);

    std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
}

/// 四组互不影响：选字体只写自己那一处，恢复只清自己的字号与粗细、不动字体。
#[test]
fn candidate_and_annotation_text_are_set_and_reset_separately() {
    use crate::message::{Message, TextKind};
    use bamboo_slip::App;
    use qingjian_platform::FontSlot;

    let path = temp_config("text-groups", "[general]\ntheme = \"qingjian\"\n");
    let mut settings = Settings::load(path.clone());
    settings.update(Message::SetThemeFont(
        FontSlot::Annotation,
        "Georgia".to_owned(),
    ));
    settings.update(Message::SetThemeFont(FontSlot::Preedit, "Menlo".to_owned()));
    settings.update(Message::SetThemeFont(
        FontSlot::Index,
        "Helvetica".to_owned(),
    ));
    let fonts = FontSlot::ALL.map(|slot| settings.config.active_font(slot).to_owned());
    assert_eq!(fonts, ["", "", "Menlo", "Georgia", "", "Helvetica"]);

    for kind in [
        TextKind::Candidate,
        TextKind::Preedit,
        TextKind::Annotation,
        TextKind::Index,
    ] {
        settings.update(Message::Weight(kind, 1));
        settings.update(Message::Size(kind, 1));
    }
    settings.update(Message::ResetSizes(TextKind::Annotation));
    let general = &settings.config.general;
    assert_eq!(general.annotation_font_weight(), None);
    assert_eq!(general.annotation_font_size.get(), None);
    assert_eq!(general.candidate_font_weight(), Some(450));
    assert_eq!(general.preedit_font_weight(), Some(450));
    assert_eq!(general.index_font_weight(), Some(450));
    assert!(general.candidate_font_size.get().is_some());
    assert!(general.preedit_font_size.get().is_some());
    assert!(general.index_font_size.get().is_some());
    assert_eq!(settings.config.active_font(FontSlot::Annotation), "Georgia");
    assert_eq!(settings.config.active_font(FontSlot::Preedit), "Menlo");
    assert_eq!(settings.config.active_font(FontSlot::Index), "Helvetica");

    std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
}

/// 下一级页的前进后退按浏览历史走；搜索索引能搜到下一级页与里面的设置项，且不重复列总页导航行。
#[test]
fn words_subpages_support_history_and_search() {
    use crate::message::Message;
    use crate::page_id::PageId;
    use bamboo_slip::App;

    let path = temp_config("words-subpages", "");
    let mut settings = Settings::load(path.clone());

    assert_eq!(PageId::Phrases.parent(), Some(PageId::Words));
    assert_eq!(PageId::Dictionaries.parent(), Some(PageId::Words));
    assert_eq!(PageId::ChineseGloss.parent(), Some(PageId::Words));
    assert_eq!(PageId::Words.parent(), None);

    // 浏览历史：Input -> Words -> Phrases -> Back(Words) -> Forward(Phrases)
    settings.update(Message::Page(PageId::Words));
    settings.update(Message::Page(PageId::Phrases));
    assert_eq!(settings.page, PageId::Phrases);
    settings.update(Message::Back);
    assert_eq!(settings.page, PageId::Words);
    settings.update(Message::Forward);
    assert_eq!(settings.page, PageId::Phrases);

    // 历史为空时在下一级页点返回，回到上级总页
    settings.back.clear();
    settings.forward.clear();
    settings.update(Message::Back);
    assert_eq!(settings.page, PageId::Words);
    settings.update(Message::Forward);
    assert_eq!(settings.page, PageId::Phrases);

    // 搜索索引包含下一级页本身与页内项，但不把总页上的入口行重复登记
    let index = crate::view::index(&settings);
    let phrases_hits: Vec<_> = index
        .iter()
        .filter(|entry| entry.title == PageId::Phrases.label())
        .collect();
    assert_eq!(phrases_hits.len(), 1);
    assert_eq!(phrases_hits[0].page, PageId::Phrases);
    assert!(
        index
            .iter()
            .any(|entry| entry.page == PageId::ChineseGloss && entry.key.is_none())
    );
    assert!(index.iter().any(|entry| {
        entry.page == PageId::Dictionaries && entry.title == crate::i18n::tr("dictionaries.import")
    }));

    std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
}

/// 快捷键页的「恢复默认」把纠错提示的采用键恢复成 Ctrl+Shift+J，但不改输入页的总开关。
#[test]
fn reset_shortcuts_restores_transpose_hint_key_but_not_master_switch() {
    use crate::message::Message;
    use crate::support::Feature;
    use bamboo_slip::App;
    use qingjian_platform::KeyCombo;

    let path = temp_config("transpose-reset", "");
    let mut settings = Settings::load(path.clone());
    settings.update(Message::set("general", "transpose_hint", true));
    settings.update(Message::set(
        "shortcut",
        "accept_transpose_hint",
        "ctrl+shift+k",
    ));
    settings.update(Message::ResetShortcuts);
    let saved = Config::load(&path).unwrap();
    assert!(
        saved.general.transpose_hint,
        "总开关由输入页负责，不随快捷键重置"
    );
    if Feature::TransposeHint.here() {
        assert_eq!(
            saved.shortcut.accept_transpose_hint,
            Some(KeyCombo::TRANSPOSE_HINT_DEFAULT)
        );
    } else {
        assert_eq!(
            saved.shortcut.accept_transpose_hint,
            Some(KeyCombo {
                modifiers: qingjian_platform::Modifiers::SHIFT_CONTROL,
                key: 'k',
            })
        );
    }
    std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
}
