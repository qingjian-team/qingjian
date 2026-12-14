//! 主题包导入失败的原因：给用户看的文字走文案表，细节（英文）只进日志。

use std::fmt;
use std::io;

use crate::i18n::{tr, tr_args};

#[derive(Debug)]
pub(super) enum ImportError {
    /// 打不开或读不完主题包文件。
    Read(io::Error),

    /// 主题包超过体积上限，参数是上限的 MB 数。
    TooLarge(usize),

    /// 不是能解的标准 ZIP（损坏、加密、不支持的压缩方式、校验和不对、解压后过大等），参数是给日志的英文原因。
    Invalid(String),

    /// 条目路径不安全（绝对路径、`..`、反斜杠、符号链接），参数是那个路径。
    UnsafePath(String),

    /// 根目录与唯一一层子目录里都没有 `theme.json`。
    NoThemeJson,

    /// `theme.json` 解析或校验不过，参数是解析器给的原因。
    ThemeJson(String),

    /// 主题要求的最低青简版本（`meta.min_qingjian`）比正在用的高，参数是要求的版本。
    NeedsNewer(String),

    /// `meta.id` 不能当用户主题 id（字符不合规，或与外观词 / 内置主题重名）。
    Id(String),

    /// 写入主题目录失败。
    Write(io::Error),
}

impl ImportError {
    /// 给日志的英文原因：`Invalid` 带的那句，其余用变体名。
    pub(super) fn reason(&self) -> &str {
        match self {
            Self::Read(_) => "read",
            Self::TooLarge(_) => "too large",
            Self::Invalid(reason) => reason,
            Self::UnsafePath(_) => "unsafe path",
            Self::NoThemeJson => "no theme.json",
            Self::ThemeJson(_) => "theme.json rejected",
            Self::NeedsNewer(_) => "theme needs a newer qingjian",
            Self::Id(_) => "theme id not allowed",
            Self::Write(_) => "write",
        }
    }
}

impl fmt::Display for ImportError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let text = match self {
            Self::Read(error) => tr_args("appearance.theme_error_read", &[("error", error)]),
            Self::TooLarge(mb) => tr_args("appearance.theme_error_too_large", &[("mb", mb)]),
            Self::Invalid(_) => tr("appearance.theme_error_invalid").to_owned(),
            Self::UnsafePath(path) => {
                tr_args("appearance.theme_error_unsafe_path", &[("path", path)])
            }
            Self::NoThemeJson => tr("appearance.theme_error_no_theme_json").to_owned(),
            Self::ThemeJson(error) => {
                tr_args("appearance.theme_error_theme_json", &[("error", error)])
            }
            Self::NeedsNewer(version) => tr_args(
                "appearance.theme_error_needs_newer",
                &[("version", version)],
            ),
            Self::Id(id) => tr_args("appearance.theme_error_id", &[("id", id)]),
            Self::Write(error) => tr_args("appearance.theme_error_write", &[("error", error)]),
        };
        f.write_str(&text)
    }
}
