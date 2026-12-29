use std::path::{Path, PathBuf};

use super::*;

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("qingjian-schemes-import-{name}"));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn write(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

const SHUANGPIN_TOML: &str = r#"
type = "shuangpin"
name = "我的小鹤"
base = "xiaohe"

[finals]
k = "uai"
";" = "ing"
"#;

#[test]
fn imports_single_shuangpin_toml_and_removes_it() {
    let root = scratch("shuangpin-file");
    let user = root.join("user");
    let file = root.join("my-xiaohe.toml");
    write(&file, SHUANGPIN_TOML);

    let imported = import_scheme(&user, &file, None).unwrap();
    assert_eq!(imported.id, "my-xiaohe");
    assert_eq!(imported.label, "我的小鹤");
    assert_eq!(imported.kind, SchemeKind::Shuangpin);

    let found = shuangpin::find("my-xiaohe", Some(&user), None).unwrap();
    assert_eq!(found.label, "我的小鹤");
    assert_eq!(found.layout.decode("x;").pinyin(), "xing");

    remove_scheme(&user, "my-xiaohe").unwrap();
    assert!(shuangpin::find("my-xiaohe", Some(&user), None).is_none());
}

#[test]
fn derives_stable_fallback_id_for_non_ascii_filename() {
    let root = scratch("non-ascii");
    let user = root.join("user");
    let file = root.join("我的双拼.toml");
    write(&file, SHUANGPIN_TOML);

    let first = import_scheme(&user, &file, None).unwrap();
    let second = import_scheme(&user, &file, None).unwrap();
    assert_eq!(first.id, second.id);
    assert!(first.id.starts_with("shuangpin-"));
    assert_eq!(shuangpin::list(Some(&user), None).len(), 1);
}

#[test]
fn imports_code_scheme_from_wrapped_directory_ignoring_macosx() {
    let root = scratch("code-wrapped");
    let user = root.join("user");
    let unpacked = root.join("unpacked");
    write(&unpacked.join("__MACOSX/._huma"), "junk");
    write(&unpacked.join(".DS_Store"), "junk");
    write(
        &unpacked.join("huma/scheme.toml"),
        "type = \"code\"\nname = \"虎码\"\ntable = \"huma.tsv\"\ncode_length = 4\n",
    );
    write(&unpacked.join("huma/huma.tsv"), "一\tyi\t10\n二\ter\t5\n");

    let imported = import_scheme(&user, &unpacked, None).unwrap();
    assert_eq!(imported.id, "huma");
    assert_eq!(imported.label, "虎码");
    assert_eq!(imported.kind, SchemeKind::Code);
    assert_eq!(imported.entries, 2);

    let entry = code::find("huma", Some(&user), None).unwrap();
    assert_eq!(entry.label, "虎码");
    assert_eq!(entry.load().unwrap().table.len(), 2);
}

#[test]
fn a_taken_id_is_kept_for_the_scheme_that_owns_it() {
    let root = scratch("taken-id");
    let user = root.join("user");
    let code = root.join("mine");
    write(
        &code.join("scheme.toml"),
        "name = \"我的形码\"\ntable = \"t.tsv\"\n",
    );
    write(&code.join("t.tsv"), "一\tyi\t10\n");
    assert_eq!(import_scheme(&user, &code, None).unwrap().id, "mine");

    // 同名文件的双拼不盖掉形码，再导入一次仍落在自己那份上
    let file = root.join("mine.toml");
    write(&file, SHUANGPIN_TOML);
    for _ in 0..2 {
        assert_eq!(import_scheme(&user, &file, None).unwrap().id, "mine-2");
    }
    // 种类相同、名称不同也各留一份
    write(&file, &SHUANGPIN_TOML.replace("我的小鹤", "另一套"));
    assert_eq!(import_scheme(&user, &file, None).unwrap().id, "mine-3");
    assert_eq!(code::list(Some(&user), None).len(), 1);
    assert_eq!(shuangpin::list(Some(&user), None).len(), 2);

    // 名称与种类都相同是更新原来那套
    write(&code.join("t.tsv"), "一\tyi\t10\n二\ter\t5\n");
    let updated = import_scheme(&user, &code, None).unwrap();
    assert_eq!((updated.id.as_str(), updated.entries), ("mine", 2));
}

#[test]
fn rejects_table_path_traversal_and_invalid_remove_id() {
    let root = scratch("security");
    let user = root.join("user");
    let src = root.join("evil");
    write(&root.join("secret.tsv"), "一\tyi\t1\n");
    write(
        &src.join("scheme.toml"),
        "type = \"code\"\nname = \"坏\"\ntable = \"../secret.tsv\"\n",
    );

    assert!(matches!(
        import_scheme(&user, &src, None),
        Err(SchemeImportError::InvalidTablePath(_))
    ));
    assert!(matches!(
        remove_scheme(&user, "../user"),
        Err(SchemeImportError::InvalidId(_))
    ));
}
