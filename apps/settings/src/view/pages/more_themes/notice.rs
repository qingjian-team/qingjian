//! 换主题、更新、移除之后的那句话：排在列表上面；往下滚过它时另画一条贴在内容区顶上，不用滚回去就能点「撤销」。

use bamboo_slip::taffy::{
    AlignItems, Dimension, FlexDirection, JustifyContent, LengthPercentage, LengthPercentageAuto,
    NodeId, Position, Rect, Size, Style,
};
use bamboo_slip::{BoxPaint, Button, Fill, Look, RenderError, Ui, Visual};

use crate::i18n::tr;
use crate::message::{Message, ThemeMessage};
use crate::view::Page;

/// 贴顶时离窗口上边多远（点）：让开 macOS 的工具栏、Windows 的标题栏。
fn pinned_top(look: Look) -> f32 {
    match look {
        Look::Plain => 12.0,
        Look::Mac | Look::Fluent => 56.0,
    }
}

pub fn notice(ui: &mut Ui<Message>, page: &Page) -> Result<Option<NodeId>, RenderError> {
    let Some(("themes", text)) = &page.settings.notice else {
        return Ok(None);
    };
    let key = ui.key("theme-notice");
    let top = page.px(pinned_top(page.theme.look));
    // 刚出现的这一帧还没有位置，看它下面第一排卡片滚到哪了
    let anchor = ui.rect(key).or_else(|| ui.rect(ui.key(super::card::GRID)));
    let node = bar(ui, page, text, "theme-undo", Style::default())?;
    ui.interact(node, key, bamboo_slip::Interact::new());
    if let Some((x, y, width, _)) = anchor
        && y < top
    {
        let pinned = bar(
            ui,
            page,
            text,
            "theme-undo-pinned",
            Style {
                position: Position::Absolute,
                inset: Rect {
                    left: LengthPercentageAuto::length(x),
                    top: LengthPercentageAuto::length(top),
                    right: LengthPercentageAuto::auto(),
                    bottom: LengthPercentageAuto::auto(),
                },
                size: Size {
                    width: Dimension::length(width),
                    height: Dimension::auto(),
                },
                ..Style::default()
            },
        )?;
        ui.overlay(pinned);
    }
    Ok(Some(node))
}

fn bar(
    ui: &mut Ui<Message>,
    page: &Page,
    text: &str,
    local: &'static str,
    place: Style,
) -> Result<NodeId, RenderError> {
    let theme = &page.theme;
    let colors = &theme.colors;
    let mut children = vec![ui.scene().node(
        Style {
            flex_shrink: 1.0,
            ..Style::default()
        },
        Visual::Text {
            text: text.to_owned(),
            style: theme.text(theme.font.size, 400, colors.text).wrapped(),
        },
        &[],
    )?];
    if page.settings.gallery.undo.is_some() {
        children.push(Button::new(tr("common.undo")).build(
            ui,
            theme,
            local,
            Message::Theme(ThemeMessage::Undo),
        )?);
    }
    let side = LengthPercentage::length(page.px(14.0));
    let edge = LengthPercentage::length(page.px(7.0));
    ui.scene().node(
        Style {
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::CENTER,
            justify_content: JustifyContent::SPACE_BETWEEN,
            gap: page.gap(12.0),
            padding: Rect {
                left: side,
                right: side,
                top: edge,
                bottom: edge,
            },
            ..place
        },
        Visual::Box(BoxPaint {
            fill: Some(Fill::Solid(colors.popup)),
            border: Some((page.px(1.0), colors.line)),
            radius: page.px(theme.radius * 1.5),
        }),
        &children,
    )
}
