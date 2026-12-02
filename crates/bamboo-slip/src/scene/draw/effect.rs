//! 画投影与内阴影：把节点的形状画进一张离屏图取 alpha，偏移、模糊、染色后合成。
//! 离屏图只取形状加模糊铺开的那一块，不是整张画布。形状怎么画由调用方给（节点自己的画面，或容器的子节点）。
//! 算好的遮罩交回调用方合成并缓存：动画帧里没动的节点直接贴缓存，不再重画形状、重做模糊。
//!
//! 对内部 alpha 均匀的纯色 / 不透明渐变圆角框，三遍盒式模糊在远离四边与圆角的中间行列完全相同，
//! 缩成保留四边与圆角（各加三倍模糊半径）的小图模糊，合成时按九宫格把中间一行一列拉开，结果与整张模糊只在个别抗锯齿边缘像素上差几级，
//! 且跨帧共享在 [`ShadowCache`] 里，窗口宽高变化时不再重复模糊。

use std::sync::Arc;

use super::shadow_cache::{ShadowCache, ShadowKey};
use crate::canvas::Canvas;
use crate::error::RenderError;
use crate::scene::{BoxPaint, Effect, EffectKind, Fill, Visual};
use crate::shadow;

/// 在离屏图上画形状：盒子在 `rect`（离屏图坐标），按 `spread` 外扩（负数内缩）。
pub(in crate::scene) type DrawShape<'a> =
    dyn FnMut(&mut Canvas, (f32, f32, f32, f32), f32) -> Result<(), RenderError> + 'a;

/// 一个效果算好的遮罩：左上角在画布里的位置、紧凑遮罩宽高、九宫格拉伸参数与 alpha。
#[derive(Debug, Clone)]
pub(in crate::scene) struct EffectMask {
    pub(in crate::scene) left: i32,

    pub(in crate::scene) top: i32,

    /// 紧凑遮罩的宽（像素）。
    pub(in crate::scene) mask_width: u32,

    /// 紧凑遮罩的高（像素）。
    pub(in crate::scene) mask_height: u32,

    /// 水平拉伸的列下标与额外重复次数（0 表示不拉伸）。
    pub(in crate::scene) split_x: u32,

    pub(in crate::scene) repeat_x: u32,

    /// 竖直拉伸的行下标与额外重复次数（0 表示不拉伸）。
    pub(in crate::scene) split_y: u32,

    pub(in crate::scene) repeat_y: u32,

    pub(in crate::scene) alpha: Arc<Vec<u8>>,
}

