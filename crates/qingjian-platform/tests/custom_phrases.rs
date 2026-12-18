use qingjian_core::CustomPhrase;
use qingjian_platform::{
    Config, clear_chinese_glossary, export_phrases, export_phrases_tsv, import_chinese_glossary,
    import_phrases, load_chinese_glossary, load_phrases, phrases_path,
};

fn temp_dir(prefix: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "qingjian-{prefix}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn save_roundtrip_preserves_multiline_position_comment_and_rejects_duplicates() {
    let dir = temp_dir("phrases");
    let path = dir.join("config.toml");
    std::fs::write(
        &path,
        "# existing comment\n[general]\npage_size = 5\nfull_width_punctuation = false\n",
    )
    .unwrap();
    let phrases = vec![
        CustomPhrase {
            enabled: false,
            position: Some(3),
            comment: Some("多行\t备注".to_owned()),
            ..CustomPhrase::new("prompt", &"  before\nlong text\t\\end\n ".repeat(4000))
        },
        CustomPhrase {
            weight: 3,
            position: Some(2),
            comment: Some("〔~ 土耳其的一个地方，特洛伊遗址所在地〕".to_owned()),
            ..CustomPhrase::new("ee", "；")
        },
    ];
    Config::set_custom_phrases(&path, &phrases).unwrap();
    assert!(phrases_path(&path).exists());
    let parsed = Config::load(&path).unwrap();
    assert_eq!(parsed.custom_phrases, phrases);
    assert!(!parsed.general.full_width_punctuation);
    assert_eq!(parsed.general.page_size(), 5);
    // 独立存储不膨胀 config.toml，原注释与配置完全保持不动
    let config_text = std::fs::read_to_string(&path).unwrap();
    assert!(config_text.contains("# existing comment"));
    assert!(!config_text.contains("[[custom_phrases]]"));

    let store_before = std::fs::read_to_string(phrases_path(&path)).unwrap();
    let mut invalid = phrases.clone();
    invalid.push(phrases[1].clone());
    let error = Config::set_custom_phrases(&path, &invalid).unwrap_err();
    assert!(error.contains("ee"));
    assert_eq!(
        std::fs::read_to_string(phrases_path(&path)).unwrap(),
        store_before
    );
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn legacy_toml_phrases_auto_migrate_while_keeping_bad_entries_and_comments() {
    let dir = temp_dir("phrases-migrate");
    let path = dir.join("config.toml");
    std::fs::write(
        &path,
        "# global\n[general]\nscheme = \"xiaohe\" # scheme\n\n\
         [[custom_phrases]]\ncode = \"ww\"\ntext = \"；\"\nposition = 1\n\n\
         [[custom_phrases]] # 越界\ncode = \"ddz\"\ntext = \"等等\"\nposition = 10\n\n\
         [[custom_phrases]]\ncode = \"yx\"\ntext = 42\nposition = 1\n\n\
         [[custom_phrases]]\ncode = \"dz\"\ntext = \"地址\"\nposition = 2\n",
    )
    .unwrap();
    let loaded = Config::load(&path).unwrap();
    assert_eq!(loaded.general.scheme, "xiaohe");
    let codes: Vec<_> = loaded
        .custom_phrases
        .iter()
        .map(|p| (p.code.as_str(), p.position, p.weight))
        .collect();
    // 只写位置的老条目换成权重，不当固定候选位置
    assert_eq!(codes, [("ww", None, 10), ("dz", None, 9)]);
    assert!(phrases_path(&path).exists());
    assert_eq!(load_phrases(&path), loaded.custom_phrases);

    // 迁移后 config.toml 保留原有注释与写错的旧条目，合法条目已迁出
    let saved_config = std::fs::read_to_string(&path).unwrap();
    assert!(saved_config.contains("# global"));
    assert!(saved_config.contains("# scheme"));
    assert!(saved_config.contains("[[custom_phrases]] # 越界"));
    assert!(saved_config.contains("code = \"ddz\"") && saved_config.contains("position = 10"));
    assert!(saved_config.contains("code = \"yx\"") && saved_config.contains("text = 42"));
    assert!(!saved_config.contains("code = \"ww\""));
    assert!(!saved_config.contains("code = \"dz\""));

    let mut phrases = loaded.custom_phrases;
    phrases[0].enabled = false;
    Config::set_custom_phrases(&path, &phrases).unwrap();
    assert_eq!(Config::load(&path).unwrap().custom_phrases, phrases);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn custom_log_source_preserves_existing_shortcut_encoding() {
    use qingjian_core::InputSource;
    assert_eq!(
        serde_json::to_string(&InputSource::Custom).unwrap(),
        "\"custom\""
    );
    assert_eq!(
        serde_json::from_str::<InputSource>("\"custom\"").unwrap(),
        InputSource::Custom
    );
    assert_eq!(
        serde_json::from_str::<InputSource>("\"shortcut\"").unwrap(),
        InputSource::Shortcut
    );
}

#[test]
fn exported_phrases_toml_and_tsv_import_back_and_configs_are_refused() {
    let phrases = vec![
        CustomPhrase {
            weight: 30,
            enabled: false,
            position: Some(2),
            comment: Some("带注释的短语".to_owned()),
            ..CustomPhrase::new("dz", "第一行\n第二行 \"引号\" $(Year)")
        },
        CustomPhrase::new("ee", "；"),
    ];
    let exported_toml = export_phrases(&phrases);
    assert_eq!(
        import_phrases(&exported_toml).unwrap(),
        (phrases.clone(), Vec::new())
    );
    let exported_tsv = export_phrases_tsv(&phrases);
    assert_eq!(
        import_phrases(&exported_tsv).unwrap(),
        (phrases, Vec::new())
    );

    let bad = "[[custom_phrases]]\ncode = 'ee'\ntext = '：'\n\n\
               [[custom_phrases]]\ncode = 'A1'\ntext = '写错的'\n\n\
               [[custom_phrases]]\ncode = 'ee'\ntext = '：'\n";
    bamboo_slip_i18n::pin_locale("zh-Hans");
    let (read, skipped) = import_phrases(bad).unwrap();
    assert_eq!(read, vec![CustomPhrase::new("ee", "：")]);
    assert_eq!(skipped.len(), 2);
    assert!(
        skipped[0].starts_with("第 2 条：输入码须为"),
        "{}",
        skipped[0]
    );
    assert!(skipped[1].starts_with("第 3 条："), "{}", skipped[1]);
    let config = format!("[general]\npage_size = 5\n\n{bad}");
    assert!(import_phrases(&config).unwrap_err().contains("配置文件"));
    assert!(import_phrases("[general]\n").is_err());
    assert!(import_phrases("").is_err());
}

#[test]
fn phrase_files_saved_with_a_bom_import_clean() {
    let (read, _) = import_phrases("\u{feff}你好\tnh\t5\n").unwrap();
    assert_eq!(read[0].text, "你好");
    let exported = export_phrases(&[CustomPhrase::new("nh", "你好")]);
    let (read, _) = import_phrases(&format!("\u{feff}{exported}")).unwrap();
    assert_eq!(read, vec![CustomPhrase::new("nh", "你好")]);
}

/// 一行一条、Tab 分列：文字、输入码、权重（可省）、注释（可省）；五列时第四列是候选位置、第五列是注释。
/// 与 Rime `custom_phrase.txt` 同一种写法：文件头与 `#` 注释跳过，权重夹到 1–999。
#[test]
fn plain_tsv_imports_weights_positions_and_comments() {
    let source = "# Rime table\n---\nname: custom_phrase\n...\n\n\
                  地址\tdz\t1\n\
                  青简输入法\tqj\t5000\n\
                  没码\n\
                  你好\tnh\n\
                  恰纳加菜\tqnjl\t100\t〔~ 土耳其的一个地方，特洛伊遗址所在地〕\n\
                  放第二位\tfde\t20\t2\t自定义说明\n\
                  ⑪\tyq11\n";
    bamboo_slip_i18n::pin_locale("zh-Hans");
    let (read, skipped) = import_phrases(source).unwrap();
    assert_eq!(
        read,
        vec![
            CustomPhrase {
                weight: 1,
                ..CustomPhrase::new("dz", "地址")
            },
            CustomPhrase {
                weight: 999,
                ..CustomPhrase::new("qj", "青简输入法")
            },
            CustomPhrase::new("nh", "你好"),
            CustomPhrase {
                weight: 100,
                comment: Some("〔~ 土耳其的一个地方，特洛伊遗址所在地〕".to_owned()),
                ..CustomPhrase::new("qnjl", "恰纳加菜")
            },
            CustomPhrase {
                weight: 20,
                position: Some(2),
                comment: Some("自定义说明".to_owned()),
                ..CustomPhrase::new("fde", "放第二位")
            },
        ]
    );
    // #857：跳过的要说清是哪一行、为什么
    assert_eq!(skipped.len(), 2);
    assert_eq!(skipped[0], "第 8 行「没码」：文字与输入码之间要用 Tab 隔开");
    assert!(
        skipped[1].starts_with("第 12 行「⑪」：输入码须为 1–") && skipped[1].contains("不能带数字"),
        "{}",
        skipped[1]
    );
}

/// 10 万条自定义短语的导入、写盘与重读是线性的：上限给得很宽，只拦平方级的退化。
#[test]
fn hundred_thousand_phrases_import_save_and_reload_fast() {
    let dir = temp_dir("phrases-100k");
    let path = dir.join("config.toml");
    let mut source = String::with_capacity(100_000 * 24);
    for i in 0..100_000usize {
        // 生成唯一小写字母码（如 aaaaaa .. ）
        let mut n = i;
        let mut code = [b'a'; 6];
        for ch in code.iter_mut().rev() {
            *ch = b'a' + (n % 26) as u8;
            n /= 26;
        }
        let code = std::str::from_utf8(&code).unwrap();
        source.push_str(&format!("短语{i}\t{code}\t10\n"));
    }

    let start = std::time::Instant::now();
    let (imported, skipped) = import_phrases(&source).unwrap();
    assert!(skipped.is_empty());
    assert_eq!(imported.len(), 100_000);
    Config::set_custom_phrases(&path, &imported).unwrap();
    let reloaded = load_phrases(&path);
    assert_eq!(reloaded.len(), 100_000);
    let elapsed = start.elapsed();
    assert!(
        elapsed.as_secs() < 15,
        "100k phrases round-trip took too long: {elapsed:?}"
    );
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn chinese_glossary_imports_persists_and_clears() {
    let dir = temp_dir("chinese-gloss");
    let path = dir.join("config.toml");
    assert!(load_chinese_glossary(&path).is_empty());

    let (changed, skipped, total) = import_chinese_glossary(
        &path,
        "恰纳加菜\t〔~ 土耳其的一个地方，特洛伊遗址所在地〕\n敲\t从高处向下打\n无效行\n",
    )
    .unwrap();
    assert_eq!((changed, skipped, total), (2, 1, 2));

    let loaded = load_chinese_glossary(&path);
    assert_eq!(
        loaded.get("恰纳加菜"),
        Some("〔~ 土耳其的一个地方，特洛伊遗址所在地〕")
    );
    assert_eq!(loaded.get("敲"), Some("从高处向下打"));

    clear_chinese_glossary(&path).unwrap();
    assert!(load_chinese_glossary(&path).is_empty());
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn bracket_list_imports_multi_candidates_in_order() {
    let source = "\
# 一行多候选（#1323）
---
name: symbols_demo
...
vv: [ü, ǖ, ǘ, ǚ, ǜ, ṽ, ᵛ] # 行尾注释
'sym': [\",\", \"a, b\", ']']
v1: [①, ②]
dup: [甲, 甲, 乙]
恰纳加菜\tqnjl\t10\t\t与常规 TSV 混写
";
    let (phrases, skipped) = import_phrases(source).unwrap();
    let vv: Vec<&str> = phrases
        .iter()
        .filter(|p| p.code == "vv")
        .map(|p| p.text.as_str())
        .collect();
    assert_eq!(vv, ["ü", "ǖ", "ǘ", "ǚ", "ǜ", "ṽ", "ᵛ"]);

    let sym: Vec<&str> = phrases
        .iter()
        .filter(|p| p.code == "sym")
        .map(|p| p.text.as_str())
        .collect();
    assert_eq!(sym, [",", "a, b", "]"]);

    let dup: Vec<&str> = phrases
        .iter()
        .filter(|p| p.code == "dup")
        .map(|p| p.text.as_str())
        .collect();
    assert_eq!(dup, ["甲", "乙"]);

    let qnjl = phrases.iter().find(|p| p.code == "qnjl").unwrap();
    assert_eq!(qnjl.text, "恰纳加菜");
    assert_eq!(qnjl.comment.as_deref(), Some("与常规 TSV 混写"));

    // v1 两条因含数字编码跳过，dup 重复的「甲」跳过
    assert_eq!(skipped.len(), 3, "skipped = {skipped:?}");
}

#[test]
fn bracket_list_keeps_hashes_quotes_and_trims_after_quoted_items() {
    let source = "fh: [#, ＃, don't, x] # 注释 [a]\nyh: [\"a\" , 'b' ]\n没收尾: [a, b\n";
    let (phrases, skipped) = import_phrases(source).unwrap();
    let texts: Vec<&str> = phrases.iter().map(|p| p.text.as_str()).collect();
    assert_eq!(texts, ["#", "＃", "don't", "x", "a", "b"]);
    assert_eq!(skipped.len(), 1);
}

/// 写进 `config.toml` 的短语并进独立文件，不会因为独立文件已经在了就被忽略或删掉。
#[test]
fn phrases_written_in_config_join_the_existing_store() {
    let dir = temp_dir("phrases-inline");
    let path = dir.join("config.toml");
    Config::set_custom_phrases(&path, &[CustomPhrase::new("dz", "地址")]).unwrap();
    std::fs::write(
        &path,
        "[general]\npage_size = 5\n\n[[custom_phrases]]\ncode = 'dz'\ntext = '地址'\n\n\
         [[custom_phrases]]\ncode = 'ee'\ntext = '：'\n",
    )
    .unwrap();
    let expected = vec![
        CustomPhrase::new("dz", "地址"),
        CustomPhrase::new("ee", "："),
    ];
    assert_eq!(Config::load(&path).unwrap().custom_phrases, expected);
    assert_eq!(load_phrases(&path), expected);
    assert!(
        !std::fs::read_to_string(&path)
            .unwrap()
            .contains("[[custom_phrases]]")
    );
    std::fs::remove_dir_all(dir).unwrap();
}

/// 手改坏的行保存后还在；整个文件读不了时拒绝保存，不拿空表盖掉它。
#[test]
fn saving_never_discards_what_could_not_be_read() {
    let dir = temp_dir("phrases-damaged");
    let path = dir.join("config.toml");
    let store = phrases_path(&path);
    Config::set_custom_phrases(&path, &[CustomPhrase::new("dz", "地址")]).unwrap();
    let mut text = std::fs::read_to_string(&store).unwrap();
    text.push_str("ee\t：\t很高\t1\t\t\n");
    std::fs::write(&store, &text).unwrap();
    let phrases = load_phrases(&path);
    assert_eq!(phrases.len(), 1);
    for _ in 0..2 {
        Config::set_custom_phrases(&path, &phrases).unwrap();
    }
    let saved = std::fs::read_to_string(&store).unwrap();
    assert_eq!(saved.matches("ee\t：\t很高").count(), 1);

    let not_utf8 = b"dz\t\xb5\xd8\xd6\xb7\n";
    std::fs::write(&store, not_utf8).unwrap();
    assert!(Config::set_custom_phrases(&path, &phrases).is_err());
    assert_eq!(std::fs::read(&store).unwrap(), not_utf8);

    let gloss = dir.join("chinese-gloss.tsv");
    std::fs::write(&gloss, not_utf8).unwrap();
    assert!(import_chinese_glossary(&path, "敲\t叩击\n").is_err());
    assert_eq!(std::fs::read(&gloss).unwrap(), not_utf8);
    std::fs::remove_dir_all(dir).unwrap();
}
