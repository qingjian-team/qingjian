//! 「v 模式」页：表达式模式的入口键、日历快捷顺序、`cb` 取剪贴板，以及用户自备的年号表。
//!
//! 这些以前散在「快捷键」页与单独的「年号」页里；v 模式是自己的一个功能面，
//! 相关开关放一起才好找。表不随包：成型的年号表多按 CC BY-NC-SA 发布，与 GPL 不兼容。

use bamboo_slip::taffy::NodeId;
use bamboo_slip::{Button, RenderError, SettingRow, Ui, group, paragraph, section_title, toolbar};

use crate::i18n::{tr, tr_args};
use crate::message::Message;
use crate::support::Feature;
use crate::view::Page;
use crate::view::pages::shortcuts::mode_key;
use crate::view::parts::controls::toggle_info;

pub fn expression(ui: &mut Ui<Message>, page: &Page) -> Result<Vec<NodeId>, RenderError> {
    let theme = &page.theme;
    let config = &page.settings.config;
    let state = &page.settings.reigns;
    let mut out = Vec::new();

    out.push(paragraph(ui, theme, tr("expression.intro"), None)?);

    // 入口键：v / u / i 三者对调；问字用的是另一个键，仍在「快捷键」页
    let mode = config.shortcut.mode.sanitized();
    let mut rows = vec![
        SettingRow::new(tr("shortcuts.expression"))
            .info(tr("shortcuts.expression_info"))
            .control(mode_key(ui, page, "expression", mode.expression)?)
            .build(ui, theme)?,
    ];
    if Feature::VClipboardArg.here() {
        rows.push(toggle_info(
            ui,
            page,
            tr("shortcuts.v_clipboard_cb"),
            Some(tr("shortcuts.v_clipboard_cb_info")),
            ("general", "v_mode_clipboard_cb"),
            config.general.v_mode_clipboard_cb,
            false,
        )?);
    }
    out.push(section_title(ui, theme, tr("expression.section_keys"))?);
    out.push(group(ui, theme, &rows)?);

    // 年号表：这一行带 ⓘ，本页的帮助链接挂在它上面
    out.push(section_title(ui, theme, tr("expression.section_reigns"))?);
    let status = state.status();
    out.push(
        SettingRow::new(tr("reigns.section_table"))
            .detail(&status)
            .info(tr("reigns.not_bundled"))
            .build(ui, theme)?,
    );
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
    out.push(paragraph(ui, theme, tr("reigns.format"), None)?);
    out.push(paragraph(
        ui,
        theme,
        "明\t崇祯\t思宗\t1628\t1\t1644\t3",
        None,
    )?);
    Ok(out)
}
