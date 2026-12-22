//! 词库、释义表与码表共用的列表辅助：导入行、信息行拼接（macOS 逗号、Windows / Linux 竖线）、作者链接、清单状态文案。

use std::time::SystemTime;

use bamboo_slip::taffy::{
    AlignItems, Dimension, FlexDirection, FlexWrap, LengthPercentage, NodeId, Rect, Size, Style,
};
use bamboo_slip::{Button, Link, Look, RenderError, SettingRow, Ui, Visual};
use qingjian_download::Status;
use qingjian_download::dicts::{Author, IndexState};

use crate::i18n::{tr, tr_args};
use crate::jobs::download::describe;
use crate::library::Kind;
use crate::message::Message;
use crate::stats::{compact, group_digits};
use crate::view::Page;
use crate::view::parts::actions::with_notice;

/// 几段附带信息之间的分隔：macOS 用界面语言的逗号，Windows 与 Linux 用竖线。
fn detail_separator(look: Look) -> &'static str {
    if look == Look::Mac {
        tr("common.notice_separator")
    } else {
        " | "
    }
}

/// 一行里的多段附带信息（内置、条数、许可等）连成一句。
pub fn join_details(look: Look, parts: &[&str]) -> String {
    parts
        .iter()
        .copied()
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(detail_separator(look))
}

/// 远端词库 / 释义表的信息行：作者有主页的画成链接，后面按外观用逗号或竖线接上大小、许可等。
pub fn remote_caption(
    ui: &mut Ui<Message>,
    page: &Page,
    id: &str,
    author: &Author,
    rest: &[&str],
) -> Result<NodeId, RenderError> {
    let theme = &page.theme;
    let sep = detail_separator(theme.look);
    let tail = join_details(theme.look, rest);
    let mut nodes = Vec::new();
    if !author.name.is_empty() {
        match author.link() {
            Some(url) => nodes.push(Link::new(&author.name).points(theme.small).build(
                ui,
                theme,
                ("dict-author", id),
                Message::OpenLink(url.to_owned()),
            )?),
            None => nodes.push(secondary_text(ui, page, &author.name)?),
        }
        if !tail.is_empty() {
            nodes.push(secondary_text(ui, page, &format!("{sep}{tail}"))?);
        }
    } else if !tail.is_empty() {
        nodes.push(secondary_text(ui, page, &tail)?);
    }
    ui.scene().node(
        Style {
            flex_direction: FlexDirection::Row,
            flex_wrap: FlexWrap::Wrap,
            align_items: AlignItems::CENTER,
            ..Style::default()
        },
        Visual::Group,
        &nodes,
    )
}

/// 占一个「⋯」按钮精确宽度的不可见占位，让没有「⋯」按钮的行与带「⋯」的行在开关一列严格对齐。
pub fn action_spacer(ui: &mut Ui<Message>, page: &Page) -> Result<NodeId, RenderError> {
    let theme = &page.theme;
    let (weight, side) = match theme.look {
        Look::Plain => (500, 14.0),
        Look::Mac => (400, 10.0),
        Look::Fluent => (400, 12.0),
    };
    let ghost = ui.scene().node(
        Style::default(),
        Visual::Text {
            text: "⋯".to_owned(),
            style: theme.text(theme.font.size, weight, theme.colors.text.transparent()),
        },
        &[],
    )?;
    let node = ui.scene().node(
        Style {
            padding: Rect {
                left: LengthPercentage::length(theme.px(side)),
                right: LengthPercentage::length(theme.px(side)),
                top: LengthPercentage::length(0.0),
                bottom: LengthPercentage::length(0.0),
            },
            size: Size {
                width: Dimension::auto(),
                height: Dimension::length(page.px(1.0)),
            },
            flex_shrink: 0.0,
            ..Style::default()
        },
        Visual::Group,
        &[ghost],
    )?;
    ui.scene().set_opacity(node, 0.0);
    Ok(node)
}

/// 列表接上它的操作行（新增、导入、添加）：三套外观都放在列表上面，列表再长也不用滚到底才点得到。
pub fn with_actions(items: Vec<NodeId>, actions: Vec<NodeId>) -> Vec<NodeId> {
    actions.into_iter().chain(items).collect()
}

/// 顶部的导入行：按钮，导入中变灰，结果显示在下面。
pub fn import_row(
    ui: &mut Ui<Message>,
    page: &Page,
    kind: Kind,
    title: &str,
    info: &str,
) -> Result<NodeId, RenderError> {
    let running = page.settings.import.running() == Some(kind);
    let button = Button::new(if running {
        tr("lists.importing")
    } else {
        tr("lists.choose_files")
    })
    .disabled(page.settings.import.running().is_some())
    .build(ui, &page.theme, ("import", kind), Message::Import(kind))?;
    with_notice(
        ui,
        page,
        SettingRow::new(title).info(info).control(button),
        kind.slot(),
    )
}

/// 用户导入的一本的开关：配置里记的是关掉的。
pub fn toggle_disabled(kind: Kind, disabled: &[String], stem: &str) -> Message {
    let list: Vec<String> = if disabled.iter().any(|name| name == stem) {
        disabled
            .iter()
            .filter(|name| *name != stem)
            .cloned()
            .collect()
    } else {
        disabled
            .iter()
            .cloned()
            .chain(std::iter::once(stem.to_owned()))
            .collect()
    };
    let (section, key) = kind.disabled_key();
    Message::SetList(section, key, list)
}