/// 算一个效果的遮罩；`rect` 是节点盒子（像素，画布坐标），`bounds` 是画布宽高。整块落在画布外时为 `None`。
pub(in crate::scene) fn effect_mask(
    bounds: (u32, u32),
    rect: (f32, f32, f32, f32),
    effect: &Effect,
    visual: &Visual,
    shape: &mut DrawShape,
    cache: Option<&mut ShadowCache>,
) -> Result<Option<EffectMask>, RenderError> {
    let (x, y, width, height) = rect;
    let pad = shadow::reach(effect.blur) + effect.spread.abs();
    let (sx, sy) = match effect.kind {
        EffectKind::DropShadow => (x + effect.x, y + effect.y),
        EffectKind::InnerShadow => (x, y),
    };
    // 离屏区域：形状（投影按偏移挪过）四周加模糊铺开的宽度，夹在画布里
    let left = ((sx - pad).floor() as i32).max(0);
    let top = ((sy - pad).floor() as i32).max(0);
    let right = ((sx + width + pad).ceil() as i32).min(bounds.0 as i32);
    let bottom = ((sy + height + pad).ceil() as i32).min(bounds.1 as i32);
    if right <= left || bottom <= top {
        return Ok(None);
    }
    let (full_w, full_h) = ((right - left) as usize, (bottom - top) as usize);
    let (ox, oy) = (left as f32, top as f32);

    // 内部 alpha 均匀的盒子可以按整数像素缩去平坦中段，再按九宫格拉开，保持左右上下边缘的小数位置不变
    let slice = match visual {
        Visual::Box(paint) => slice_box(paint, rect, (ox, oy), (full_w, full_h), effect),
        _ => None,
    };
    let (split_x, repeat_x, split_y, repeat_y) = slice.unwrap_or((0, 0, 0, 0));
    let w = (full_w - repeat_x) as u32;
    let h = (full_h - repeat_y) as u32;
    let draw_w = width - repeat_x as f32;
    let draw_h = height - repeat_y as f32;
    let shifted = (x + effect.x - ox, y + effect.y - oy, draw_w, draw_h);

    let cache_key = match visual {
        Visual::Box(paint) => box_shadow_key(paint, effect, shifted, (x - ox, y - oy), (w, h)),
        _ => None,
    };
    if let (Some(key), Some(cache)) = (cache_key, cache.as_deref())
        && let Some(alpha) = cache.get(&key)
    {
        return Ok(Some(EffectMask {
            left,
            top,
            mask_width: w,
            mask_height: h,
            split_x: split_x as u32,
            repeat_x: repeat_x as u32,
            split_y: split_y as u32,
            repeat_y: repeat_y as u32,
            alpha,
        }));
    }

    let mask = match effect.kind {
        EffectKind::DropShadow => {
            let mut mask = alpha(shape, shifted, effect.spread, (w, h))?;
            shadow::blur(&mut mask, w as usize, h as usize, effect.blur);
            mask
        }
        EffectKind::InnerShadow => {
            let inside = alpha(shape, (x - ox, y - oy, draw_w, draw_h), 0.0, (w, h))?;
            // 形状外（按偏移挪过、按扩展缩过）为实，模糊后只留形状里的部分
            let mut mask = alpha(shape, shifted, -effect.spread, (w, h))?;
            for value in &mut mask {
                *value = 255 - *value;
            }
            shadow::blur(&mut mask, w as usize, h as usize, effect.blur);
            for (value, inside) in mask.iter_mut().zip(&inside) {
                *value = ((u32::from(*value) * u32::from(*inside) + 127) / 255) as u8;
            }
            mask
        }
    };
    let alpha = Arc::new(mask);
    if let (Some(key), Some(cache)) = (cache_key, cache) {
        cache.insert(key, Arc::clone(&alpha));
    }
    Ok(Some(EffectMask {
        left,
        top,
        mask_width: w,
        mask_height: h,
        split_x: split_x as u32,
        repeat_x: repeat_x as u32,
        split_y: split_y as u32,
        repeat_y: repeat_y as u32,
        alpha,
    }))
}

fn box_shadow_key(
    paint: &BoxPaint,
    effect: &Effect,
    shifted: (f32, f32, f32, f32),
    inside_origin: (f32, f32),
    mask_size: (u32, u32),
) -> Option<ShadowKey> {
    let fill_alpha = match &paint.fill {
        Some(Fill::Solid(color)) => color.a,
        Some(Fill::Linear { stops, .. } | Fill::Radial { stops, .. })
            if !stops.is_empty() && stops.iter().all(|(color, _)| color.a == 255) =>
        {
            255
        }
        _ => return None,
    };
    Some(ShadowKey {
        kind: effect.kind,
        blur: effect.blur.to_bits(),
        spread: effect.spread.to_bits(),
        radius: paint.radius.to_bits(),
        fill_alpha,
        border: paint
            .border
            .map(|(width, color)| (width.to_bits(), color.a)),
        shifted: [
            shifted.0.to_bits(),
            shifted.1.to_bits(),
            shifted.2.to_bits(),
            shifted.3.to_bits(),
        ],
        inside: (effect.kind == EffectKind::InnerShadow)
            .then(|| [inside_origin.0.to_bits(), inside_origin.1.to_bits()]),
        mask_size,
    })
}

/// 节点的填充在盒子内部是否完全不透明（alpha 恒为 255），返回严格位于四边与圆角以内的整数矩形
/// `(left, top, right, bottom)`；画完投影紧接着由 `draw_own` 盖成不透明，投影混合时可跳过这块。
pub(in crate::scene) fn opaque_interior(
    visual: &Visual,
    rect: (f32, f32, f32, f32),
) -> Option<(i32, i32, i32, i32)> {
    let Visual::Box(paint) = visual else {
        return None;
    };
    if !is_opaque_fill(paint) {
        return None;
    }
    let (x, y, width, height) = rect;
    let r = paint.radius.min(width / 2.0).min(height / 2.0).max(0.0);
    // 上下避开圆角高度，左右避开抗锯齿一像素：中间每一整行在左右直边之间都完全不透明
    let left = x.ceil() as i32 + 1;
    let right = (x + width).floor() as i32 - 1;
    let top = (y + r).ceil() as i32 + 1;
    let bottom = (y + height - r).floor() as i32 - 1;
    (right > left && bottom > top).then_some((left, top, right, bottom))
}

