//! 「年号」页：导入用户自己准备的年号表。
//!
//! 表不随包：成型的年号表（上海图书馆开放数据、DDBC 等）多按 CC BY-NC-SA 发布，
//! 与本项目的 GPL-3.0-or-later 不兼容。这里只管导入与状态，换算在 core（`shortcut::reign`）。

use bamboo_slip::taffy::NodeId;
use bamboo_slip::{Button, RenderError, SettingRow, Ui, paragraph, section_title, toolbar};

use crate::i18n::{tr, tr_args};
use crate::message::Message;
use crate::view::Page;

pub fn reigns(ui: &mut Ui<Message>, page: &Page) -> Result<Vec<NodeId>, RenderError> {
    let theme = &page.theme;
    let state = &page.settings.reigns;
    let mut out = Vec::new();
    out.push(paragraph(ui, theme, tr("reigns.intro"), None)?);

    // 这一行是页面唯一的 ⓘ：说明表为什么不随包，右侧写现在导入了没有
    let status = state.status();
    let row = SettingRow::new(tr("reigns.section_table"))
        .detail(&status)
        .info(tr("reigns.not_bundled"))
        .build(ui, theme)?;
    out.push(row);

    let import = Button::new(tr("reigns.import")).build(
        ui,
        theme,
        "reigns-import",
        Message::ImportReigns,
    )?;
    let source = Button::new(tr("reigns.source")).build(
        ui,
        theme,
        "reigns-source",
        Message::OpenReignsSource,
    )?;
    let remove = Button::new(tr("reigns.remove")).build(
        ui,
        theme,
        "reigns-remove",
        Message::RemoveReigns,
    )?;
    out.push(toolbar(ui, theme, &[import, source, remove])?);

    out.push(paragraph(
        ui,
        theme,
        &tr_args("reigns.path", &[("path", &state.path().display())]),
        None,
    )?);

    out.push(section_title(ui, theme, tr("reigns.section_format"))?);
    out.push(paragraph(ui, theme, tr("reigns.format"), None)?);
    out.push(paragraph(
        ui,
        theme,
        "明\t崇祯\t思宗\t1628\t1\t1644\t3",
        None,
    )?);
    Ok(out)
}
