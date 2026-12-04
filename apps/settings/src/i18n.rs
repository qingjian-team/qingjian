//! 设置程序的界面文案：`locales/` 下每种语言一份，键按页面分节；界面语言是 `[general] ui_language`。

use std::fmt::Display;

bamboo_slip_i18n::catalog! {
    pub static CATALOG = {
        "zh-Hans" => "../locales/zh-Hans.toml",
        "zh-Hant" => "../locales/zh-Hant.toml",
        "en" => "../locales/en.toml",
        "ja" => "../locales/ja.toml",
        "es" => "../locales/es.toml",
        "vi" => "../locales/vi.toml",
        "de" => "../locales/de.toml",
    };
}

pub fn tr(key: &'static str) -> &'static str {
    CATALOG.get(key)
}

/// 带参数的文案，`{name}` 换成对应的值。
pub fn tr_args(key: &'static str, args: &[(&str, &dyn Display)]) -> String {
    CATALOG.format(key, args)
}

#[cfg(test)]
mod tests {
    use super::CATALOG;

    #[test]
    fn catalogs_are_consistent() {
        let problems = CATALOG.problems();
        assert!(problems.is_empty(), "{problems:#?}");
    }

    /// 代码里按字面量取的每个键都要在文案里：键写错节（`shortcut.` / `shortcuts.`）时
    /// `tr` 不报错、界面上直接显示键名。
    #[test]
    fn every_literal_key_exists() {
        let mut missing = Vec::new();
        let mut stack = vec![std::path::PathBuf::from(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/src"
        ))];
        while let Some(dir) = stack.pop() {
            for entry in std::fs::read_dir(&dir).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    stack.push(path);
                    continue;
                }
                if path.extension().is_none_or(|ext| ext != "rs") {
                    continue;
                }
                let text = std::fs::read_to_string(&path).unwrap();
                for call in ["tr(\"", "tr_args(\""] {
                    for (at, _) in text.match_indices(call) {
                        if text[..at].ends_with(|c: char| c.is_alphanumeric() || c == '_') {
                            continue;
                        }
                        let rest = &text[at + call.len()..];
                        let key = &rest[..rest.find('"').unwrap()];
                        if key.contains('.') && CATALOG.variants(key).is_empty() {
                            missing.push(format!("{}: {key}", path.display()));
                        }
                    }
                }
            }
        }
        assert!(missing.is_empty(), "{missing:#?}");
    }
}
