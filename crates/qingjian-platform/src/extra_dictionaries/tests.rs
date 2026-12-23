//! 附加词库的列出与合并的测试。

use super::*;
use qingjian_dictionary::GENERAL_DICTIONARY;

#[test]
fn list_prefers_packed_over_tsv_with_same_stem() {
    let dir = std::env::temp_dir().join(format!("qingjian-extra-dicts-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    for name in ["idioms.qj", "idioms.tsv", "food.tsv", "notes.txt"] {
        std::fs::write(dir.join(name), b"").unwrap();
    }

    let listed = list(&dir);
    let names: Vec<(&str, &str)> = listed
        .iter()
        .map(|(stem, path)| (stem.as_str(), path.file_name().unwrap().to_str().unwrap()))
        .collect();
    assert_eq!(names, [("food", "food.tsv"), ("idioms", "idioms.qj")]);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn list_skips_hidden_files() {
    let dir = std::env::temp_dir().join(format!("qingjian-dot-dicts-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    for name in ["._idioms.qj", ".hidden.qj", "idioms.qj"] {
        std::fs::write(dir.join(name), b"").unwrap();
    }

    let listed = list(&dir);
    let names: Vec<(&str, &str)> = listed
        .iter()
        .map(|(stem, path)| (stem.as_str(), path.file_name().unwrap().to_str().unwrap()))
        .collect();
    assert_eq!(names, [("idioms", "idioms.qj")]);
    let _ = std::fs::remove_dir_all(&dir);
}

/// 通用大词库在用户目录里（设置里下载的）时也按补充词库排在主词库后面；别的用户词库照常。
#[test]
fn general_dictionary_in_user_dir_stays_secondary() {
    let dir = std::env::temp_dir().join(format!("qingjian-user-general-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join(format!("{GENERAL_DICTIONARY}.tsv")),
        "按照规定\tan zhao gui ding\t10\n",
    )
    .unwrap();
    std::fs::write(dir.join("law.tsv"), "合同法\the tong fa\t10\n").unwrap();

    let loaded = load(None, &[], &[dir.as_path()], &DictionariesConfig::default());
    let secondary: Vec<bool> = loaded.iter().map(Dictionary::is_secondary).collect();
    assert_eq!(secondary, [true, false]);
    let _ = std::fs::remove_dir_all(&dir);
}

/// 随包和用户目录里都有通用大词库时只挂随包那本；随包的被关掉时用户那本也不挂（同一个开关）。
#[test]
fn bundled_general_dictionary_shadows_user_copy() {
    let root =
        std::env::temp_dir().join(format!("qingjian-bundled-general-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let (bundled, user) = (root.join("bundled"), root.join("user"));
    for dir in [&bundled, &user] {
        std::fs::create_dir_all(dir).unwrap();
        std::fs::write(
            dir.join(format!("{GENERAL_DICTIONARY}.tsv")),
            "按照规定\tan zhao gui ding\t10\n",
        )
        .unwrap();
    }
    std::fs::write(user.join("law.tsv"), "合同法\the tong fa\t10\n").unwrap();

    let loaded = load(
        Some(&bundled),
        &[],
        &[user.as_path()],
        &DictionariesConfig::default(),
    );
    let secondary: Vec<bool> = loaded.iter().map(Dictionary::is_secondary).collect();
    assert_eq!(secondary, [true, false]);

    let off = DictionariesConfig {
        disabled: vec![GENERAL_DICTIONARY.to_owned()],
        ..DictionariesConfig::default()
    };
    let loaded = load(Some(&bundled), &[], &[user.as_path()], &off);
    let secondary: Vec<bool> = loaded.iter().map(Dictionary::is_secondary).collect();
    assert_eq!(secondary, [false]);
    let _ = std::fs::remove_dir_all(&root);
}

fn write_versioned_qj(path: &Path, line: &str, version: &str) {
    let dict = Dictionary::parse(line).unwrap();
    let meta = qingjian_format::Metadata {
        name: path.file_stem().unwrap().to_str().unwrap().to_owned(),
        version: version.to_owned(),
        ..Default::default()
    };
    dict.write_qj(path, &meta).unwrap();
}

/// 旧版下载目录残留的 `base.qj` 不得再作为附加词库叠加到随包主词库上。
#[test]
fn skips_stale_downloaded_base_dictionary() {
    let root = std::env::temp_dir().join(format!("qingjian-stale-base-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let downloads = root.join("downloads");
    std::fs::create_dir_all(&downloads).unwrap();
    write_versioned_qj(
        &downloads.join("base.qj"),
        "我得到\two dei dao\t50\n",
        "1.0.0",
    );
    write_versioned_qj(
        &downloads.join("law.qj"),
        "合同法\the tong fa\t10\n",
        "1.0.0",
    );

    let loaded = load(
        None,
        &[],
        &[downloads.as_path()],
        &DictionariesConfig::default(),
    );
    assert_eq!(loaded.len(), 1);
    assert!(
        loaded[0]
            .lookup(&["he", "tong", "fa"], false)
            .iter()
            .any(|m| m.text == "合同法")
    );
    let _ = std::fs::remove_dir_all(&root);
}

/// 随包通用词库与领域词库同名冲突时只挂一份：旧版下载副本跳过，严格更新的下载副本替换随包版。
#[test]
fn deduplicates_bundled_and_downloaded_dicts_by_version() {
    let root = std::env::temp_dir().join(format!("qingjian-version-dedup-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let (bundled, downloads) = (root.join("bundled"), root.join("downloads"));
    std::fs::create_dir_all(&bundled).unwrap();
    std::fs::create_dir_all(&downloads).unwrap();

    write_versioned_qj(
        &bundled.join(format!("{GENERAL_DICTIONARY}.qj")),
        "随包旧词\tsui bao jiu ci\t10\n",
        "1.0.1",
    );
    write_versioned_qj(
        &downloads.join(format!("{GENERAL_DICTIONARY}.qj")),
        "下载新词\txia zai xin ci\t10\n",
        "1.0.2",
    );
    write_versioned_qj(
        &bundled.join("idioms.qj"),
        "新版成语\txin ban cheng yu\t10\n",
        "1.0.2",
    );
    write_versioned_qj(
        &downloads.join("idioms.qj"),
        "旧版成语\tjiu ban cheng yu\t10\n",
        "1.0.1",
    );

    let config = DictionariesConfig {
        domains: vec!["idioms".to_owned()],
        ..DictionariesConfig::default()
    };
    let loaded = load(Some(&bundled), &[], &[downloads.as_path()], &config);
    assert_eq!(loaded.len(), 2, "同名词库不得双挂");
    let general = loaded.iter().find(|d| d.is_secondary()).unwrap();
    assert!(
        !general
            .lookup(&["xia", "zai", "xin", "ci"], false)
            .is_empty(),
        "严格更新的下载版 general 应替换随包版"
    );
    assert!(
        general
            .lookup(&["sui", "bao", "jiu", "ci"], false)
            .is_empty()
    );

    let idioms = loaded.iter().find(|d| !d.is_secondary()).unwrap();
    assert!(
        !idioms
            .lookup(&["xin", "ban", "cheng", "yu"], false)
            .is_empty(),
        "随包版 idioms 更新，应跳过旧版下载副本"
    );
    assert!(
        idioms
            .lookup(&["jiu", "ban", "cheng", "yu"], false)
            .is_empty()
    );

    // 随包领域词库未启用时，下载目录里的同名旧副本也不得绕过开关被加载
    let off_domains = DictionariesConfig {
        domains: Vec::new(),
        ..DictionariesConfig::default()
    };
    let loaded_off = load(Some(&bundled), &[], &[downloads.as_path()], &off_domains);
    assert_eq!(loaded_off.len(), 1);
    assert!(loaded_off[0].is_secondary());

    // 用户放在 custom/dicts/ 里的同名词库（如无版本号的 idioms.tsv、base.tsv），
    // 即使随包领域词库关着或与随包同名，也必须正常加载，不得被静默跳过
    let custom = root.join("custom");
    std::fs::create_dir_all(&custom).unwrap();
    std::fs::write(
        custom.join("idioms.tsv"),
        "自定义成语\tzi ding yi cheng yu\t10\n",
    )
    .unwrap();
    std::fs::write(
        custom.join("base.tsv"),
        "自定义基础\tzi ding yi ji chu\t10\n",
    )
    .unwrap();
    let loaded_custom = load(
        Some(&bundled),
        &[custom.as_path()],
        &[downloads.as_path()],
        &off_domains,
    );
    assert_eq!(loaded_custom.len(), 3, "custom/ 里的导入词库一律应加载");
    assert!(loaded_custom.iter().any(|d| {
        !d.lookup(&["zi", "ding", "yi", "cheng", "yu"], false)
            .is_empty()
    }));
    assert!(loaded_custom.iter().any(|d| {
        !d.lookup(&["zi", "ding", "yi", "ji", "chu"], false)
            .is_empty()
    }));

    let _ = std::fs::remove_dir_all(&root);
}
