//! 按显示面分开写的主题文件。`theme.json` 放 meta、变量、字体与共用组件；同一目录里可以再放下面几个文件，
//! 每个文件直接写那一节的内容（不再包一层键），合并到 `theme.json` 的同一节上，规则同 `extends`：
//! 对象逐键合并，数组与标量整个替换。没有这些文件的主题照旧只读 `theme.json`。

use std::path::Path;

use serde::de::DeserializeOwned;
use serde_json::Value;

use super::{ThemeError, extends, jsonc, legacy_keys};

/// 主题的入口文件。
pub(crate) const THEME_FILE: &str = "theme.json";

const STATUS_FILE: &str = "status_bar.json";

/// 状态条文件的旧名，继续认。
const LEGACY_STATUS_FILE: &str = "status.json";

/// 显示面文件名与它写的那一节。
pub(crate) const SURFACE_FILES: [(&str, &str); 6] = [
    ("candidates.json", "windows"),
    (STATUS_FILE, "status_bar"),
    (LEGACY_STATUS_FILE, "status_bar"),
    ("panel.json", "panel"),
    ("keyboard.json", "keyboard"),
    ("menu.json", "menu"),
];

/// 一个主题目录读出来的内容：合并好的 JSON 值，加目录里实际有的显示面文件。
pub(super) struct DirSource {
    pub(super) value: Value,
    pub(super) surfaces: Vec<&'static str>,
}

/// 读主题目录：`theme.json` 加目录里有的显示面文件，合成一份。
pub(super) fn read_dir(dir: &Path) -> Result<DirSource, ThemeError> {
    let mut value = parse_file(dir, THEME_FILE)?;
    legacy_keys::rename(&mut value);
    let mut surfaces = Vec::new();
    for (file, key) in SURFACE_FILES {
        if !dir.join(file).is_file() {
            continue;
        }
        if file == LEGACY_STATUS_FILE {
            legacy_keys::warn_deprecated(legacy_keys::theme_id(&value), file, STATUS_FILE);
        }
        let section = parse_file(dir, file)?;
        if section.as_object().is_some_and(|object| {
            object.len() == 1
                && (object.contains_key(key) || object.contains_key(file.trim_end_matches(".json")))
        }) {
            tracing::warn!(
                file,
                key,
                "surface file wraps its content in the section key; write the content directly"
            );
        }
        if let Some(object) = value.as_object_mut() {
            match object.get_mut(key) {
                Some(existing) => extends::merge(existing, section),
                None => {
                    object.insert(key.to_owned(), section);
                }
            }
        }
        surfaces.push(file);
    }
    Ok(DirSource { value, surfaces })
}

/// 把合并好的值读成主题结构。结构不对时按出错键路径的第一段找回它写在哪个文件里。
pub(super) fn deserialize<T: DeserializeOwned>(
    value: Value,
    surfaces: &[&str],
) -> Result<T, ThemeError> {
    serde_path_to_error::deserialize(value).map_err(|error| {
        let path = error.path().to_string();
        let section = path.split(['.', '[']).next().unwrap_or_default();
        let file = SURFACE_FILES
            .iter()
            .find(|(file, key)| *key == section && surfaces.contains(file))
            .map_or(THEME_FILE, |(file, _)| file);
        ThemeError::Invalid {
            file: file.to_owned(),
            path,
            message: error.into_inner().to_string(),
        }
    })
}

fn parse_file(dir: &Path, file: &str) -> Result<Value, ThemeError> {
    let source = std::fs::read_to_string(dir.join(file))?;
    jsonc::parse(&source).map_err(|source| ThemeError::Syntax {
        file: file.to_owned(),
        source,
    })
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use crate::Theme;
    use crate::theme::ThemeError;

    fn theme_dir(name: &str, files: &[(&str, &str)]) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("qingjian-surface-files-{name}"));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        for (file, content) in files {
            std::fs::write(dir.join(file), content).unwrap();
        }
        dir
    }

    const THEME: &str = r#"{ "extends": "qingjian", "meta": { "id": "split", "name": "分文件" },
        "status": { "radius": 3, "padding": 5 } }"#;

    #[test]
    fn surface_file_merges_over_its_section() {
        let dir = theme_dir(
            "merge",
            &[
                ("theme.json", THEME),
                (
                    "status.json",
                    r#"{ "radius": 9, // 注释
        }"#,
                ),
            ],
        );
        let theme = Theme::from_dir(&dir, false).unwrap();
        let status = &theme.file.status_bar;
        // 旧文件名 status.json 盖过 theme.json 的 radius，theme.json 的 padding 留着，其余来自 extends 的青简绿
        assert_eq!((status.radius, status.padding), (9.0, 5.0));
        assert_eq!(status.gear_size, Theme::light().file.status_bar.gear_size);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn errors_name_the_file() {
        let dir = theme_dir(
            "syntax",
            &[
                ("theme.json", THEME),
                ("panel.json", "{\n  \"radius\": oops\n}"),
            ],
        );
        let error = Theme::from_dir(&dir, false).unwrap_err();
        assert!(
            matches!(&error, ThemeError::Syntax { file, .. } if file == "panel.json"),
            "{error}"
        );
        assert!(error.to_string().contains("line 2"), "{error}");

        let dir = theme_dir(
            "invalid",
            &[
                ("theme.json", THEME),
                ("status.json", r#"{ "radius": "big" }"#),
            ],
        );
        let error = Theme::from_dir(&dir, false).unwrap_err();
        assert!(
            matches!(&error, ThemeError::Invalid { file, path, .. } if file == "status.json" && path == "status_bar.radius"),
            "{error}"
        );

        let dir = theme_dir(
            "invalid-main",
            &[("theme.json", &THEME.replace("3", "\"big\""))],
        );
        let error = Theme::from_dir(&dir, false).unwrap_err();
        assert!(
            matches!(&error, ThemeError::Invalid { file, .. } if file == "theme.json"),
            "{error}"
        );
        for name in ["syntax", "invalid", "invalid-main"] {
            let _ = std::fs::remove_dir_all(
                std::env::temp_dir().join(format!("qingjian-surface-files-{name}")),
            );
        }
    }
}
