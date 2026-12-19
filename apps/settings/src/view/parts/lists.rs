//! 词库、码表的清单：每本一行（勾选开关、条数与许可证、移除），随包领域词库排成两列，清单上面一行导入按钮（见 [`with_actions`]）。
//! 照系统设置画时一本一行设置：名字下面一行灰字写「条数 · 许可」，右边只放开关与「…」，导出、移除收进「…」的菜单。

use bamboo_slip::taffy::{
    AlignItems, Dimension, FlexDirection, FlexWrap, JustifyContent, LengthPercentage,
    LengthPercentageAuto, NodeId, Rect, Size, Style,
};
use bamboo_slip::{Button, Checkbox, Look, RenderError, SettingRow, Ui, Visual, info_with_link};
use qingjian_dictionary::GENERAL_DICTIONARY;

use crate::i18n::{tr, tr_args};
use crate::library::{Entry, Kind};
use crate::message::{Message, Popup};
use crate::stats::compact;
use crate::view::Page;
use crate::view::parts::actions::with_notice;
use crate::view::parts::controls::switch;
use crate::view::parts::menus::anchor;

/// 随包领域词库名字的统一前缀。
const DOMAIN_PREFIX: &str = "青简领域词库：";

/// 一本用户导入的词库或一套码表：`toggle` 给了就是勾选开关（是否开着、点了发什么），没给只写名字（码表在下拉框里选）；
/// 后面是条数与许可证，`removable` 的带「移除」。给了 `info` 的名字后面跟 ⓘ（链到文档），这一行也能搜到。
pub fn entry_row(
    ui: &mut Ui<Message>,
    page: &Page,
    kind: Kind,
    entry: &Entry,
    toggle: Option<(bool, Message)>,
    removable: bool,
    info: Option<&str>,
) -> Result<NodeId, RenderError> {
    let theme = &page.theme;
    if theme.look != Look::Plain {
        return native_row(ui, page, kind, entry, (toggle, removable, info));
    }
    let checkbox = match toggle {
        Some((on, toggle)) => Checkbox::new(on && !entry.broken, &entry.name)
            .disabled(entry.broken)
            .build(ui, theme, ("entry", kind, entry.stem.as_str()), toggle)?,
        None => ui.scene().node(
            Style::default(),
            Visual::Text {
                text: entry.name.clone(),
                style: theme.text(theme.font.size, 400, theme.colors.text),
            },
            &[],
        )?,
    };
    let checkbox = match info {
        Some(text) => {
            let key = ui.key(("row", entry.name.as_str()));
            ui.searchable(key, (&entry.name, Some(text)), &[], &[]);
            let link = ui.info_link(&entry.name);
            let mark = info_with_link(ui, theme, ("info", entry.name.as_str()), text, link)?;
            ui.scene().node(
                Style {
                    flex_direction: FlexDirection::Row,
                    align_items: AlignItems::CENTER,
                    gap: page.gap(6.0),
                    ..Style::default()
                },
                Visual::Group,
                &[checkbox, mark],
            )?
        }
        None => checkbox,
    };
    // 「随包 / 导入」只对码表有意义：词库页里随包领域词库单独一节，
    // 在线下载的词库也不该被标成「导入」。
    let source = if kind == Kind::CodeTable {
        Some(if entry.bundled {
            tr("lists.bundled")
        } else {
            tr("lists.imported")
        })
    } else {
        None
    };
    let detail = if entry.broken {
        tr("lists.broken").to_owned()
    } else {
        let mut parts = vec![count(entry.entries)];
        if !entry.license.is_empty() {
            parts.push(license_label(&entry.license));
        }
        if let Some(source) = source {
            parts.push(source.to_owned());
        }
        parts.join(" · ")
    };
    let detail = text(ui, page, &detail)?;
    let mut trailing = vec![detail];
    if removable && kind == Kind::Dictionary {
        trailing.push(Button::new(tr("lists.export")).build(
            ui,
            theme,
            ("export", kind, entry.stem.as_str()),
            Message::ExportDict(entry.stem.clone()),
        )?);
    }
    if removable {
        trailing.push(Button::new(tr("lists.remove")).build(
            ui,
            theme,
            ("remove", kind, entry.stem.as_str()),
            Message::Remove(kind, entry.stem.clone()),
        )?);
    }
    let trailing = ui.scene().node(
        Style {
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::CENTER,
            gap: page.gap(12.0),
            ..Style::default()
        },
        Visual::Group,
        &trailing,
    )?;
    let space = LengthPercentage::length(page.px(10.0));
    ui.scene().node(
        Style {
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::CENTER,
            justify_content: JustifyContent::SPACE_BETWEEN,
            gap: page.gap(16.0),
            min_size: Size {
                width: LengthPercentageAuto::auto(),
                height: LengthPercentageAuto::length(page.px(theme.control_height + 20.0)),
            },
            padding: Rect {
                top: space,
                bottom: space,
                left: LengthPercentage::length(0.0),
                right: LengthPercentage::length(0.0),
            },
            ..Style::default()
        },
        Visual::Group,
        &[checkbox, trailing],
    )
}

