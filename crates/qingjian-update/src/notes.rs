//! 更新日志条目给界面用之前的整理：本平台的排前面，去掉 Markdown 记号。

/// 致谢那条的开头，写法见更新日志的格式约定。
const CREDITS: &str = "本版社区贡献";

/// 索引里的平台名与更新日志里写的平台名。iOS 不在索引里，列出来是让只说它的条目在别的平台上排到最后。
const PLATFORMS: [(&str, &str); 5] = [
    ("windows", "Windows"),
    ("macos", "macOS"),
    ("linux", "Linux"),
    ("android", "Android"),
    ("ios", "iOS"),
];

/// 提到 `platform` 的在前，不分平台的其次，只说别的平台的最后；同类保持原来的先后，致谢那条不列。
/// 界面上只放得下前几条，日志又是各平台共用一份。
pub(crate) fn for_platform<'a>(notes: &'a [String], platform: &str) -> Vec<&'a str> {
    let mut order: Vec<&str> = notes
        .iter()
        .map(String::as_str)
        .filter(|line| !line.starts_with(CREDITS))
        .collect();
    order.sort_by_key(|line| {
        let mut others = false;
        for (id, name) in PLATFORMS {
            if line.contains(name) {
                if id == platform {
                    return 0;
                }
                others = true;
            }
        }
        if others { 2 } else { 1 }
    });
    order
}

/// 更新日志的一条是官网与 GitHub 用的行内 Markdown，这里只能画纯文字：去掉加粗和反引号，链接只留文字。
pub fn plain_note(markdown: &str) -> String {
    let mut text = String::with_capacity(markdown.len());
    let mut rest = markdown;
    while let Some(c) = rest.chars().next() {
        if let Some(after) = rest.strip_prefix("**") {
            rest = after;
            continue;
        }
        if c == '`' {
            rest = &rest[1..];
            continue;
        }
        if c == '['
            && let Some(close) = rest.find(']')
            && rest[close..].starts_with("](")
            && let Some(end) = rest[close..].find(')')
        {
            text.push_str(&rest[1..close]);
            rest = &rest[close + end + 1..];
            continue;
        }
        text.push(c);
        rest = &rest[c.len_utf8()..];
    }
    text
}

/// 同 [`plain_note`]，超过 `max` 个字的截短：正式版的条目常有上百字，界面上放不下。
pub fn short_note(markdown: &str, max: usize) -> String {
    let plain = plain_note(markdown);
    if plain.chars().count() <= max {
        return plain;
    }
    plain.chars().take(max).chain(['…']).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 加粗、反引号、链接的记号去掉，文字与 `#123` 这类编号原样留下；反引号里的 `*` 不当加粗。
    #[test]
    fn notes_are_shown_without_markdown_marks() {
        assert_eq!(
            plain_note("**安全更新**：输入法只认自己这一端（#699）"),
            "安全更新：输入法只认自己这一端（#699）"
        );
        assert_eq!(
            plain_note("`[apps] english_candidates_off` 里 `*` 结尾的条目"),
            "[apps] english_candidates_off 里 * 结尾的条目"
        );
        assert_eq!(
            plain_note(
                "投稿到 [qingjian-themes](https://github.com/qingjian-team/qingjian-themes) 仓库"
            ),
            "投稿到 qingjian-themes 仓库"
        );
        assert_eq!(
            plain_note("`[apps]` 和 [说明](https://example.com)"),
            "[apps] 和 说明"
        );
    }

    #[test]
    fn notes_about_this_platform_come_first() {
        let notes = [
            "**己**（iOS）：六",
            "**甲**（Linux）：一",
            "**乙**（Android）：二",
            "**丙**（Windows、macOS、Linux）：三",
            "四",
            "Windows：五",
            "本版社区贡献：某人（Windows 某项）",
        ]
        .map(str::to_owned);
        assert_eq!(
            for_platform(&notes, "windows"),
            [
                "**丙**（Windows、macOS、Linux）：三",
                "Windows：五",
                "四",
                "**己**（iOS）：六",
                "**甲**（Linux）：一",
                "**乙**（Android）：二",
            ]
        );
        assert_eq!(
            for_platform(&notes, "android")[..2],
            ["**乙**（Android）：二", "四"]
        );
    }

    #[test]
    fn long_notes_are_cut() {
        assert_eq!(short_note("**修**：`v` 模式", 60), "修：v 模式");
        assert_eq!(short_note(&"字".repeat(200), 3), "字字字…");
    }
}