fn is_opaque_fill(paint: &BoxPaint) -> bool {
    match &paint.fill {
        Some(Fill::Solid(color)) => color.a == 255,
        Some(Fill::Linear { stops, .. } | Fill::Radial { stops, .. }) => {
            !stops.is_empty() && stops.iter().all(|(color, _)| color.a == 255)
        }
        _ => false,
    }
}

/// 盒子的 alpha 形状内部是否水平 / 竖直平移不变（纯色填充，或所有色标不透明的渐变）。
fn is_uniform_interior_alpha(paint: &BoxPaint) -> bool {
    match &paint.fill {
        Some(Fill::Solid(_)) => true,
        Some(Fill::Linear { stops, .. } | Fill::Radial { stops, .. }) => {
            !stops.is_empty() && stops.iter().all(|(color, _)| color.a == 255)
        }
        _ => false,
    }
}

/// 算九宫格缩减参数 `(split_x, repeat_x, split_y, repeat_y)`；缩不了时返回 `None`。
fn slice_box(
    paint: &BoxPaint,
    rect: (f32, f32, f32, f32),
    origin: (f32, f32),
    full_size: (usize, usize),
    effect: &Effect,
) -> Option<(usize, usize, usize, usize)> {
    if !is_uniform_interior_alpha(paint) {
        return None;
    }
    let (x, y, width, height) = rect;
    let (ox, oy) = origin;
    let border_w = paint.border.map_or(0.0, |(w, _)| w);
    let (bx0, bx1, by0, by1, edge) = match effect.kind {
        EffectKind::DropShadow => {
            let r = if paint.radius > 0.0 {
                (paint.radius + effect.spread).max(0.0)
            } else {
                0.0
            };
            let edge = r.max(border_w).ceil() + 2.0;
            let lx = x + effect.x - ox - effect.spread;
            let ty = y + effect.y - oy - effect.spread;
            let bw = (width + effect.spread * 2.0).max(0.0);
            let bh = (height + effect.spread * 2.0).max(0.0);
            (lx, lx + bw, ty, ty + bh, edge)
        }
        EffectKind::InnerShadow => {
            let r = paint.radius.max(if paint.radius > 0.0 {
                (paint.radius - effect.spread).max(0.0)
            } else {
                0.0
            });
            let edge = r.max(border_w).ceil() + 2.0;
            let lx = (x - ox).max(x + effect.x - ox + effect.spread);
            let rx = (x - ox + width).min(x + effect.x - ox + width - effect.spread);
            let ty = (y - oy).max(y + effect.y - oy + effect.spread);
            let by = (y - oy + height).min(y + effect.y - oy + height - effect.spread);
            (lx, rx, ty, by, edge)
        }
    };
    let blur_support = 3 * shadow::radius(effect.blur);
    let (split_x, repeat_x) = axis_slice(bx0, bx1, edge, blur_support, full_size.0);
    let (split_y, repeat_y) = axis_slice(by0, by1, edge, blur_support, full_size.1);
    (repeat_x > 0 || repeat_y > 0).then_some((split_x, repeat_x, split_y, repeat_y))
}

/// 单轴缩减：左右两端各保留边缘区加三遍模糊的影响半径，中间多余的平坦列合并成 1 列。
fn axis_slice(b0: f32, b1: f32, edge: f32, blur_support: usize, len: usize) -> (usize, usize) {
    if b0 + edge >= b1 - edge {
        return (0, 0);
    }
    let left_zone_end = ((b0 + edge).ceil() as isize).clamp(0, len as isize) as usize;
    let right_zone_start = ((b1 - edge).floor() as isize).clamp(0, len as isize) as usize;
    let left_keep = left_zone_end.saturating_add(blur_support);
    let right_start = right_zone_start.saturating_sub(blur_support);
    let right_keep = len.saturating_sub(right_start);
    if left_keep.saturating_add(right_keep).saturating_add(1) < len {
        let repeat = len - (left_keep + right_keep + 1);
        (left_keep, repeat)
    } else {
        (0, 0)
    }
}

/// 形状画进一张 `size` 大的离屏图，取 alpha。
fn alpha(
    shape: &mut DrawShape,
    rect: (f32, f32, f32, f32),
    spread: f32,
    size: (u32, u32),
) -> Result<Vec<u8>, RenderError> {
    let mut layer = Canvas::new(size.0, size.1)?;
    shape(&mut layer, rect, spread)?;
    Ok(layer
        .into_pixmap()
        .pixels()
        .iter()
        .map(|pixel| pixel.alpha())
        .collect())
}
