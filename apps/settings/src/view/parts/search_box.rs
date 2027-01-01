//! 数据表格页的搜索框：macOS 占满工具行剩下的宽度，Windows / Linux 定宽、窄了能压。

use std::sync::Arc;

use bamboo_slip::taffy::{Dimension, FlexDirection, LengthPercentageAuto, NodeId, Size, Style};
use bamboo_slip::{Look, RenderError, TextField, Ui, Visual};

use crate::message::{FieldId, Message};
use crate::view::Page;
use crate::view::icons::Glyph;
use crate::view::parts::menus::field_context_menu;

/// Windows / Linux 上的宽度（点）。
const WIDTH: f32 = 220.0;

/// `id` 那个输入框还没建好时没有。
pub fn search_box(
    ui: &mut Ui<Message>,
    page: &Page,
    id: FieldId,
    placeholder: &str,
) -> Result<Option<NodeId>, RenderError> {
    let Some(edit) = page.settings.fields.get(&id) else {
        return Ok(None);
    };
    let theme = &page.theme;
    let mac = theme.look == Look::Mac;
    let mut field = TextField::new(edit)
        .placeholder(placeholder)
        .icon(Arc::new(Glyph::Search))
        .stretch()
        .context_menu(field_context_menu(id));
    if mac {
        field = field.filled();
    }
    let input = field.build(
        ui,
        theme,
        ("field", id),
        move |edit| Message::Edit(id, edit),
        None,
        Some(Message::Cancel(id)),
    )?;
    ui.scene()
        .node(
            Style {
                flex_direction: FlexDirection::Column,
                flex_grow: if mac { 1.0 } else { 0.0 },
                flex_shrink: 1.0,
                size: Size {
                    width: if mac {
                        Dimension::auto()
                    } else {
                        Dimension::length(page.px(WIDTH))
                    },
                    height: Dimension::auto(),
                },
                min_size: Size {
                    width: LengthPercentageAuto::length(0.0),
                    height: LengthPercentageAuto::auto(),
                },
                ..Style::default()
            },
            Visual::Group,
            &[input],
        )
        .map(Some)
}
