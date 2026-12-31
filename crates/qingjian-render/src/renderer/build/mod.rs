//! 实例化：主题模板 + 一帧数据 → 场景树。节点按 `when` 取舍、按 `bind` 填数据，`use` 展开组件、`repeat` 按列表展开。
//!
//! 一个模板节点可能产出零个（条件不成立、绑定为空）或多个（`repeat`）场景节点，所以都往 `out` 里推。

mod cell;
mod clip;
mod context;
mod frame;
mod layout_style;
mod leaf;
mod matrix;
mod row;

use bamboo_slip::taffy::NodeId;

use crate::frame::Frame;
use crate::layout::Layout;
use crate::renderer::{HitTarget, StatusCell};
use crate::theme::Theme;
use crate::theme::file::node::{BorderSpec, BoxSpec, EffectSpec, NodeKind, NodeSpec};
use crate::theme::file::{ColorSpec, FontRef};
use bamboo_slip::RenderError;
use bamboo_slip::{Effect, Scene, Visual};
use bamboo_slip::{FontSpec, TextPainter, TextStyle};

use context::Context;
pub(crate) use context::is_condition;
pub(super) use frame::resolve_fill;

pub(super) struct Builder<'a> {
    pub(super) scene: &'a mut Scene,

    pub(super) theme: &'a Theme,

    /// 点 → 像素。
    pub(super) scale: f32,

    /// 量光标位置用。
    pub(super) text: &'a mut TextPainter,

    /// 状态条各格的盒子，按格的顺序；条件不成立没画出来的格为 `None`。
    pub(super) cell_nodes: Vec<Option<NodeId>>,

    /// 候选窗口里各候选产出的节点（第几个候选，节点）：点击区域取它们的外接矩形。
    pub(super) candidate_nodes: Vec<(usize, NodeId)>,

    /// 各候选译文里每条译词的片段节点（第几个候选，第几条，节点）。
    pub(super) sense_nodes: Vec<(usize, usize, NodeId)>,

    /// 写了 `action` 的节点（点中的目标，节点）。
    pub(super) action_nodes: Vec<(HitTarget, NodeId)>,

    /// 拼音行的节点与各字之间那道缝离行首的 x（像素），排版后换成 [`super::PreeditHit`]。
    pub(super) preedit_node: Option<(NodeId, Vec<f32>)>,

    /// 壳在窗口底下垫了系统材质：根节点的底色换成这个着色（`None` 不着色）、不画投影。实例化根节点时取走。
    pub(super) material_root: Option<Option<ColorSpec>>,

    /// 垫了材质时根节点改用的圆角（点）：壳的材质圆角由系统定死时给，`None` 照主题。
    pub(super) material_corner: Option<f32>,

    /// 根节点的圆角（像素），壳按它裁材质。
    pub(super) root_radius: f32,
}

impl<'a> Builder<'a> {
    /// 只建普通节点（状态条、面板与键位提示的装饰）用的实例化器：不垫材质，各类登记从空开始。
    pub(super) fn plain(
        scene: &'a mut Scene,
        theme: &'a Theme,
        scale: f32,
        text: &'a mut TextPainter,
    ) -> Self {
        Self {
            scene,
            theme,
            scale,
            text,
            cell_nodes: Vec::new(),
            candidate_nodes: Vec::new(),
            sense_nodes: Vec::new(),
            action_nodes: Vec::new(),
            preedit_node: None,
            material_root: None,
            material_corner: None,
            root_radius: 0.0,
        }
    }

    /// 装饰节点：没有数据（条件按空帧算），写了 `action` 也不当点击区域。
    pub(super) fn decorations<'s>(
        &mut self,
        specs: impl Iterator<Item = &'s NodeSpec>,
    ) -> Result<Vec<NodeId>, RenderError> {
        let frame = Frame::default();
        let mut out = Vec::new();
        for spec in specs {
            self.instantiate(spec, Context::new(&frame), &BoxSpec::default(), &mut out)?;
        }
        Ok(out)
    }
}