/// 照系统设置画的一本：见文件头。
fn native_row(
    ui: &mut Ui<Message>,
    page: &Page,
    kind: Kind,
    entry: &Entry,
    (toggle, removable, info): (Option<(bool, Message)>, bool, Option<&str>),
) -> Result<NodeId, RenderError> {
    let theme = &page.theme;
    let detail = if entry.broken {
        tr("lists.broken").to_owned()
    } else {
        let license = if entry.license.is_empty() {
            tr("lists.license_unknown").to_owned()
        } else {
            license_label(&entry.license)
        };
        let mut parts = vec![count(entry.entries), license];
        // 「随包 / 导入」只对码表有意义，与 `entry_row` 的 Plain 分支同一口径：
        // 词库页里随包领域词库单独一节，在线下载的词库也不该被标成「导入」。
        if kind == Kind::CodeTable {
            parts.push(if entry.bundled {
                tr("lists.bundled").to_owned()
            } else {
                tr("lists.imported").to_owned()
            });
        }
        parts.join(" · ")
    };
    let mut controls = Vec::new();
    if let Some((on, message)) = toggle {
        controls.push(
            switch(page, on && !entry.broken)
                .disabled(entry.broken)
                .build(ui, theme, ("entry", kind, entry.stem.as_str()), message)?,
        );
    }
    let index = page
        .settings
        .library
        .imported(kind)
        .iter()
        .position(|imported| imported.stem == entry.stem);
    if let Some(index) = index.filter(|_| removable) {
        let popup = Popup::Entry(kind, index);
        controls.push(Button::new("⋯").build(
            ui,
            theme,
            anchor(popup),
            Message::OpenMenu(popup),
        )?);
    }
    let control = ui.scene().node(
        Style {
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::CENTER,
            gap: page.gap(10.0),
            ..Style::default()
        },
        Visual::Group,
        &controls,
    )?;
    // 装好的下载词库在「可下载的词库」里也有同名的一行
    let row = SettingRow::new(&entry.name)
        .id(&entry.stem)
        .control(control);
    // 有说明的（笔画码表的笔顺写法）说明在上、条数许可在下
    match info {
        Some(info) => {
            let caption = text(ui, page, &detail)?;
            row.info(info).caption(caption).build(ui, theme)
        }
        None => row.detail(&detail).build(ui, theme),
    }
}

