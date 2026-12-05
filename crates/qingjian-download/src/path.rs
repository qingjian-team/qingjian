//! 清单里的字符串进本地路径之前先过这里：`id`、`tag`、`archive_dir` 都来自远端仓库的 `index.json`，
//! 拼进 `downloads.join(...)` 之前不校验，一个 `../..` 就能把工作目录指到下载目录外面去。
//!
//! 拦在拼路径之前，而不是拼完再比前缀：`remove_dir_all` 这类调用只要拿到带 `..` 的路径就会照做。

/// 单段名字允许的字符：ASCII 字母数字与 `-` `_` `.`。
///
/// 不收 `/`、`\`、`..`、空段；也不收首尾的 `.`（Windows 会吃掉结尾的点，`a.` 与 `a` 落到同一个文件）。
pub fn is_safe_name(text: &str) -> bool {
    !text.is_empty()
        && text.len() <= 64
        && !text.starts_with('.')
        && !text.ends_with('.')
        && !is_reserved(text)
        && text
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
}

/// 相对路径：`/` 分段，最多三段（`dicts/<id>.qj`、`models/<id>`），每段都得是 [`is_safe_name`]。
pub fn is_safe_rel_path(text: &str) -> bool {
    !text.is_empty()
        && text.len() <= 200
        && text.split('/').count() <= 3
        && text.split('/').all(is_safe_name)
}

/// Windows 的设备名：`downloads/CON` 会被当成控制台，不当普通文件。
fn is_reserved(text: &str) -> bool {
    let stem = text.split('.').next().unwrap_or(text);
    matches!(
        stem.to_ascii_uppercase().as_str(),
        "CON"
            | "PRN"
            | "AUX"
            | "NUL"
            | "COM1"
            | "COM2"
            | "COM3"
            | "COM4"
            | "COM5"
            | "COM6"
            | "COM7"
            | "COM8"
            | "COM9"
            | "LPT1"
            | "LPT2"
            | "LPT3"
            | "LPT4"
            | "LPT5"
            | "LPT6"
            | "LPT7"
            | "LPT8"
            | "LPT9"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_the_names_the_indexes_actually_use() {
        assert!(is_safe_name("domain-medicine"));
        assert!(is_safe_name("zhiyi-onnx-v1.0.0"));
        assert!(is_safe_name("glossary-ja"));
        assert!(is_safe_rel_path("dicts/domain-medicine.qj"));
        assert!(is_safe_rel_path("models/zhiyi-onnx"));
        assert!(is_safe_rel_path("glossaries/glossary-ja.qj"));
    }

    #[test]
    fn rejects_anything_that_could_leave_the_download_directory() {
        for bad in [
            "..",
            ".",
            "",
            "a/b",
            "..\\..\\x",
            "x/../../y",
            ".hidden",
            "trailing.",
        ] {
            assert!(!is_safe_name(bad), "{bad} should be rejected");
        }
        for bad in [
            "dicts/../../evil.qj",
            "/etc/passwd",
            "models/../..",
            "dicts//x.qj",
            "CON",
        ] {
            assert!(!is_safe_rel_path(bad), "{bad} should be rejected");
        }
    }
}
