//! 对话框：盖住整窗的半透明底（挡住底下的点击），中间一张卡片：标题、内容、一排按钮。是浮层（[`crate::Ui::overlay`]），不被滚动区裁掉。
//! 卡片最高离窗口上下各留 [`MARGIN`]，再高就中间的内容滚，标题和按钮一直看得见。
//! 开着时键盘圈在里面（[`Interact::modal`]），关掉后焦点回到打开前的地方。
//! 开关由使用方决定：要显示的那一帧调 [`Dialog::build`]，内容自己建好传进来。

use std::hash::Hash;

use taffy::{
    AlignItems, Dimension, FlexDirection, JustifyContent, LengthPercentage, LengthPercentageAuto,
    NodeId, Rect, Size, Style,
};

use super::parts::{overlay, padding, size, solid};
use super::{ScrollArea, WidgetTheme};
use crate::error::RenderError;
use crate::scene::{Effect, EffectKind, Visual};
use crate::ui::{Interact, KeyCode, Ui};

/// 卡片离窗口上下边至少多远（点）。
const MARGIN: f32 = 20.0;

/// 内容区四周让出的一圈（点）：滚动区会裁掉伸到外面的焦点环。
const BLEED: f32 = 6.0;

pub struct Dialog<'a> {
    /// 卡片宽度（点）。
    pub width: f32,

    pub title: NodeId,

    /// 竖排的内容，太高时滚。
    pub body: &'a [NodeId],

    /// 最下面那排按钮。
    pub actions: NodeId,
}

impl Dialog<'_> {
    /// Esc 产出 `on_cancel`；焦点不在按钮或输入框上时回车产出 `on_enter`（缺省按钮），`None` 不响应。
    pub fn build<M: Clone + 'static>(
        self,
        ui: &mut Ui<M>,
        theme: &WidgetTheme,
        local: impl Hash,
        on_enter: Option<M>,
        on_cancel: M,
    ) -> Result<(), RenderError> {
        let key = ui.key(local);
        let colors = &theme.colors;
        let bleed = theme.px(BLEED);
        let column = ui.scene().node(
            Style {
                flex_direction: FlexDirection::Column,
                padding: padding(theme, BLEED, BLEED),
                gap: super::parts::gap(theme, 12.0),
                ..Style::default()
            },
            Visual::Group,
            self.body,
        )?;
        let pull = LengthPercentageAuto::length(-bleed);
        let content = ScrollArea::new(Style {
            flex_shrink: 1.0,
            margin: Rect {
                left: pull,
                right: pull,
                top: pull,
                bottom: pull,
            },
            ..Style::default()
        })
        .build(ui, theme, (key, "body"), column)?;
        let children = [fixed(ui, self.title)?, content, fixed(ui, self.actions)?];
        let card = ui.scene().node(
            Style {
                flex_direction: FlexDirection::Column,
                size: size(Some(theme.px(self.width)), None),
                max_size: Size {
                    width: LengthPercentageAuto::percent(1.0),
                    height: LengthPercentageAuto::percent(1.0),
                },
                padding: padding(theme, 18.0, 20.0),
                gap: super::parts::gap(theme, 12.0),
                ..Style::default()
            },
            solid(
                Some(colors.popup),
                Some((theme.px(1.0), colors.line)),
                theme.px(theme.radius * 1.5),
            ),
            &children,
        )?;
        ui.scene().set_effects(
            card,
            vec![Effect {
                kind: EffectKind::DropShadow,
                x: 0.0,
                y: theme.px(10.0),
                blur: theme.px(30.0),
                spread: 0.0,
                color: colors.shadow,
            }],
        );
        ui.interact(card, key.child("card"), Interact::new());
        let scrim = ui.scene().node(
            Style {
                justify_content: JustifyContent::CENTER,
                align_items: AlignItems::CENTER,
                padding: Rect {
                    left: LengthPercentage::length(0.0),
                    right: LengthPercentage::length(0.0),
                    top: LengthPercentage::length(theme.px(MARGIN)),
                    bottom: LengthPercentage::length(theme.px(MARGIN)),
                },
                ..overlay()
            },
            Visual::solid(colors.shadow, 0.0),
            &[card],
        )?;
        // 底下的东西点不到：命中先落在这层上
        ui.interact(
            scrim,
            key,
            Interact::new()
                .modal()
                .on_key(move |press| match press.key {
                    KeyCode::Escape => Some(on_cancel.clone()),
                    KeyCode::Enter => on_enter.clone(),
                    _ => None,
                }),
        );
        ui.overlay(scrim);
        Ok(())
    }
}

/// 内容要滚时也不被压矮的一块。
fn fixed<M>(ui: &mut Ui<M>, child: NodeId) -> Result<NodeId, RenderError> {
    ui.scene().node(
        Style {
            flex_direction: FlexDirection::Column,
            flex_shrink: 0.0,
            size: Size {
                width: Dimension::percent(1.0),
                height: Dimension::auto(),
            },
            ..Style::default()
        },
        Visual::Group,
        &[child],
    )
}
