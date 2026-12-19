//! 面板顶上：搜索框与一排筛选标签。

use std::sync::Arc;

use bamboo_slip::taffy::{
    AlignItems, Dimension, FlexDirection, FlexWrap, JustifyContent, NodeId, Size, Style,
};
use bamboo_slip::{
    BoxPaint, Button, Easing, Fill, Interact, RenderError, SearchField, Ui, Visual, tooltip,
};
use qingjian_clipboard::ClipFilter;

use super::icons::{PlusGlyph, SearchGlyph};
use super::{Context, gap, pad, text_node};
use crate::app::{Message, PanelTab};
use crate::i18n::tr;

/// 搜索框的宽（点，横排时）。
const SEARCH_WIDTH: f32 = 280.0;

fn tab_label(tab: PanelTab) -> &'static str {
    match tab {
        PanelTab::Clip(ClipFilter::All) => tr("filter.all"),
        PanelTab::Clip(ClipFilter::Text) => tr("filter.text"),
        PanelTab::Clip(ClipFilter::Code) => tr("filter.code"),
        PanelTab::Clip(ClipFilter::Image) => tr("filter.image"),
        PanelTab::Clip(ClipFilter::Files) => tr("filter.files"),
        PanelTab::Phrases => tr("filter.phrases"),
    }
}

fn tab_chip(ui: &mut Ui<Message>, context: &Context, tab: PanelTab) -> Result<NodeId, RenderError> {
    let theme = &context.theme;
    let colors = &theme.colors;
    let key = ui.key(("tab", tab));
    let selected = context.app.tab == tab;
    let (fill, text, border) = if selected {
        (colors.accent, colors.on_accent, None)
    } else if ui.state(key).pressed {
        (
            colors.well,
            colors.secondary,
            Some((theme.px(1.0), colors.line)),
        )
    } else if ui.state(key).hovered {
        (
            colors.well_hover,
            colors.text,
            Some((theme.px(1.0), colors.line)),
        )
    } else {
        (
            colors.button,
            colors.text,
            Some((theme.px(1.0), colors.line)),
        )
    };
    let label = text_node(
        ui,
        tab_label(tab).to_owned(),
        theme.text(theme.font.size, 400, text),
        Style::default(),
    )?;
    let node = ui.scene().node(
        Style {
            align_items: AlignItems::CENTER,
            padding: pad(theme, 0.0, 12.0),
            size: Size {
                width: Dimension::auto(),
                height: Dimension::length(theme.px(theme.control_height)),
            },
            flex_shrink: 0.0,
            ..Style::default()
        },
        Visual::Box(BoxPaint {
            fill: Some(Fill::Solid(fill)),
            border,
            radius: theme.px(theme.radius),
        }),
        &[label],
    )?;
    ui.fade(node, key, theme.hover, Easing::Ease);
    // 不拿焦点：点了筛选之后接着打字还是进搜索框
    ui.interact(node, key, Interact::new().on_click(Message::SelectTab(tab)));
    Ok(node)
}

/// 常用语页的紧凑新增按钮：与「设备」同高的小正方形加号图标按钮，悬停提示「新增」。
fn add_phrase_button(ui: &mut Ui<Message>, context: &Context) -> Result<NodeId, RenderError> {
    let theme = &context.theme;
    let colors = &theme.colors;
    let key = ui.key("add-phrase");
    let state = ui.state(key);
    let (fill, ink) = if state.pressed {
        (colors.well, colors.secondary)
    } else if state.hovered {
        (colors.well_hover, colors.text)
    } else {
        (colors.button, colors.text)
    };
    let glyph_size = theme.px(theme.font.size);
    let icon = ui.scene().node(
        Style {
            size: Size {
                width: Dimension::length(glyph_size),
                height: Dimension::length(glyph_size),
            },
            ..Style::default()
        },
        Visual::Icon {
            icon: Arc::new(PlusGlyph),
            size: glyph_size,
            color: ink,
        },
        &[],
    )?;
    let side = theme.px(theme.control_height);
    let node = ui.scene().node(
        Style {
            size: Size {
                width: Dimension::length(side),
                height: Dimension::length(side),
            },
            flex_shrink: 0.0,
            justify_content: JustifyContent::CENTER,
            align_items: AlignItems::CENTER,
            ..Style::default()
        },
        Visual::Box(BoxPaint {
            fill: Some(Fill::Solid(fill)),
            border: Some((theme.px(1.0), colors.line)),
            radius: theme.px(theme.radius),
        }),
        &[icon],
    )?;
    ui.fade(node, key, theme.hover, Easing::Ease);
    ui.interact(node, key, Interact::new().on_click(Message::NewPhrase));
    if state.hovered {
        tooltip(ui, theme, key, tr("phrases.add"), context.size)?;
    }
    Ok(node)
}

