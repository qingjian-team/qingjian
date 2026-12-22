//! 短语表的搜索、增删改、撤销与导入合并。

use super::*;

#[test]
fn unified_phrase_search_ranks_exact_matches_first() {
    let dir = std::env::temp_dir().join(format!(
        "qingjian-settings-phrase-search-{}",
        std::process::id()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let mut settings = Settings::load(dir.join("config.toml"));
    settings.config.custom_phrases = vec![
        CustomPhrase {
            comment: Some("UI 组件库".to_owned()),
            ..CustomPhrase::new("zj", "组件")
        },
        CustomPhrase::new("uib", "前缀命中"),
        CustomPhrase::new("ui", "界面"),
        CustomPhrase::new("wui", "中间命中"),
    ];
    settings
        .fields
        .insert(FieldId::PhraseSearch, TextEdit::new("ui".to_owned()));
    assert_eq!(settings.matching_phrase_indices(), vec![2, 1, 0, 3]);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn phrase_delete_and_undo_restores_exact_order_and_detects_external_changes() {
    let dir = std::env::temp_dir().join(format!(
        "qingjian-settings-phrase-undo-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let mut settings = Settings::load(dir.join("config.toml"));
    settings
        .write_phrases(&[
            CustomPhrase::new("aa", "一"),
            CustomPhrase::new("bb", "二"),
            CustomPhrase::new("cc", "三"),
        ])
        .unwrap();
    settings.phrase_ids = vec![1, 2, 3];

    settings.delete_phrases(&[0, 2]);
    assert_eq!(settings.config.custom_phrases.len(), 1);
    assert_eq!(settings.config.custom_phrases[0].code, "bb");
    assert!(settings.phrase_undo.offered());

    settings.undo_phrases();
    let codes: Vec<&str> = settings
        .config
        .custom_phrases
        .iter()
        .map(|p| p.code.as_str())
        .collect();
    assert_eq!(codes, ["aa", "bb", "cc"]);

    // 外部改写文件后撤销被安全拒绝并重读磁盘
    settings.delete_phrases(&[1]);
    Config::set_custom_phrases(&settings.path, &[CustomPhrase::new("ext", "外部")]).unwrap();
    settings.undo_phrases();
    assert_eq!(settings.config.custom_phrases.len(), 1);
    assert_eq!(settings.config.custom_phrases[0].code, "ext");

    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn phrase_rivals_only_matches_same_code_and_same_effective_position() {
    let dir = std::env::temp_dir().join(format!(
        "qingjian-settings-phrase-rivals-{}",
        std::process::id()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let mut settings = Settings::load(dir.join("config.toml"));
    settings.config.custom_phrases = vec![
        CustomPhrase::new("dz", "北京"),
        CustomPhrase {
            position: Some(2),
            ..CustomPhrase::new("dz", "上海")
        },
    ];
    settings.open_phrase(None);
    settings
        .fields
        .insert(FieldId::PhraseCode, TextEdit::new("dz"));
    let ed = settings.phrase.clone().unwrap();
    // 默认位置 1 与第一条（空即 1）撞上
    assert!(settings.phrase_has_rivals(&ed));
    // 换到位置 3 时没有同码同位置的竞争条目
    settings.set_phrase_position(Some(3));
    let ed = settings.phrase.clone().unwrap();
    assert!(!settings.phrase_has_rivals(&ed));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn merge_imported_capped_truncates_at_max_phrases_without_rejecting_batch() {
    let base = vec![
        CustomPhrase::new("cp", "C盘"),
        CustomPhrase::new("zhengc", "正常"),
    ];
    let mut imported = Vec::with_capacity(MAX_PHRASES);
    imported.push(CustomPhrase::new("cp", "C盘"));
    for i in 0..(MAX_PHRASES - 1) {
        imported.push(CustomPhrase::new("aa", &format!("词{i}")));
    }
    let (list, added, existing, overflow, reason) = merge_imported_capped(&base, imported);
    assert_eq!(list.len(), MAX_PHRASES);
    assert_eq!(existing, 1);
    assert_eq!(added, MAX_PHRASES - 2);
    assert_eq!(overflow, 1);
    assert!(reason.is_some());
    assert!(validate_phrases(&list).is_ok());
}

#[test]
fn saving_keeps_phrases_added_elsewhere_while_the_window_is_open() {
    let dir = std::env::temp_dir().join(format!(
        "qingjian-settings-phrase-stale-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let mut settings = Settings::load(dir.join("config.toml"));
    settings
        .write_phrases(&[CustomPhrase::new("dz", "地址")])
        .unwrap();
    let outside = [
        CustomPhrase::new("dz", "地址"),
        CustomPhrase::new("sj", "时间"),
    ];
    Config::set_custom_phrases(&settings.path, &outside).unwrap();

    settings.open_phrase(None);
    settings
        .fields
        .insert(FieldId::PhraseCode, TextEdit::new("ee"));
    settings
        .fields
        .insert(FieldId::PhraseText, TextEdit::multiline("："));
    settings.save_phrase(false);
    let codes: Vec<String> = load_phrases(&settings.path)
        .into_iter()
        .map(|p| p.code)
        .collect();
    assert_eq!(codes, ["ee", "dz", "sj"]);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn hundred_thousand_phrases_search_select_all_delete_and_undo() {
    let dir = std::env::temp_dir().join(format!(
        "qingjian-settings-phrase-100k-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let config_path = dir.join("config.toml");

    let mut batch = Vec::with_capacity(MAX_PHRASES);
    for i in 0..MAX_PHRASES {
        let code = if i == 42_000 {
            "target".to_owned()
        } else {
            format!(
                "{}{}{}{}",
                (b'a' + (i / 17_576 % 26) as u8) as char,
                (b'a' + (i / 676 % 26) as u8) as char,
                (b'a' + (i / 26 % 26) as u8) as char,
                (b'a' + (i % 26) as u8) as char,
            )
        };
        batch.push(CustomPhrase::new(&code, &format!("短语{i}")));
    }
    Config::set_custom_phrases(&config_path, &batch).unwrap();

    let mut settings = Settings::load(config_path);
    use bamboo_slip::App;
    settings.update(crate::message::Message::Page(
        crate::page_id::PageId::Phrases,
    ));
    assert_eq!(settings.config.custom_phrases.len(), MAX_PHRASES);

    // 搜索精确命中排第一
    settings
        .fields
        .insert(FieldId::PhraseSearch, TextEdit::new("target"));
    let hits = settings.matching_phrase_indices();
    assert_eq!(hits.first().copied(), Some(42_000));

    // 清空搜索 → 全选 → 触发确认 → 确认删除 → 撤销还原 10 万条
    settings
        .fields
        .insert(FieldId::PhraseSearch, TextEdit::new(String::new()));
    settings.handle_phrase_table(bamboo_slip::TableEvent::SelectAll);
    settings.handle_phrase_table(bamboo_slip::TableEvent::DeleteSelected);
    assert_eq!(
        settings.phrase_delete_confirm.as_ref().map(Vec::len),
        Some(MAX_PHRASES)
    );
    settings.confirm_delete_phrases();
    assert!(settings.config.custom_phrases.is_empty());

    settings.undo_phrases();
    assert_eq!(settings.config.custom_phrases.len(), MAX_PHRASES);
    assert_eq!(settings.config.custom_phrases[42_000].code, "target");

    let _ = std::fs::remove_dir_all(dir);
}

/// 页面开着时候选右键「置顶」往文件里加了一条：之后删除、停用不冲掉它，也不会动错条目；旧的撤销记录作废。
#[test]
fn delete_and_disable_keep_phrases_added_outside_the_page() {
    let dir = std::env::temp_dir().join(format!(
        "qingjian-settings-phrase-outside-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let mut settings = Settings::load(dir.join("config.toml"));
    settings
        .write_phrases(&[CustomPhrase::new("aa", "一"), CustomPhrase::new("bb", "二")])
        .unwrap();
    settings.phrase_ids = vec![1, 2];
    settings.refresh_phrases();
    let pin = |settings: &Settings, code: &str| {
        let mut list = load_phrases(&settings.path);
        list.insert(0, CustomPhrase::new(code, "置顶"));
        Config::set_custom_phrases(&settings.path, &list).unwrap();
    };
    let on_disk = |settings: &Settings| -> Vec<(String, bool)> {
        load_phrases(&settings.path)
            .into_iter()
            .map(|p| (p.code, p.enabled))
            .collect()
    };

    pin(&settings, "pin");
    settings.set_phrases_enabled(&[0], false);
    assert_eq!(
        on_disk(&settings),
        [
            ("pin".to_owned(), true),
            ("aa".to_owned(), false),
            ("bb".to_owned(), true)
        ]
    );

    pin(&settings, "new");
    settings.delete_phrases(&[2]);
    assert_eq!(
        on_disk(&settings),
        [
            ("new".to_owned(), true),
            ("pin".to_owned(), true),
            ("aa".to_owned(), false)
        ]
    );
    assert_eq!(settings.phrase_undo.len(), 1, "外部改动之前的撤销记录作废");
    let _ = std::fs::remove_dir_all(dir);
}
