use std::fs;
use std::io::{Cursor, Write};
use std::path::PathBuf;

use qingjian_render::ThemeLibrary;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

use super::error::ImportError;
use super::{ImportedTheme, import_theme_archive};

/// 按 `(文件名, 内容, 是否 deflate)` 拼一个标准 ZIP。
fn build_zip(files: &[(&str, &[u8], bool)]) -> Vec<u8> {
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    for &(name, content, deflate) in files {
        let method = if deflate {
            CompressionMethod::Deflated
        } else {
            CompressionMethod::Stored
        };
        zip.start_file(
            name,
            SimpleFileOptions::default().compression_method(method),
        )
        .unwrap();
        zip.write_all(content).unwrap();
    }
    zip.finish().unwrap().into_inner()
}

fn theme_json(id: &str, name: &str) -> Vec<u8> {
    format!(r#"{{ "extends": "qingjian", "meta": {{ "id": "{id}", "name": "{name}" }} }}"#)
        .into_bytes()
}

fn test_root(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("qingjian-qjt-test-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

/// 套一层文件夹与平铺两种打包都能导入；同 id 再导入时整个换掉，旧文件不残留。
#[test]
fn imports_wrapped_and_flat_packages_and_replaces_existing() {
    let root = test_root("valid");
    let themes_dir = root.join("themes");

    let wrapped = root.join("peach.qjt");
    fs::write(
        &wrapped,
        build_zip(&[
            ("peach/theme.json", &theme_json("peach", "蜜桃"), true),
            ("peach/status.json", br#"{ "radius": 4 }"#, false),
            ("__MACOSX/peach/._theme.json", b"junk", false),
        ]),
    )
    .unwrap();
    let imported = import_theme_archive(&wrapped, &themes_dir).unwrap();
    assert_eq!(
        imported,
        ImportedTheme {
            id: "peach".into(),
            name: "蜜桃".into(),
        }
    );
    assert!(themes_dir.join("peach/status.json").is_file());
    let library = ThemeLibrary::load(Some(&themes_dir));
    assert!(library.themes().iter().any(|theme| theme.id() == "peach"));

    let flat = root.join("peach-v2.qjt");
    fs::write(
        &flat,
        build_zip(&[("theme.json", &theme_json("peach", "蜜桃 v2"), true)]),
    )
    .unwrap();
    assert_eq!(
        import_theme_archive(&flat, &themes_dir).unwrap().name,
        "蜜桃 v2"
    );
    assert!(!themes_dir.join("peach/status.json").exists());

    let _ = fs::remove_dir_all(&root);
}

/// 路径穿越、内置主题与外观词重名、损坏的归档都拒收，主题目录里不留下临时目录。
#[test]
fn rejects_unsafe_reserved_and_corrupt_packages() {
    let root = test_root("reject");
    let themes_dir = root.join("themes");
    let import = |file: &str, zip: Vec<u8>| {
        let path = root.join(file);
        fs::write(&path, zip).unwrap();
        import_theme_archive(&path, &themes_dir)
    };

    let traversal = import(
        "bad-path.qjt",
        build_zip(&[
            ("../evil.txt", b"x", false),
            ("theme.json", &theme_json("good", "Good"), false),
        ]),
    );
    assert!(matches!(traversal, Err(ImportError::UnsafePath(_))));

    let builtin = import(
        "system-blue.qjt",
        build_zip(&[(
            "system-blue/theme.json",
            &theme_json("system-blue", "Fake"),
            true,
        )]),
    );
    assert!(matches!(builtin, Err(ImportError::Id(_))));

    let reserved = import(
        "dark.qjt",
        build_zip(&[("dark/theme.json", &theme_json("dark", "Dark"), true)]),
    );
    assert!(matches!(reserved, Err(ImportError::Id(_))));

    let missing = import(
        "no-theme.qjt",
        build_zip(&[
            ("a/status.json", b"{}", false),
            ("b/theme.json", b"{}", false),
        ]),
    );
    assert!(matches!(missing, Err(ImportError::NoThemeJson)));

    let corrupt = import("corrupt.qjt", b"not a zip archive".to_vec());
    assert!(matches!(corrupt, Err(ImportError::Invalid(_))));

    let leftovers = fs::read_dir(&themes_dir)
        .map(|dir| dir.count())
        .unwrap_or(0);
    assert_eq!(leftovers, 0);

    let _ = fs::remove_dir_all(&root);
}

/// 主题要求的版本比正在用的高时报「需要新版青简」，即使主题里有这一版还读不懂的写法也不报 theme.json 有误；
/// 要求不高于当前版本的照常导入，条件写错的拒绝；主题目录里不留下临时目录。
#[test]
fn rejects_themes_that_need_a_newer_qingjian_or_misspell_conditions() {
    let root = test_root("min-version");
    let themes_dir = root.join("themes");
    let import = |file: &str, json: &str| {
        let path = root.join(file);
        fs::write(&path, build_zip(&[("theme.json", json.as_bytes(), true)])).unwrap();
        import_theme_archive(&path, &themes_dir)
    };

    let future = import(
        "future.qjt",
        r#"{ "meta": { "id": "future", "name": "未来", "min_qingjian": "99.0.0" },
             "windows": { "vertical": { "background": { "unknown": "fill" } } } }"#,
    );
    assert!(matches!(&future, Err(ImportError::NeedsNewer(v)) if v == "99.0.0"));

    let current = import(
        "current.qjt",
        r#"{ "extends": "qingjian", "meta": { "id": "current", "name": "现在", "min_qingjian": "0.1.0" } }"#,
    );
    assert_eq!(current.unwrap().id, "current");

    let garbled = import(
        "garbled.qjt",
        r#"{ "extends": "qingjian", "meta": { "id": "garbled", "name": "乱写", "min_qingjian": "soon" } }"#,
    );
    assert!(matches!(garbled, Err(ImportError::ThemeJson(_))));

    // 条件写错的说出写在哪
    let condition = import(
        "condition.qjt",
        r##"{ "extends": "qingjian", "meta": { "id": "condition", "name": "条件写错" },
             "components": { "cell": { "type": "text", "text": "CN", "font": "candidate", "color": "#000000",
                                       "when": "first !mode.english" } } }"##,
    );
    assert!(
        matches!(&condition, Err(ImportError::ThemeJson(reason)) if reason.starts_with("components.cell: unknown condition"))
    );

    let leftovers: Vec<_> = fs::read_dir(&themes_dir)
        .unwrap()
        .filter_map(Result::ok)
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .filter(|name| name.starts_with('.'))
        .collect();
    assert!(leftovers.is_empty(), "{leftovers:?}");

    let _ = fs::remove_dir_all(&root);
}

/// 只比主、次、补丁三段：同一版的开发包算满足，旧一版不满足。
#[test]
fn compares_min_qingjian_by_release_numbers() {
    use super::check_min_qingjian;

    assert!(check_min_qingjian("0.4.2", "0.4.2").is_ok());
    assert!(check_min_qingjian("0.4.2", "0.4.2-dev").is_ok());
    assert!(check_min_qingjian("0.4.2", "0.5.0-dev+1a2b3c4").is_ok());
    assert!(matches!(
        check_min_qingjian("0.4.2", "0.4.1"),
        Err(ImportError::NeedsNewer(_))
    ));
    assert!(matches!(
        check_min_qingjian("0.4", "0.4.1"),
        Err(ImportError::ThemeJson(_))
    ));
}
