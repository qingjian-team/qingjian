//! 词库页的导入、列出与删除。

use super::*;

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("qingjian-android-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn import_list_and_remove() {
    let data = temp_dir("dict-data");
    let user = temp_dir("dict-user");
    let source = temp_dir("dict-source").join("food.tsv");
    std::fs::write(&source, "螺蛳粉\tluo si fen\t100\n肠粉\tchang fen\t80\n").unwrap();

    let request = DictionaryRequest {
        import: Some(source.display().to_string()),
        remove: None,
    };
    let page = dictionaries(&data, &user, &request);
    assert_eq!(page.message, "已导入「food」，共 2 条");
    assert_eq!(page.imported.len(), 1);
    assert_eq!(page.imported[0].id, "food");
    assert!(page.domains.is_empty());

    let request = DictionaryRequest {
        import: None,
        remove: Some("food".to_owned()),
    };
    let page = dictionaries(&data, &user, &request);
    assert_eq!(page.message, "已删除");
    assert!(page.imported.is_empty());
}

#[test]
fn downloaded_dictionaries_join_mine_after_imported_and_can_be_removed() {
    let data = temp_dir("dict-dl-data");
    let user = temp_dir("dict-dl-user");
    let source = temp_dir("dict-dl-source").join("food.tsv");
    std::fs::write(&source, "螺蛳粉\tluo si fen\t100\n").unwrap();
    let request = DictionaryRequest {
        import: Some(source.display().to_string()),
        remove: None,
    };
    dictionaries(&data, &user, &request);
    std::fs::create_dir_all(downloaded_dir(&user)).unwrap();
    std::fs::copy(
        imported_dir(&user).join("food.qj"),
        downloaded_dir(&user).join("domain-food.qj"),
    )
    .unwrap();

    let page = dictionaries(&data, &user, &DictionaryRequest::default());
    let rows: Vec<(&str, bool)> = page
        .imported
        .iter()
        .map(|entry| (entry.id.as_str(), entry.downloaded))
        .collect();
    assert_eq!(rows, [("food", false), ("domain-food", true)]);

    let request = DictionaryRequest {
        import: None,
        remove: Some("domain-food".to_owned()),
    };
    let page = dictionaries(&data, &user, &request);
    assert_eq!(page.message, "已删除");
    assert!(!downloaded_dir(&user).join("domain-food.qj").exists());
    assert_eq!(page.imported.len(), 1);
}

#[test]
fn import_rejects_files_without_entries() {
    let user = temp_dir("dict-bad");
    let source = user.join("notes.txt");
    std::fs::write(&source, "这不是词库\n").unwrap();
    let message = import_one(&source, &user, &user);
    assert!(message.starts_with("导入失败"), "{message}");
    assert!(files(&imported_dir(&user)).is_empty());
}

#[test]
fn import_word_list_derives_readings_from_the_bundled_dictionary() {
    let data = temp_dir("dict-ref");
    let user = temp_dir("dict-words");
    // 随包的只有基础词库这一份：李 li、三 san
    std::fs::write(data.join("dict.tsv"), "李\tli\t900\n三\tsan\t900\n").unwrap();
    let source = user.join("names.txt");
    std::fs::write(&source, "李三\n囧三\n").unwrap();
    let message = import_one(&source, &data, &user);
    assert_eq!(
        message,
        "已导入「names」，共 1 条；1 条跳过（字不在随包词库）"
    );
    let imported = files(&imported_dir(&user));
    assert_eq!(imported.len(), 1);
    let dictionary = Dictionary::from_path(&imported[0].1).unwrap();
    assert_eq!(dictionary.lookup(&["li", "san"], false)[0].text, "李三");
}