/// 小号次要文字节点。
pub fn secondary_text(
    ui: &mut Ui<Message>,
    page: &Page,
    text: &str,
) -> Result<NodeId, RenderError> {
    let theme = &page.theme;
    ui.scene().node(
        Style::default(),
        Visual::Text {
            text: text.to_owned(),
            style: theme.text(theme.small, 400, theme.colors.secondary),
        },
        &[],
    )
}

/// 条数：上万的写成「3.2 万条」。
pub fn entry_count(entries: usize) -> String {
    match compact(entries as u64) {
        Some((number, unit)) => tr_args("lists.entries_large", &[("n", &number), ("unit", &unit)]),
        None => tr_args("lists.entries", &[("n", &group_digits(entries as u64))]),
    }
}

/// SPDX 许可表达式写成好读的：`MIT AND CC-BY-SA-4.0` → `MIT / CC BY-SA 4.0`。
pub fn license_label(spdx: &str) -> String {
    spdx.split(" AND ")
        .map(|id| match id.strip_prefix("CC-") {
            Some(rest) => match rest.rsplit_once('-') {
                Some((terms, version)) => format!("CC {terms} {version}"),
                None => format!("CC {rest}"),
            },
            None => id.to_owned(),
        })
        .collect::<Vec<_>>()
        .join(" / ")
}

/// 词库清单是什么时候取的、这次取得怎么样；取到了但一本也没有时写 `empty`。
pub fn index_status_text(index: &IndexState, none: bool, empty: &str) -> String {
    let time = index.fetched_at.map(fetched_time);
    match (&index.status, &time) {
        (Status::Loading, Some(_)) => tr("dictionaries.list_refreshing").to_owned(),
        (Status::Loading | Status::Idle, None) => tr("dictionaries.list_loading").to_owned(),
        (Status::Failed(error), Some(time)) => tr_args(
            "dictionaries.list_stale",
            &[("error", &describe(error)), ("time", time)],
        ),
        (Status::Failed(error), None) => {
            tr_args("dictionaries.index_failed", &[("error", &describe(error))])
        }
        (Status::Fetched, _) if none => empty.to_owned(),
        (Status::Fetched | Status::Idle, Some(time)) => {
            tr_args("dictionaries.list_source", &[("time", time)])
        }
        (Status::Fetched, None) => empty.to_owned(),
    }
}

/// 清单取到的时间，按本机时区写到分钟；当天写「今天 HH:MM」，昨天写「昨天 HH:MM」。
pub fn fetched_time(at: SystemTime) -> String {
    let today = jiff::ZonedDateTime::now().date();
    jiff::Timestamp::try_from(at)
        .map(|stamp| {
            let dt = stamp
                .to_zoned_datetime(jiff::tz::TimeZone::system())
                .datetime();
            format_fetched_datetime(dt, today)
        })
        .unwrap_or_default()
}

fn format_fetched_datetime(dt: jiff::civil::DateTime, today: jiff::civil::Date) -> String {
    let date = dt.date();
    if date == today {
        format!("{} {}", tr("stats.today"), dt.strftime("%H:%M"))
    } else if today.yesterday().ok() == Some(date) {
        format!("{}{}", tr("charts.yesterday"), dt.strftime("%H:%M"))
    } else {
        dt.strftime("%Y-%m-%d %H:%M").to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::{entry_count, format_fetched_datetime, join_details};
    use bamboo_slip::Look;

    #[test]
    fn counts_read_naturally() {
        bamboo_slip_i18n::pin_locale("zh-Hans");
        assert_eq!(entry_count(865), "865 条");
        assert_eq!(entry_count(3_245), "3,245 条");
        assert_eq!(entry_count(32_456), "3.2 万条");
        assert_eq!(entry_count(87_000), "8.7 万条");
        assert_eq!(entry_count(120_000), "12 万条");
    }

    #[test]
    fn details_use_platform_separators() {
        bamboo_slip_i18n::pin_locale("zh-Hans");
        assert_eq!(
            join_details(Look::Mac, &["内置", "", "34 万条"]),
            "内置，34 万条"
        );
        assert_eq!(
            join_details(Look::Fluent, &["内置", "", "34 万条"]),
            "内置 | 34 万条"
        );
    }

    #[test]
    fn fetched_time_uses_today_and_yesterday_labels() {
        bamboo_slip_i18n::pin_locale("zh-Hans");
        let today = jiff::civil::date(2026, 12, 22);
        assert_eq!(
            format_fetched_datetime(today.at(15, 28, 0, 0), today),
            "今天 15:28"
        );
        assert_eq!(
            format_fetched_datetime(jiff::civil::date(2026, 12, 21).at(9, 5, 0, 0), today),
            "昨天 09:05"
        );
        assert_eq!(
            format_fetched_datetime(jiff::civil::date(2026, 12, 10).at(8, 0, 0, 0), today),
            "2026-12-10 08:00"
        );
    }
}