/// 竖排模式下的操作行：「设备」保持居中，常用语页时把紧凑 `+` 按钮放在同一行最右侧；非常用语页且无同步时不占位。
fn vertical_actions(
    ui: &mut Ui<Message>,
    devices: Option<NodeId>,
    add: Option<NodeId>,
) -> Result<Option<NodeId>, RenderError> {
    let row = match (devices, add) {
        (None, None) => return Ok(None),
        (Some(devices), None) => return Ok(Some(devices)),
        (None, Some(add)) => ui.scene().node(
            Style {
                size: Size {
                    width: Dimension::percent(1.0),
                    height: Dimension::auto(),
                },
                justify_content: JustifyContent::END,
                align_items: AlignItems::CENTER,
                flex_shrink: 0.0,
                ..Style::default()
            },
            Visual::Group,
            &[add],
        )?,
        (Some(devices), Some(add)) => {
            let spacer = ui.scene().node(
                Style {
                    flex_grow: 1.0,
                    flex_basis: Dimension::length(0.0),
                    ..Style::default()
                },
                Visual::Group,
                &[],
            )?;
            let right = ui.scene().node(
                Style {
                    flex_grow: 1.0,
                    flex_basis: Dimension::length(0.0),
                    justify_content: JustifyContent::END,
                    align_items: AlignItems::CENTER,
                    ..Style::default()
                },
                Visual::Group,
                &[add],
            )?;
            ui.scene().node(
                Style {
                    size: Size {
                        width: Dimension::percent(1.0),
                        height: Dimension::auto(),
                    },
                    align_items: AlignItems::CENTER,
                    flex_shrink: 0.0,
                    ..Style::default()
                },
                Visual::Group,
                &[spacer, devices, right],
            )?
        }
    };
    Ok(Some(row))
}

pub(super) fn toolbar(ui: &mut Ui<Message>, context: &Context) -> Result<NodeId, RenderError> {
    let theme = &context.theme;
    let horizontal = context.app.horizontal();
    let placeholder = match context.app.tab {
        PanelTab::Clip(_) => tr("panel.search"),
        PanelTab::Phrases => tr("panel.search_phrases"),
    };
    let search = SearchField::new(&context.app.search)
        .placeholder(placeholder)
        .icon(Arc::new(SearchGlyph))
        .autofocus()
        .build(
            ui,
            theme,
            "search",
            Message::Search,
            None,
            Some(Message::Close),
        )?;
    // 搜索框撑满父节点，所以宽度定在外面这层
    let search_box = ui.scene().node(
        Style {
            flex_direction: FlexDirection::Column,
            size: Size {
                width: if horizontal {
                    Dimension::length(theme.px(SEARCH_WIDTH))
                } else {
                    Dimension::percent(1.0)
                },
                height: Dimension::auto(),
            },
            ..Style::default()
        },
        Visual::Group,
        &[search],
    )?;
    let mut chips = Vec::with_capacity(ClipFilter::ALL.len() + 1);
    for filter in ClipFilter::ALL {
        chips.push(tab_chip(ui, context, PanelTab::Clip(filter))?);
    }
    chips.push(tab_chip(ui, context, PanelTab::Phrases)?);
    let filters = ui.scene().node(
        Style {
            align_items: AlignItems::CENTER,
            justify_content: JustifyContent::CENTER,
            flex_wrap: if horizontal {
                FlexWrap::NoWrap
            } else {
                FlexWrap::Wrap
            },
            size: Size {
                width: if horizontal {
                    Dimension::auto()
                } else {
                    Dimension::percent(1.0)
                },
                height: Dimension::auto(),
            },
            gap: gap(theme, 6.0),
            flex_shrink: 0.0,
            ..Style::default()
        },
        Visual::Group,
        &chips,
    )?;
    let mut children = vec![search_box, filters];
    let devices = if context.app.link.service().is_some() {
        Some(Button::new(tr("devices.button")).build(
            ui,
            theme,
            "open-devices",
            Message::OpenDevices,
        )?)
    } else {
        None
    };
    let add = if matches!(context.app.tab, PanelTab::Phrases) {
        Some(add_phrase_button(ui, context)?)
    } else {
        None
    };
    if horizontal {
        if let Some(devices) = devices {
            children.push(devices);
        }
        if context.app.paused {
            children.push(text_node(
                ui,
                tr("panel.paused").to_owned(),
                theme.text(theme.small, 400, theme.colors.secondary),
                Style::default(),
            )?);
        }
        if let Some(add) = add {
            children.push(add);
        }
    } else {
        if let Some(actions) = vertical_actions(ui, devices, add)? {
            children.push(actions);
        }
        if context.app.paused {
            children.push(text_node(
                ui,
                tr("panel.paused").to_owned(),
                theme.text(theme.small, 400, theme.colors.secondary),
                Style::default(),
            )?);
        }
    }
    ui.scene().node(
        Style {
            flex_shrink: 0.0,
            flex_direction: if horizontal {
                FlexDirection::Row
            } else {
                FlexDirection::Column
            },
            justify_content: JustifyContent::CENTER,
            align_items: AlignItems::CENTER,
            gap: gap(theme, 10.0),
            ..Style::default()
        },
        Visual::Group,
        &children,
    )
}