impl Builder<'_> {
    /// 候选窗口的根节点。
    pub(super) fn window(&mut self, frame: &Frame, layout: Layout) -> Result<NodeId, RenderError> {
        let windows = &self.theme.file().windows;
        let spec = match layout {
            Layout::Vertical => &windows.vertical,
            Layout::Horizontal => &windows.horizontal,
            Layout::Strip => &windows.strip,
        };
        let shown = clip::shown(frame);
        let mut ctx = Context::new(&shown);
        ctx.reverse_vertical = layout == Layout::Vertical && frame.reversed;
        self.root(spec, ctx)
    }

    /// 状态条的根节点（主题写了 `status_bar.root`）：格子按 `cells` 展开，各格的盒子记在 [`Self::cell_nodes`]。
    pub(super) fn status(
        &mut self,
        spec: &NodeSpec,
        frame: &Frame,
        cells: &[StatusCell],
    ) -> Result<NodeId, RenderError> {
        self.root(spec, Context::status(frame, cells))
    }

    /// 实例化根模板；什么都没产出（条件不成立）时给一个空节点。
    fn root(&mut self, spec: &NodeSpec, ctx: Context) -> Result<NodeId, RenderError> {
        let mut out = Vec::with_capacity(1);
        self.node(spec, ctx, &BoxSpec::default(), &mut out)?;
        let root = match out.first() {
            Some(&root) => root,
            None => self
                .scene
                .node(bamboo_slip::taffy::Style::default(), Visual::Group, &[])?,
        };
        Ok(root)
    }

    /// 实例化一个模板节点；`over` 是外层 `use` 写的盒子属性，盖过这个节点自己的。写了 `action` 的，产出的节点都登记成点击区域。
    fn node(
        &mut self,
        spec: &NodeSpec,
        ctx: Context,
        over: &BoxSpec,
        out: &mut Vec<NodeId>,
    ) -> Result<(), RenderError> {
        let before = out.len();
        self.instantiate(spec, ctx, over, out)?;
        if let Some(action) = spec.action {
            let target = action.target();
            self.action_nodes
                .extend(out[before..].iter().map(|&node| (target, node)));
        }
        Ok(())
    }

    fn instantiate(
        &mut self,
        spec: &NodeSpec,
        ctx: Context,
        over: &BoxSpec,
        out: &mut Vec<NodeId>,
    ) -> Result<(), RenderError> {
        if spec.when.as_deref().is_some_and(|when| !ctx.holds(when)) {
            return Ok(());
        }
        let layout = spec.layout.overridden_by(over);
        let theme = self.theme;
        match &spec.kind {
            NodeKind::Frame { .. } => {
                self.frame(spec, &layout, ctx, out)?;
                self.mark_transition(spec, out);
                Ok(())
            }
            NodeKind::Use { component } => match theme.file().components.get(component) {
                Some(component) => self.node(component, ctx, &layout, out),
                None => Ok(()),
            },
            NodeKind::Repeat { bind, component } if bind == "cells" => {
                let Some(component) = theme.file().components.get(component) else {
                    return Ok(());
                };
                let cells = ctx.cells;
                for (i, cell) in cells.iter().enumerate() {
                    let before = out.len();
                    self.node(component, ctx.with_cell(cell, i, cells.len()), &layout, out)?;
                    // 每格第一个产出的节点就是这一格的盒子，点击按它的右边界分格
                    self.cell_nodes.push(out.get(before).copied());
                }
                Ok(())
            }
            NodeKind::Repeat { bind, component } => {
                let (Some(rows), Some(component)) =
                    (ctx.list(bind), theme.file().components.get(component))
                else {
                    return Ok(());
                };
                let mut order: Vec<usize> = (0..rows.len()).collect();
                if ctx.frame.reversed && !ctx.reverse_vertical {
                    order.reverse();
                }
                for i in order {
                    let row = &rows[i];
                    let row_ctx = ctx.with_row(row, i, rows.len());
                    let before = out.len();
                    self.node(component, row_ctx, &layout, out)?;
                    self.candidate_nodes
                        .extend(out[before..].iter().map(|&node| (i, node)));
                }
                Ok(())
            }
            _ => {
                if let Some(node) = self.leaf(spec, &layout, ctx)? {
                    out.push(node);
                    self.mark_transition(spec, out);
                }
                Ok(())
            }
        }
    }

    /// 节点写了 `id` 与 `transition`：登记到刚产出的场景节点上（`out` 的最后一个）；写了 `animation` 同样登记。
    fn mark_transition(&mut self, spec: &NodeSpec, out: &[NodeId]) {
        if let (Some(animation), Some(&node)) = (&spec.animation, out.last()) {
            self.scene
                .set_animation(node, animation.keyframes(self.scale));
        }
        if let (Some(id), Some(transition), Some(&node)) = (&spec.id, &spec.transition, out.last())
        {
            let duration =
                std::time::Duration::from_secs_f32(transition.duration.max(0.0) / 1000.0);
            self.scene
                .set_transition(node, id.clone(), duration, transition.easing);
        }
    }

    /// 盒子属性里的不透明度（作用于整棵子树）与效果设到节点上；`effects` 为假时不设效果。
    fn apply_layer(&mut self, node: NodeId, layout: &BoxSpec, ctx: Context, effects: bool) {
        if let Some(opacity) = layout.opacity
            && opacity < 1.0
        {
            self.scene.set_opacity(node, opacity);
        }
        if let Some(effects) = layout.effects.as_ref().filter(|_| effects) {
            let effects = effects.iter().map(|spec| self.effect(spec, ctx)).collect();
            self.scene.set_effects(node, effects);
        }
    }

    /// 效果换成像素、颜色按当前数据与外观取值。
    fn effect(&self, spec: &EffectSpec, ctx: Context) -> Effect {
        spec.to_effect(self.scale, self.color(&spec.shadow().color, ctx))
    }

    /// 节点颜色：条件写法按当前数据取分支，再按外观取值。
    fn color(&self, spec: &ColorSpec, ctx: Context) -> bamboo_slip::Color {
        let color = match spec {
            ColorSpec::Fixed(color) => color,
            ColorSpec::Switch {
                condition,
                then,
                otherwise,
            } => {
                if ctx.holds(condition) {
                    then
                } else {
                    otherwise
                }
            }
        };
        self.theme.color(color)
    }

    /// 命名文字样式按倍数换成像素、配上颜色与当前外观的 gamma。
    /// 文字的描边：宽度换成像素、颜色按当前数据与外观取值。
    fn stroke(
        &self,
        stroke: Option<&BorderSpec>,
        ctx: Context,
    ) -> Option<(f32, bamboo_slip::Color)> {
        stroke.map(|stroke| (stroke.width * self.scale, self.color(&stroke.color, ctx)))
    }

    fn text_style(&self, font: &FontRef, color: bamboo_slip::Color) -> TextStyle {
        self.styled(self.theme.window_font_ref(font), color)
    }

    /// `spec` 是点，换成像素。
    fn styled(&self, spec: FontSpec, color: bamboo_slip::Color) -> TextStyle {
        TextStyle::new(
            spec.scaled(self.scale),
            spec.size,
            color,
            self.theme.text_gamma(),
        )
    }
}
