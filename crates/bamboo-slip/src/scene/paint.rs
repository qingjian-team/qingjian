//! 按树序画：先画节点自己（投影垫底、内阴影压在填充上；自己不画的容器取子节点当阴影形状），再画子节点；坐标是父节点位置加布局给的相对位置。
//! 不透明度小于 1 的节点连同子树先画到离屏图层，再按不透明度合成；带循环动画姿态的节点连同子树画进一块缓存的小图，按姿态变换后贴上。

use std::sync::Arc;

use taffy::NodeId;

use super::cache_key::{CacheKey, Slot};
use super::draw::{ShadowCache, draw_shape, draw_visual, effect_mask, opaque_interior};
use super::image_memo::{ImageKey, MemoImage};
use super::{CachedVisual, Fill, LayerPlace};
use super::{EffectKind, Scene, SceneNode, Visual};
use crate::canvas::Canvas;
use crate::error::RenderError;
use crate::svg_image;
use crate::text::TextPainter;

/// 当前画布相对整张输出画布的整数偏移与整张画布的像素宽高。
/// 脏矩形局部重画时往一块小画布上画，效果与图片缓存仍按整张画布的坐标与尺寸建键，100% 命中上一帧缓存。
#[derive(Clone, Copy)]
struct Viewport {
    offset: (i32, i32),

    full_size: (u32, u32),
}

impl Viewport {
    fn full(canvas: &Canvas) -> Self {
        Self {
            offset: (0, 0),
            full_size: (canvas.width(), canvas.height()),
        }
    }
}

impl Scene {
    /// 把 `root` 画到画布上，`(x, y)` 是 `root` 父节点左上角在画布里的像素坐标（根节点就是它自己的左上角）。
    pub fn paint(
        &self,
        root: NodeId,
        canvas: &mut Canvas,
        text: &mut TextPainter,
        x: f32,
        y: f32,
    ) -> Result<(), RenderError> {
        let viewport = Viewport::full(canvas);
        self.paint_in(root, canvas, text, None, x, y, viewport)
    }

    /// 同 [`Self::paint`]，带上跨帧阴影缓存（`Stage` 内部用）。
    pub(crate) fn paint_cached(
        &self,
        root: NodeId,
        canvas: &mut Canvas,
        text: &mut TextPainter,
        shadows: &mut ShadowCache,
        x: f32,
        y: f32,
    ) -> Result<(), RenderError> {
        let viewport = Viewport::full(canvas);
        self.paint_in(root, canvas, text, Some(shadows), x, y, viewport)
    }

    /// 同 [`Self::paint`]，阴影缓存可有可无（分段画时用）。
    pub(super) fn paint_with(
        &self,
        root: NodeId,
        canvas: &mut Canvas,
        text: &mut TextPainter,
        shadows: Option<&mut ShadowCache>,
        x: f32,
        y: f32,
    ) -> Result<(), RenderError> {
        let viewport = Viewport::full(canvas);
        self.paint_in(root, canvas, text, shadows, x, y, viewport)
    }

    /// 把单个节点连同子树画到一块偏移在整张画布 `offset` 处的局部小画布上；`parent` 是它父节点左上角在整张画布里的位置。
    /// 局部重画时画过渡中的节点用。
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn paint_node_region(
        &self,
        node: NodeId,
        canvas: &mut Canvas,
        text: &mut TextPainter,
        shadows: Option<&mut ShadowCache>,
        parent: (f32, f32),
        offset: (i32, i32),
        full_size: (u32, u32),
    ) -> Result<(), RenderError> {
        let viewport = Viewport { offset, full_size };
        self.paint_in(
            node,
            canvas,
            text,
            shadows,
            parent.0 - offset.0 as f32,
            parent.1 - offset.1 as f32,
            viewport,
        )
    }

