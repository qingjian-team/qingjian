//! 「辅码码表」页：内置码表、自己导入的码表与方案码表；顶部放导入入口，正在使用的标「正在使用」。
//! 自己导入的码表移除前弹确认框；macOS 收进「⋯」菜单，Windows / Linux 只有一项操作直接放「移除」按钮。

use bamboo_slip::taffy::NodeId;
use bamboo_slip::{Button, Look, RenderError, SettingRow, Ui, group, paragraph};
use qingjian_platform::code_tables;

use crate::i18n::{tr, tr_args};
use crate::library::{Entry, Kind};
use crate::message::{Message, Popup};
use crate::view::Page;
use crate::view::parts::dialogs::confirm_danger;
use crate::view::parts::lists::{
    entry_count, import_row, join_details, license_label, secondary_text, with_actions,
};
use crate::view::parts::menus::anchor;

pub fn codes(ui: &mut Ui<Message>, page: &Page) -> Result<Vec<NodeId>, RenderError> {
    let theme = &page.theme;
    let settings = page.settings;
    let library = &settings.library;
    let aux = &settings.config.aux_code;
    let active_stem = aux.pick(
        library
            .aux_options()
            .iter()
            .map(|entry| entry.stem.as_str()),
    );

    let mut rows = Vec::new();
    for entry in &library.bundled_codes {
        let in_use = aux.enabled && active_stem == Some(entry.stem.as_str());
        let info = match entry.stem.as_str() {
            code_tables::STROKE => Some(tr("input.stroke_info")),
            code_tables::FIRST_COMPONENT => Some(tr("input.first_component_info")),
            _ => None,
        };
        rows.push(code_row(ui, page, entry, true, None, in_use, info)?);
    }
    for (index, entry) in library.codes.iter().enumerate() {
        let in_use = aux.enabled && active_stem == Some(entry.stem.as_str());
        rows.push(code_row(ui, page, entry, false, Some(index), in_use, None)?);
    }
    for entry in &library.aux_schemes {
        let in_use = aux.enabled && active_stem == Some(entry.stem.as_str());
        rows.push(code_row(ui, page, entry, false, None, in_use, None)?);
    }

    let import = import_row(
        ui,
        page,
        Kind::CodeTable,
        tr("input.import_code_table"),
        tr("input.import_code_table_info"),
    )?;
    let rows = with_actions(rows, vec![import]);

    let out = vec![
        group(ui, theme, &rows)?,
        paragraph(ui, theme, tr("codes.footer"), Some(theme.colors.secondary))?,
    ];

    if let Some(confirm) = &settings.remove_confirm
        && confirm.kind == Kind::CodeTable
    {
        confirm_danger(
            ui,
            page,
            "remove-code-confirm",
            &tr_args("common.remove_title", &[("name", &confirm.name)]),
            tr("common.remove_info"),
            tr("common.remove"),
            Message::ConfirmRemove,
            Message::CancelRemove,
        )?;
    }

    Ok(out)
}

fn code_row(
    ui: &mut Ui<Message>,
    page: &Page,
    entry: &Entry,
    builtin: bool,
    imported_index: Option<usize>,
    in_use: bool,
    info: Option<&str>,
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
        join_details(
            theme.look,
            &[
                if builtin { tr("common.builtin") } else { "" },
                &entry_count(entry.entries),
                &license,
            ],
        )
    };
    let mut row = SettingRow::new(&entry.name).id(&entry.stem);
    if in_use {
        row = row.highlight(tr("common.in_use"));
    }
    if let Some(index) = imported_index {
        let control = if theme.look == Look::Mac {
            let popup = Popup::Entry(Kind::CodeTable, index);
            Button::new("⋯").build(ui, theme, anchor(popup), Message::OpenMenu(popup))?
        } else {
            Button::new(tr("lists.remove")).build(
                ui,
                theme,
                ("remove-code", entry.stem.as_str()),
                Message::RequestRemove(Kind::CodeTable, entry.stem.clone()),
            )?
        };
        row = row.control(control);
    }
    match info {
        Some(info) => {
            let caption = secondary_text(ui, page, &detail)?;
            row.info(info).caption(caption).build(ui, theme)
        }
        None => row.detail(&detail).build(ui, theme),
    }
}