/// 随包词库（通用词库与领域词库）：两列勾选，名字后面跟条数。
pub fn domain_grid(ui: &mut Ui<Message>, page: &Page) -> Result<NodeId, RenderError> {
    let config = &page.settings.config.dictionaries;
    let mut cells = Vec::new();
    if let Some(base) = &page.settings.library.base {
        let toggle = Message::Set("dictionaries", "base", toml_edit::Value::from(!config.base));
        let checkbox = Checkbox::new(config.base && !base.broken, tr("dictionaries.base"))
            .disabled(base.broken)
            .build(ui, &page.theme, ("domain", base.stem.as_str()), toggle)?;
        let detail = if base.broken {
            tr("lists.broken").to_owned()
        } else {
            count(base.entries)
        };
        let detail = text(ui, page, &detail)?;
        cells.push(grid_cell(ui, page, &[checkbox, detail])?);
    }
    for entry in &page.settings.library.domains {
        // 通用词库缺省开着，关掉是记进 disabled；领域词库缺省关着，打开是记进 domains
        let (on, message) = if entry.stem == GENERAL_DICTIONARY {
            (
                config.is_enabled(&entry.stem),
                toggle_disabled(Kind::Dictionary, &config.disabled, &entry.stem),
            )
        } else {
            let on = config.is_domain_enabled(&entry.stem);
            let domains: Vec<String> = if on {
                config
                    .domains
                    .iter()
                    .filter(|stem| **stem != entry.stem)
                    .cloned()
                    .collect()
            } else {
                config
                    .domains
                    .iter()
                    .cloned()
                    .chain(std::iter::once(entry.stem.clone()))
                    .collect()
            };
            (on, Message::SetList("dictionaries", "domains", domains))
        };
        // 随包词库的名字都带着这个前缀，页上已经分了组，去掉
        let name = entry
            .name
            .strip_prefix(DOMAIN_PREFIX)
            .unwrap_or(&entry.name);
        let checkbox = Checkbox::new(on && !entry.broken, name)
            .disabled(entry.broken)
            .build(ui, &page.theme, ("domain", entry.stem.as_str()), message)?;
        let detail = text(ui, page, &count(entry.entries))?;
        cells.push(grid_cell(ui, page, &[checkbox, detail])?);
    }
    let gap = LengthPercentage::length(page.px(14.0));
    ui.scene().node(
        Style {
            flex_direction: FlexDirection::Row,
            flex_wrap: FlexWrap::Wrap,
            gap: Size {
                width: LengthPercentage::length(0.0),
                height: gap,
            },
            padding: Rect {
                top: gap,
                bottom: gap,
                left: LengthPercentage::length(0.0),
                right: LengthPercentage::length(0.0),
            },
            ..Style::default()
        },
        Visual::Group,
        &cells,
    )
}

/// 随包词库格子里的一格：占半行，勾选框后面跟条数。
fn grid_cell(
    ui: &mut Ui<Message>,
    page: &Page,
    children: &[NodeId],
) -> Result<NodeId, RenderError> {
    ui.scene().node(
        Style {
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::CENTER,
            gap: page.gap(8.0),
            size: Size {
                width: Dimension::percent(0.5),
                height: Dimension::auto(),
            },
            ..Style::default()
        },
        Visual::Group,
        children,
    )
}

/// 列表接上它的操作行（新增、导入、添加）：三套外观都放在列表上面，列表再长也不用滚到底才点得到。
pub fn with_actions(items: Vec<NodeId>, actions: Vec<NodeId>) -> Vec<NodeId> {
    actions.into_iter().chain(items).collect()
}

/// 末尾的导入行：按钮，导入中变灰，结果显示在下面。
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

fn text(ui: &mut Ui<Message>, page: &Page, text: &str) -> Result<NodeId, RenderError> {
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
fn count(entries: usize) -> String {
    match compact(entries as u64) {
        Some((number, unit)) => tr_args("lists.entries_large", &[("n", &number), ("unit", &unit)]),
        None => tr_args("lists.entries", &[("n", &entries)]),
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

#[cfg(test)]
mod tests {
    use super::count;

    #[test]
    fn counts_read_naturally() {
        bamboo_slip_i18n::pin_locale("zh-Hans");
        assert_eq!(count(865), "865 条");
        assert_eq!(count(32_456), "3.2 万条");
        assert_eq!(count(87_000), "8.7 万条");
        assert_eq!(count(120_000), "12 万条");
    }
}