    /// 节点连同子树按当前位置（过渡中取插值位置）画出来占的整像素矩形（整张画布坐标，含两像素抗锯齿余量）；
    /// `parent` 是父节点左上角在整张画布里的位置。尺寸在过渡中变大时往右下放宽。
    pub(crate) fn placed_bounds(
        &self,
        node: NodeId,
        parent: (f32, f32),
    ) -> Result<(i32, i32, i32, i32), RenderError> {
        let layout = self.tree.layout(node)?;
        let extent = self.subtree_extent(node, parent.0, parent.1)?;
        let (dx, dy, grow_x, grow_y) = match self
            .tree
            .get_node_context(node)
            .and_then(|context| context.placed)
        {
            Some(placed) => (
                placed.x - (parent.0 + layout.location.x),
                placed.y - (parent.1 + layout.location.y),
                (placed.width - layout.size.width).max(0.0),
                (placed.height - layout.size.height).max(0.0),
            ),
            None => (0.0, 0.0, 0.0, 0.0),
        };
        Ok((
            (extent.left + dx).floor() as i32 - 2,
            (extent.top + dy).floor() as i32 - 2,
            (extent.right + dx + grow_x).ceil() as i32 + 2,
            (extent.bottom + dy + grow_y).ceil() as i32 + 2,
        ))
    }

    /// 带姿态的节点原样画出来是不是全透明（透明填充的装饰层）：全透明的不用跟着动画重画。
    pub(crate) fn posed_blank(
        &self,
        node: NodeId,
        text: &mut TextPainter,
        place: LayerPlace,
    ) -> Result<bool, RenderError> {
        if self.posed_layer(node, text, place)?.is_none() {
            return Ok(true);
        }
        let key = self.layer_key(node, place)?;
        Ok(self.visual_cache.borrow().get(&key).is_none_or(|cached| {
            cached
                .pixmap
                .pixels()
                .iter()
                .all(|pixel| pixel.alpha() == 0)
        }))
    }

