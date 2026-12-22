//! 通用危险操作确认弹窗（批量删除、清空、移除导入词库等）：主动作红字普通按钮，Windows / Linux 缺省按钮（回车）是「取消」，macOS 不响应回车。

use bamboo_slip::taffy::{AlignItems, Dimension, FlexDirection, JustifyContent, Size, Style};
use bamboo_slip::{Button, Dialog, Look, RenderError, Ui, Visual, paragraph};

use crate::i18n::tr;
use crate::message::Message;
use crate::view::Page;

/// 渲染一个模态危险确认弹窗，自动挂到根浮层上。
#[allow(clippy::too_many_arguments)]
pub fn confirm_danger(
    ui: &mut Ui<Message>,
    page: &Page,
    local: &'static str,
    title: &str,
    body: &str,
    action_label: &str,
    on_confirm: Message,
    on_cancel: Message,
) -> Result<(), RenderError> {
    let theme = &page.theme;
    let heading = ui.scene().node(
        Style::default(),
        Visual::Text {
            text: title.to_owned(),
            style: theme.text(
                if theme.look == Look::Mac { 15.0 } else { 18.0 },
                600,
                theme.colors.text,
            ),
        },
        &[],
    )?;
    let info = paragraph(ui, theme, body, Some(theme.colors.secondary))?;
    let is_mac = theme.look == Look::Mac;
    let cancel = if is_mac {
        Button::new(tr("common.cancel")).build(ui, theme, (local, "cancel"), on_cancel.clone())?
    } else {
        Button::new(tr("common.cancel")).primary().build(
            ui,
            theme,
            (local, "cancel"),
            on_cancel.clone(),
        )?
    };
    let confirm =
        Button::new(action_label)
            .danger()
            .build(ui, theme, (local, "confirm"), on_confirm)?;
    let buttons = if is_mac {
        [cancel, confirm]
    } else {
        [confirm, cancel]
    };
    let bar = ui.scene().node(
        Style {
            flex_direction: FlexDirection::Row,
            justify_content: JustifyContent::FLEX_END,
            align_items: AlignItems::CENTER,
            gap: page.gap(8.0),
            size: Size {
                width: Dimension::percent(1.0),
                height: Dimension::auto(),
            },
            ..Style::default()
        },
        Visual::Group,
        &buttons,
    )?;
    let width = if is_mac { 340.0 } else { 400.0 };
    let on_enter = (!is_mac).then(|| on_cancel.clone());
    Dialog {
        width,
        title: heading,
        body: &[info],
        actions: bar,
    }
    .build(ui, theme, local, on_enter, on_cancel)
}
