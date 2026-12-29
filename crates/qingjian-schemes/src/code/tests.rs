use std::path::{Path, PathBuf};

use qingjian_dictionary::CodeTable;

use super::*;

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("qingjian-schemes-code-{name}"));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn write(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn bundled(root: &Path) -> PathBuf {
    let dir = root.join("bundled/schemes");
    write(&dir.join("wubi86/scheme.toml"), "name = \"五笔（86）\"\n");
    write(&dir.join("wubi86/table.tsv"), "一\tggll\t1\n");
    dir
}

#[test]
fn ids_cannot_collide_with_the_pinyin_side() {
    assert!(is_valid_id("huma"));
    assert!(is_valid_id("xiaohe-yinxing"));
    assert!(is_valid_id("wubi98"));
    assert!(is_valid_id("wubi86"));
    assert!(!is_valid_id(""));
    assert!(!is_valid_id("wubi"));
    assert!(!is_valid_id("xiaohe"));
    assert!(!is_valid_id("pinyin"));
    assert!(!is_valid_id("zhuyin"));
    assert!(!is_valid_id("none"));
    assert!(!is_valid_id("off"));
    assert!(!is_valid_id("Huma"));
    assert!(!is_valid_id("hu+ma"));
}

#[test]
fn lists_bundled_schemes_first_then_user_schemes_by_id() {
    let root = scratch("list");
    let bundled = bundled(&root);
    let user = root.join("user");
    write(&user.join("schemes/zhengma/scheme.toml"), "");
    write(&user.join("schemes/zhengma/table.tsv"), "一\taa\t1\n");
    write(&user.join("schemes/bare/table.tsv"), "一\taa\t1\n");
    write(&user.join("schemes/odd/scheme.toml"), "type = \"stroke\"\n");
    write(&user.join("schemes/odd/table.tsv"), "一\taa\t1\n");
    write(
        &user.join("schemes/huma/scheme.toml"),
        "type = \"code\"\nname = \"虎码\"\nauthor = \"某人\"\nlicense = \"CC-BY-4.0\"\ntable = \"huma.tsv\"\nauto_commit = false\n",
    );
    write(&user.join("schemes/huma/huma.tsv"), "一\tyi\t1\n");
    write(
        &user.join("schemes/broken/scheme.toml"),
        "name = \"坏的\"\n",
    );
    write(&user.join("schemes/xiaohe/scheme.toml"), "");
    write(&user.join("schemes/xiaohe/table.tsv"), "一\taa\t1\n");

    let entries = list(Some(&user), Some(&bundled));
    let ids: Vec<&str> = entries.iter().map(|e| e.id.as_str()).collect();
    assert_eq!(ids, ["wubi86", "huma", "zhengma"]);
    assert_eq!(entries[0].label, "五笔（86）");
    assert!(entries[0].bundled && entries[0].auto_commit && entries[0].top);
    assert_eq!(entries[1].label, "虎码");
    assert_eq!(entries[1].meta.author, "某人");
    assert_eq!(entries[1].meta.license, "CC-BY-4.0");
    assert!(!entries[1].bundled && !entries[1].auto_commit && entries[1].top);
    assert_eq!(entries[2].label, "zhengma");
    assert!(entries[2].auto_commit && entries[2].top);
}

#[test]
fn a_user_scheme_with_a_bundled_id_takes_its_place() {
    let root = scratch("override");
    let bundled = bundled(&root);
    let user = root.join("user");
    write(&user.join("schemes/wubi86/scheme.toml"), "top = false\n");
    write(&user.join("schemes/wubi86/table.tsv"), "一\tggll\t1\n");

    let entries = list(Some(&user), Some(&bundled));
    assert_eq!(entries.len(), 1);
    assert!(!entries[0].bundled && !entries[0].top);
    assert_eq!(entries[0].label, "wubi86");
}

#[test]
fn the_old_user_wubi_table_still_wins_over_the_bundled_one() {
    let root = scratch("legacy");
    let bundled = bundled(&root);
    let user = root.join("user");
    write(&user.join("wubi/wubi86.tsv"), "一\tggll\t1\n");

    let wubi = find(WUBI86, Some(&user), Some(&bundled)).unwrap();
    assert_eq!(wubi.table, user.join("wubi/wubi86.tsv"));
    assert_eq!(wubi.label, "五笔（86）");
    assert!(find(WUBI86, Some(&user), None).is_none());
}

#[test]
fn loading_carries_the_rules_and_the_log_key() {
    let root = scratch("load");
    let user = root.join("user");
    write(
        &user.join("schemes/huma/scheme.toml"),
        "auto_commit = false\ncode_length = 3\n",
    );
    write(&user.join("schemes/huma/table.tsv"), "一\tyi\t1\n");
    let scheme = find("huma", Some(&user), None).unwrap().load().unwrap();
    assert_eq!(scheme.key, "huma");
    assert!(!scheme.auto_commit && scheme.top);
    assert_eq!(scheme.table.len(), 1);
    assert_eq!(scheme.code_length, 3);

    let bundled = bundled(&root);
    let wubi = find(WUBI86, None, Some(&bundled)).unwrap().load().unwrap();
    assert_eq!(wubi.key, "wubi");
    assert_eq!(wubi.code_length, 4);
}

#[test]
fn a_packed_bundled_scheme_reads_its_metadata() {
    let root = scratch("packed");
    let bundled = root.join("bundled/schemes");
    std::fs::create_dir_all(&bundled).unwrap();
    let metadata = qingjian_format::Metadata {
        name: "五笔（86）".to_owned(),
        attribution: "青简、极点五笔".to_owned(),
        license: "Apache-2.0".to_owned(),
        version: "1.0.0".to_owned(),
        description: "86 版五笔".to_owned(),
        ..qingjian_format::Metadata::default()
    };
    CodeTable::parse("一\tggll\t1\n")
        .unwrap()
        .write_qj(&bundled.join("wubi86.qj"), &metadata)
        .unwrap();

    let wubi = find(WUBI86, None, Some(&bundled)).unwrap();
    assert_eq!(wubi.label, "五笔（86）");
    assert_eq!(wubi.meta.author, "青简、极点五笔");
    assert_eq!(wubi.meta.description, "86 版五笔");
    assert!(wubi.bundled && wubi.auto_commit && wubi.top);
    assert_eq!(wubi.load().unwrap().table.len(), 1);

    let user = root.join("user");
    write(
        &user.join("schemes/wubi86/scheme.toml"),
        "name = \"我的五笔\"\n",
    );
    write(&user.join("schemes/wubi86/table.tsv"), "一\tg\t1\n");
    let wubi = find(WUBI86, Some(&user), Some(&bundled)).unwrap();
    assert_eq!(wubi.label, "我的五笔");
    assert!(!wubi.bundled);

    std::fs::copy(bundled.join("wubi86.qj"), user.join("schemes/huma.qj")).unwrap();
    assert!(find("huma", Some(&user), Some(&bundled)).is_none());
}