    /// 把 `root` 画到一块偏移在整张画布 `offset` 处的局部小画布上，供过渡动画脏矩形局部重画。
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn paint_region(
        &self,
        root: NodeId,
        canvas: &mut Canvas,
        text: &mut TextPainter,
        shadows: Option<&mut ShadowCache>,
        origin: (f32, f32),
        offset: (i32, i32),
        full_size: (u32, u32),
    ) -> Result<(), RenderError> {
        let viewport = Viewport { offset, full_size };
        self.paint_in(
            root,
            canvas,
            text,
            shadows,
            origin.0 - offset.0 as f32,
            origin.1 - offset.1 as f32,
            viewport,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn paint_in(
        &self,
        root: NodeId,
        canvas: &mut Canvas,
        text: &mut TextPainter,
        shadows: Option<&mut ShadowCache>,
        x: f32,
        y: f32,
        viewport: Viewport,
    ) -> Result<(), RenderError> {
        if self.skip_animated(root, (x, y)) {
            return Ok(());
        }
        let pose = self.tree.get_node_context(root).and_then(|node| node.pose);
        match pose {
            Some(pose) => self.paint_posed(root, canvas, text, x, y, pose, viewport),
            None => self.paint_body(root, canvas, text, shadows, x, y, viewport),
        }
    }

    /// 带姿态的节点：整棵子树（原样）画进一块离屏小图并缓存，按姿态绕节点中心变换后贴上。
    #[allow(clippy::too_many_arguments)]
    fn paint_posed(
        &self,
        node: NodeId,
        canvas: &mut Canvas,
        text: &mut TextPainter,
        x: f32,
        y: f32,
        pose: crate::animation::Pose,
        viewport: Viewport,
    ) -> Result<(), RenderError> {
        let place = LayerPlace {
            parent: (x + viewport.offset.0 as f32, y + viewport.offset.1 as f32),
            size: viewport.full_size,
        };
        self.draw_posed(
            node,
            canvas,
            text,
            place,
            pose,
            (viewport.offset.0 as f32, viewport.offset.1 as f32),
        )
    }

    /// 带姿态的节点画到 `canvas` 上；`offset` 是 `canvas` 左上角在整张画布里的位置（局部重画时往一块小图上画）。
    pub fn draw_posed(
        &self,
        node: NodeId,
        canvas: &mut Canvas,
        text: &mut TextPainter,
        place: LayerPlace,
        pose: crate::animation::Pose,
        offset: (f32, f32),
    ) -> Result<(), RenderError> {
        let parent = place.parent;
        let Some((left, top)) = self.posed_layer(node, text, place)? else {
            return Ok(());
        };
        let (cx, cy) = self.center(node, parent.0, parent.1)?;
        let transform = pose
            .transform(cx, cy)
            .pre_translate(left as f32, top as f32)
            .post_translate(-offset.0, -offset.1);
        let key = self.layer_key(node, place)?;
        if let Some(cached) = self.visual_cache.borrow().get(&key) {
            canvas.draw_transformed(&cached.pixmap, transform, pose.opacity);
        }
        Ok(())
    }

    /// 带姿态的节点这一帧画出来占的整像素矩形（整张画布坐标，含抗锯齿一像素）：`(left, top, right, bottom)`。
    pub fn posed_bounds(
        &self,
        node: NodeId,
        text: &mut TextPainter,
        place: LayerPlace,
        pose: crate::animation::Pose,
    ) -> Result<Option<(i32, i32, i32, i32)>, RenderError> {
        let parent = place.parent;
        let Some((left, top)) = self.posed_layer(node, text, place)? else {
            return Ok(None);
        };
        let key = self.layer_key(node, place)?;
        let (width, height) = match self.visual_cache.borrow().get(&key) {
            Some(cached) => (cached.pixmap.width() as f32, cached.pixmap.height() as f32),
            None => return Ok(None),
        };
        let (cx, cy) = self.center(node, parent.0, parent.1)?;
        let transform = pose
            .transform(cx, cy)
            .pre_translate(left as f32, top as f32);
        let mut corners = [
            tiny_skia::Point::from_xy(0.0, 0.0),
            tiny_skia::Point::from_xy(width, 0.0),
            tiny_skia::Point::from_xy(0.0, height),
            tiny_skia::Point::from_xy(width, height),
        ];
        transform.map_points(&mut corners);
        let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
        for point in corners {
            x0 = x0.min(point.x);
            y0 = y0.min(point.y);
            x1 = x1.max(point.x);
            y1 = y1.max(point.y);
        }
        Ok(Some((
            x0.floor() as i32 - 1,
            y0.floor() as i32 - 1,
            x1.ceil() as i32 + 1,
            y1.ceil() as i32 + 1,
        )))
    }

    fn layer_key(&self, node: NodeId, place: LayerPlace) -> Result<CacheKey, RenderError> {
        let (parent, size) = (place.parent, place.size);
        let layout = self.tree.layout(node)?;
        let rect = (
            parent.0 + layout.location.x,
            parent.1 + layout.location.y,
            layout.size.width,
            layout.size.height,
        );
        Ok(CacheKey::with_size(node, Slot::Layer, rect, size))
    }

    /// 确保节点整棵子树（原样）已画进缓存小图；返回小图左上角在整张画布里的位置。
    fn posed_layer(
        &self,
        node: NodeId,
        text: &mut TextPainter,
        place: LayerPlace,
    ) -> Result<Option<(i32, i32)>, RenderError> {
        let parent = place.parent;
        let key = self.layer_key(node, place)?;
        if let Some(cached) = self.visual_cache.borrow().get(&key) {
            return Ok(Some((cached.left, cached.top)));
        }
        let extent = self.subtree_extent(node, parent.0, parent.1)?;
        let (left, top) = (extent.left.floor(), extent.top.floor());
        let layer_size = (
            (extent.right.ceil() - left).max(1.0) as u32,
            (extent.bottom.ceil() - top).max(1.0) as u32,
        );
        let mut layer = Canvas::new(layer_size.0, layer_size.1)?;
        let viewport = Viewport::full(&layer);
        self.unsplit(|| {
            self.paint_body(
                node,
                &mut layer,
                text,
                None,
                parent.0 - left,
                parent.1 - top,
                viewport,
            )
        })?;
        self.visual_cache.borrow_mut().insert(
            key,
            CachedVisual {
                left: left as i32,
                top: top as i32,
                pixmap: Arc::new(layer.into_pixmap()),
            },
        );
        Ok(Some((left as i32, top as i32)))
    }

    /// 原样画（不管姿态）：不透明度小于 1 时先画到离屏图层。
    #[allow(clippy::too_many_arguments)]
    fn paint_body(
        &self,
        root: NodeId,
        canvas: &mut Canvas,
        text: &mut TextPainter,
        mut shadows: Option<&mut ShadowCache>,
        x: f32,
        y: f32,
        viewport: Viewport,
    ) -> Result<(), RenderError> {
        let opacity = self.tree.get_node_context(root).map_or(1.0, |node| {
            node.placed.map_or(node.opacity, |placed| placed.opacity)
        });
        if opacity >= 1.0 {
            return self.paint_subtree(root, canvas, text, shadows, x, y, viewport);
        }
        if opacity <= 0.0 {
            return Ok(());
        }
        // 图层只开子树画出来的那一块（半透明的多是禁用的小控件，开整张画布每帧要多花好几毫秒）；
        // 子树里有动画中的节点时，它们的位置是整张画布的坐标，退回整张
        if !self.moving(root) {
            let extent = self.subtree_extent(root, x, y)?;
            let left = extent.left.floor().max(0.0);
            let top = extent.top.floor().max(0.0);
            let right = extent.right.ceil().min(canvas.width() as f32);
            let bottom = extent.bottom.ceil().min(canvas.height() as f32);
            if right <= left || bottom <= top {
                // 分段模式下照样走一遍取号：探测用 1×1 画布，这里跳过会让后面的节点与分段时编号错开
                if self.split.borrow().is_some() {
                    let mut probe = Canvas::new(1, 1)?;
                    let probe_view = Viewport::full(&probe);
                    self.paint_subtree(root, &mut probe, text, None, x, y, probe_view)?;
                }
                return Ok(());
            }
            let mut layer = Canvas::new((right - left) as u32, (bottom - top) as u32)?;
            let sub_viewport = Viewport::full(&layer);
            self.paint_subtree(
                root,
                &mut layer,
                text,
                shadows.as_deref_mut(),
                x - left,
                y - top,
                sub_viewport,
            )?;
            canvas.draw_layer_at(left as i32, top as i32, &layer.into_pixmap(), opacity);
            return Ok(());
        }
        let mut layer = Canvas::new(canvas.width(), canvas.height())?;
        self.paint_subtree(root, &mut layer, text, shadows, x, y, viewport)?;
        canvas.draw_layer(&layer.into_pixmap(), opacity);
        Ok(())
    }

    /// 子树里有过渡中或带姿态的节点。
    fn moving(&self, node: NodeId) -> bool {
        let own = self
            .tree
            .get_node_context(node)
            .is_some_and(|context| context.placed.is_some() || context.pose.is_some());
        own || self
            .tree
            .children(node)
            .is_ok_and(|children| children.into_iter().any(|child| self.moving(child)))
    }

    #[allow(clippy::too_many_arguments)]
    fn paint_subtree(
        &self,
        root: NodeId,
        canvas: &mut Canvas,
        text: &mut TextPainter,
        mut shadows: Option<&mut ShadowCache>,
        x: f32,
        y: f32,
        viewport: Viewport,
    ) -> Result<(), RenderError> {
        let layout = self.tree.layout(root)?;
        let placed = self
            .tree
            .get_node_context(root)
            .and_then(|node| node.placed);
        // 动画中的节点按插值后的位置画，子树跟着走
        let rect = match placed {
            Some(placed) => (
                placed.x - viewport.offset.0 as f32,
                placed.y - viewport.offset.1 as f32,
                placed.width,
                placed.height,
            ),
            None => (
                x + layout.location.x,
                y + layout.location.y,
                layout.size.width,
                layout.size.height,
            ),
        };
        let full_rect = (
            rect.0 + viewport.offset.0 as f32,
            rect.1 + viewport.offset.1 as f32,
            rect.2,
            rect.3,
        );
        let (x, y) = (rect.0, rect.1);
        let own = self.take_order();
        if let Some(SceneNode {
            visual, effects, ..
        }) = self.tree.get_node_context(root).filter(|_| own)
        {
            let recolored = placed
                .and_then(|placed| placed.color)
                .map(|color| visual.recolored(color));
            let visual = recolored.as_ref().unwrap_or(visual);
            let children = self.tree.children(root)?;
            // 滚出裁剪区或脏矩形外的节点连同投影整个不画：省下文字整形与栅格；子节点照样逐个判断
            let reach = self.reach(root).unwrap_or(0.0);
            let shown = canvas.visible(
                rect.0 - reach,
                rect.1 - reach,
                rect.2 + reach * 2.0,
                rect.3 + reach * 2.0,
            );
            let drop_skip = opaque_interior(visual, rect);
            for kind in [EffectKind::DropShadow, EffectKind::InnerShadow]
                .into_iter()
                .filter(|_| shown)
            {
                if kind == EffectKind::InnerShadow {
                    self.draw_own(canvas, text, root, visual, rect, full_rect, viewport)?;
                }
                let skip = (kind == EffectKind::DropShadow)
                    .then_some(drop_skip)
                    .flatten();
                for (index, effect) in effects.iter().enumerate() {
                    if effect.kind != kind {
                        continue;
                    }
                    let key = CacheKey::with_size(
                        root,
                        Slot::Effect(index),
                        full_rect,
                        viewport.full_size,
                    );
                    let cached = self.effect_cache.borrow().get(&key).cloned();
                    let mask = match cached {
                        Some(mask) => mask,
                        None => {
                            // 自己不画东西的容器（译文、拼音行）拿子节点当形状
                            let mut shape = |layer: &mut Canvas, (x, y, width, height), spread| {
                                match visual {
                                    Visual::Group => self.unsplit(|| {
                                        for &child in &children {
                                            self.paint(child, layer, text, x, y)?;
                                        }
                                        Ok::<(), RenderError>(())
                                    })?,
                                    _ => draw_shape(
                                        layer,
                                        text,
                                        visual,
                                        (x, y, width, height),
                                        spread,
                                    ),
                                }
                                Ok(())
                            };
                            let mask = effect_mask(
                                viewport.full_size,
                                full_rect,
                                effect,
                                visual,
                                &mut shape,
                                shadows.as_deref_mut(),
                            )?;
                            self.effect_cache.borrow_mut().insert(key, mask.clone());
                            mask
                        }
                    };
                    if let Some(mask) = mask {
                        canvas.blend_mask_sliced(
                            mask.left - viewport.offset.0,
                            mask.top - viewport.offset.1,
                            (mask.mask_width, mask.mask_height),
                            (mask.split_x, mask.repeat_x, mask.split_y, mask.repeat_y),
                            &mask.alpha,
                            effect.color,
                            skip,
                        );
                    }
                }
            }
        }
        let clip = self.tree.get_node_context(root).and_then(|node| node.clip);
        if let Some(radius) = clip {
            canvas.push_clip(rect.0, rect.1, rect.2, rect.3, radius);
        }
        for child in self.tree.children(root)? {
            self.paint_in(child, canvas, text, shadows.as_deref_mut(), x, y, viewport)?;
        }
        if clip.is_some() {
            canvas.pop_clip();
        }
        Ok(())
    }

    /// 画节点自己的画面。图片填充的框先画进一块离屏图、按键缓存，动画帧里没动就直接贴回。
    #[allow(clippy::too_many_arguments)]
    fn draw_own(
        &self,
        canvas: &mut Canvas,
        text: &mut TextPainter,
        node: NodeId,
        visual: &Visual,
        rect: (f32, f32, f32, f32),
        full_rect: (f32, f32, f32, f32),
        viewport: Viewport,
    ) -> Result<(), RenderError> {
        let is_image = matches!(visual, Visual::Box(paint)
            if matches!(paint.fill, Some(Fill::Image { .. } | Fill::Svg { .. })));
        if !is_image {
            draw_visual(canvas, text, visual, rect);
            return Ok(());
        }
        let key = CacheKey::with_size(node, Slot::Visual, full_rect, viewport.full_size);
        if !self.visual_cache.borrow().contains_key(&key) {
            let memo_key = ImageKey::of(visual, full_rect, viewport.full_size);
            let remembered = memo_key
                .as_ref()
                .and_then(|memo_key| self.memo.borrow_mut().get(memo_key));
            let image = match remembered {
                Some(image) => image,
                None => {
                    let (x, y, width, height) = full_rect;
                    let (left, top) = (x.floor(), y.floor());
                    let size = (
                        ((x + width).ceil() - left).max(1.0) as u32,
                        ((y + height).ceil() - top).max(1.0) as u32,
                    );
                    let mut layer = Canvas::new(size.0, size.1)?;
                    let interim = svg_image::interim_draws();
                    draw_visual(&mut layer, text, visual, (x - left, y - top, width, height));
                    let image = MemoImage {
                        left: left as i32,
                        top: top as i32,
                        pixmap: Arc::new(layer.into_pixmap()),
                    };
                    // 先拿别的尺寸顶着画的不跨场景留：准确的画好后下一棵树要重新画
                    if let Some(memo_key) = memo_key
                        && svg_image::interim_draws() == interim
                    {
                        self.memo.borrow_mut().put(memo_key, image.clone());
                    }
                    image
                }
            };
            self.visual_cache.borrow_mut().insert(
                key,
                CachedVisual {
                    left: image.left,
                    top: image.top,
                    pixmap: image.pixmap,
                },
            );
        }
        if let Some(cached) = self.visual_cache.borrow().get(&key) {
            canvas.composite(
                cached.left - viewport.offset.0,
                cached.top - viewport.offset.1,
                &cached.pixmap,
            );
        }
        Ok(())
    }
}
