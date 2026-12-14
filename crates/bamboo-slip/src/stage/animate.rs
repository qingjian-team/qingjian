//! 过渡：新一帧按配对名找上一帧同名节点，位置不同就从旧位置插值过去。使用方按 [`Painted::next_frame`] 定时调 [`Stage::tick_at`]。

use std::time::{Duration, Instant};

use taffy::NodeId;

use super::retained::Retained;
use super::{Painted, Stage};
use crate::animation::{FRAME_INTERVAL, LOOP_INTERVAL, Placement, Transition};
use crate::canvas::Canvas;
use crate::error::RenderError;
use crate::scene::Keyed;

impl Stage {
    /// 跟随系统的「减少动态效果」：开着时过渡直接跳到终点。
    pub fn set_reduce_motion(&mut self, reduce: bool) {
        self.reduce_motion = reduce;
    }

    /// 不播动画：系统减少动态效果，或使用方关了。
    pub(super) fn still(&self) -> bool {
        self.reduce_motion || self.animations_off
    }

    /// 忘掉上一帧（窗口隐藏时调）：下次显示不从旧位置过渡，循环动画从头播。
    pub fn forget(&mut self) {
        self.last = None;
        self.clock = None;
    }

    /// 有过渡或循环动画在播、或后台栅格好了先前顶着的图时，按 `now` 重画一帧（不重建树、不排版）；
    /// 都没有时返回 `None`。后台还没画好时把上一帧原样再给一次，使用方照 `next_frame` 接着来要。
    pub fn tick_at(&mut self, now: Instant) -> Result<Option<Painted>, RenderError> {
        let Some(mut retained) = self.last.take() else {
            return Ok(None);
        };
        let carried = Self::refreshes(&retained);
        let settled = Self::settled(&mut retained);
        if settled.is_none()
            && retained.transitions.is_empty()
            && !self.loops_running(&retained, now)
        {
            let waiting = Self::waiting(&retained);
            self.last = Some(retained);
            return Ok(waiting);
        }
        let refreshes = settled.unwrap_or(carried);
        let rendered = self.paint_tracked(&mut retained, now, refreshes, |stage, retained, now| {
            if let Some(rendered) = stage.paint_partial(retained, now)? {
                return Ok(rendered);
            }
            match stage.paint_transition_patch(retained, now)? {
                Some(rendered) => Ok(rendered),
                None => stage.paint_retained(retained, now),
            }
        });
        self.last = Some(retained);
        rendered.map(Some)
    }

    /// 同 [`Self::tick_at`]，用当前时间。
    pub fn tick(&mut self) -> Result<Option<Painted>, RenderError> {
        self.tick_at(Instant::now())
    }

    /// 与上一帧配对，算出要播的过渡。
    pub(super) fn transitions(
        &self,
        keyed: &[Keyed],
        compat: u64,
        scale: f32,
        now: Instant,
    ) -> Vec<Transition> {
        if self.still() {
            return Vec::new();
        }
        let Some(last) = self
            .last
            .as_ref()
            .filter(|last| last.compat == compat && last.scale == scale)
        else {
            return Vec::new();
        };
        let shown = last.shown(now);
        keyed
            .iter()
            .filter_map(|keyed| {
                let to = keyed.placement;
                let mut from = shown.get(&keyed.key).copied().or_else(|| {
                    keyed.enter.map(|offset| Placement {
                        y: to.y + offset,
                        opacity: 0.0,
                        ..to
                    })
                })?;
                if keyed.fade {
                    (from.x, from.y, from.width, from.height) = (to.x, to.y, to.width, to.height);
                } else {
                    // 参照祖先挪了多少，起点就跟着挪多少：只滑相对它的那段
                    let old = last.anchors.get(&keyed.key).copied().unwrap_or_default();
                    from.x += keyed.anchor.0 - old.0;
                    from.y += keyed.anchor.1 - old.1;
                }
                (from != keyed.placement && !keyed.duration.is_zero()).then(|| Transition {
                    node: keyed.node,
                    key: keyed.key.clone(),
                    from,
                    to: keyed.placement,
                    start: now,
                    duration: keyed.duration,
                    easing: keyed.easing,
                })
            })
            .collect()
    }

    /// 过渡动画的脏矩形局部重画：只重画过渡节点上一帧与这一帧并集盖住的区域，写回上一帧整图。
    /// 只有没有循环动画、且所有过渡节点都独立（见 [`crate::Scene::isolated_transition`]）时走这条路。
    fn paint_transition_patch(
        &mut self,
        retained: &mut Retained,
        now: Instant,
    ) -> Result<Option<Painted>, RenderError> {
        if !can_patch_transitions(retained) {
            retained.transition_frame = None;
            retained.transition_bounds.clear();
            return Ok(None);
        }
        let Some(prev_frame) = retained.transition_frame.take() else {
            return Ok(None);
        };
        let (x, y) = retained.origin;
        let (w, h) = retained.size;
        let mut new_bounds: Vec<(NodeId, (i32, i32, i32, i32))> =
            Vec::with_capacity(retained.transitions.len());
        let mut dirty: Option<(i32, i32, i32, i32)> = None;
        for transition in &retained.transitions {
            let at = if transition.finished(now) {
                transition.to
            } else {
                transition.at(now)
            };
            let reach = retained.scene.reach(transition.node).unwrap_or(0.0);
            let now_box = clamp_bounds(placement_bounds(at, (x, y), reach), (w, h));
            let prev_box = retained
                .transition_bounds
                .iter()
                .find(|(node, _)| *node == transition.node)
                .map(|&(_, rect)| rect);
            if let Some(prev) = prev_box {
                dirty = union_bounds(dirty, Some(prev));
            }
            dirty = union_bounds(dirty, now_box);
            if let Some(rect) = now_box {
                new_bounds.push((transition.node, rect));
            }
        }
        // 脏区域超过整张画布一半时直接整张重画更划算
        let canvas_area = u64::from(w) * u64::from(h);
        if let Some((dx0, dy0, dx1, dy1)) = dirty
            && u64::from((dx1 - dx0) as u32) * u64::from((dy1 - dy0) as u32) * 2 >= canvas_area
        {
            retained.transition_bounds.clear();
            return Ok(None);
        }

        for transition in &retained.transitions {
            let placed = (!transition.finished(now)).then(|| {
                let at = transition.at(now);
                Placement {
                    x: at.x + x,
                    y: at.y + y,
                    ..at
                }
            });
            retained.scene.set_placed(transition.node, placed);
        }
        retained
            .transitions
            .retain(|transition| !transition.finished(now));

        let mut frame = Canvas::from_pixmap(prev_frame);
        if let Some((dx0, dy0, dx1, dy1)) = dirty {
            let mut patch = Canvas::new((dx1 - dx0) as u32, (dy1 - dy0) as u32)?;
            retained.scene.paint_region(
                retained.root,
                &mut patch,
                &mut self.text,
                Some(&mut self.shadows),
                (x, y),
                (dx0, dy0),
                (w, h),
            )?;
            frame.replace(dx0, dy0, &patch.into_pixmap());
        }
        let pixmap = frame.into_pixmap();
        if retained.transitions.is_empty() {
            retained.transition_frame = None;
            retained.transition_bounds.clear();
        } else {
            retained.transition_frame = Some(pixmap.clone());
            retained.transition_bounds = new_bounds;
        }
        Ok(Some(Painted {
            pixmap,
            content_x: x as u32,
            content_y: y as u32,
            content_width: retained.content.0 as u32,
            content_height: retained.content.1 as u32,
            scale: retained.scale,
            next_frame: if !retained.transitions.is_empty() {
                Some(FRAME_INTERVAL)
            } else if self.loops_running(retained, now) {
                Some(LOOP_INTERVAL)
            } else {
                None
            },
        }))
    }

    /// 按 `now` 把过渡中的节点摆到插值位置，画整张；播完的过渡清掉（最后一帧就是布局位置）。
    pub(super) fn paint_retained(
        &mut self,
        retained: &mut Retained,
        now: Instant,
    ) -> Result<Painted, RenderError> {
        let (x, y) = retained.origin;
        retained.partial = None;
        retained.transition_frame = None;
        retained.transition_bounds.clear();
        let mut bounds = Vec::with_capacity(retained.transitions.len());
        for transition in &retained.transitions {
            let placed = (!transition.finished(now)).then(|| {
                let at = transition.at(now);
                Placement {
                    x: at.x + x,
                    y: at.y + y,
                    ..at
                }
            });
            if let Some(placed_at) = placed {
                let reach = retained.scene.reach(transition.node).unwrap_or(0.0);
                if let Some(rect) = clamp_bounds(
                    placement_bounds(
                        Placement {
                            x: placed_at.x - x,
                            y: placed_at.y - y,
                            ..placed_at
                        },
                        (x, y),
                        reach,
                    ),
                    retained.size,
                ) {
                    bounds.push((transition.node, rect));
                }
            }
            retained.scene.set_placed(transition.node, placed);
        }
        retained
            .transitions
            .retain(|transition| !transition.finished(now));
        let elapsed = self
            .clock
            .map_or(Duration::ZERO, |clock| now.saturating_duration_since(clock));
        for (node, keyframes) in &retained.animated {
            // 减少动态效果：停在开头那一帧
            let at = if self.still() {
                Duration::ZERO
            } else {
                elapsed
            };
            retained.scene.set_pose(*node, Some(keyframes.pose(at)));
        }
        let mut canvas = Canvas::new(retained.size.0, retained.size.1)?;
        retained.scene.paint_cached(
            retained.root,
            &mut canvas,
            &mut self.text,
            &mut self.shadows,
            x,
            y,
        )?;
        let pixmap = canvas.into_pixmap();
        if can_patch_transitions(retained) {
            retained.transition_frame = Some(pixmap.clone());
            retained.transition_bounds = bounds;
        }
        Ok(Painted {
            pixmap,
            content_x: x as u32,
            content_y: y as u32,
            content_width: retained.content.0 as u32,
            content_height: retained.content.1 as u32,
            scale: retained.scale,
            next_frame: if !retained.transitions.is_empty() {
                Some(FRAME_INTERVAL)
            } else if self.loops_running(retained, now) {
                Some(LOOP_INTERVAL)
            } else {
                None
            },
        })
    }

    /// 还有循环动画要接着播（减少动态效果时不播）。
    pub(super) fn loops_running(&self, retained: &Retained, now: Instant) -> bool {
        if self.still() {
            return false;
        }
        let elapsed = self
            .clock
            .map_or(Duration::ZERO, |clock| now.saturating_duration_since(clock));
        retained
            .animated
            .iter()
            .any(|(_, keyframes)| !keyframes.finished(elapsed))
    }
}

fn can_patch_transitions(retained: &Retained) -> bool {
    !retained.transitions.is_empty()
        && retained.animated.is_empty()
        && retained
            .transitions
            .iter()
            .all(|transition| retained.scene.isolated_transition(transition.node))
}

/// 过渡节点在画布上的整像素外接矩形（含效果外扩与 2 像素抗锯齿余量）。
fn placement_bounds(at: Placement, origin: (f32, f32), reach: f32) -> (i32, i32, i32, i32) {
    let bx = at.x + origin.0;
    let by = at.y + origin.1;
    (
        (bx - reach).floor() as i32 - 2,
        (by - reach).floor() as i32 - 2,
        (bx + at.width + reach).ceil() as i32 + 2,
        (by + at.height + reach).ceil() as i32 + 2,
    )
}

fn clamp_bounds(
    (x0, y0, x1, y1): (i32, i32, i32, i32),
    (w, h): (u32, u32),
) -> Option<(i32, i32, i32, i32)> {
    let left = x0.max(0);
    let top = y0.max(0);
    let right = x1.min(w as i32);
    let bottom = y1.min(h as i32);
    (right > left && bottom > top).then_some((left, top, right, bottom))
}

fn union_bounds(
    a: Option<(i32, i32, i32, i32)>,
    b: Option<(i32, i32, i32, i32)>,
) -> Option<(i32, i32, i32, i32)> {
    match (a, b) {
        (Some(a), Some(b)) => Some((a.0.min(b.0), a.1.min(b.1), a.2.max(b.2), a.3.max(b.3))),
        (a, b) => a.or(b),
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use taffy::{Dimension, LengthPercentageAuto, Position, Rect, Size, Style};

    use super::*;
    use crate::animation::Easing;
    use crate::color::Color;
    use crate::fonts::FontLibrary;
    use crate::scene::{Effect, EffectKind, Scene, Visual};

    fn make_scene(hl_top: f32, hl_width: f32) -> (Scene, NodeId) {
        let mut scene = Scene::new();
        let hl_style = Style {
            position: Position::Absolute,
            inset: Rect {
                left: LengthPercentageAuto::length(12.0),
                top: LengthPercentageAuto::length(hl_top),
                right: LengthPercentageAuto::auto(),
                bottom: LengthPercentageAuto::auto(),
            },
            size: Size {
                width: Dimension::length(hl_width),
                height: Dimension::length(32.0),
            },
            ..Style::default()
        };
        let hl = scene
            .node(
                hl_style,
                Visual::solid(Color::rgba(148, 190, 82, 127), 6.0),
                &[],
            )
            .unwrap();
        scene.set_transition(
            hl,
            "highlight".to_owned(),
            Duration::from_millis(100),
            Easing::EaseOut,
        );
        let root_style = Style {
            size: Size {
                width: Dimension::length(420.0),
                height: Dimension::length(320.0),
            },
            ..Style::default()
        };
        let root = scene
            .node(
                root_style,
                Visual::solid(Color::rgb(255, 255, 255), 10.0),
                &[hl],
            )
            .unwrap();
        scene.set_effects(
            root,
            vec![Effect {
                kind: EffectKind::DropShadow,
                x: 0.0,
                y: 6.0,
                blur: 12.0,
                spread: 0.0,
                color: Color::rgba(0, 0, 0, 90),
            }],
        );
        (scene, root)
    }

    #[test]
    fn dirty_rect_transition_matches_full_repaint_bit_exact() {
        let Ok(library) = FontLibrary::system("zh-CN") else {
            return;
        };
        let mut stage = Stage::new(library);
        let start = Instant::now();

        let (mut s1, r1) = make_scene(20.0, 200.0);
        let c1 = s1.layout(r1, stage.text()).unwrap();
        stage.present(s1, r1, c1, 1, 2.0, start).unwrap();

        let (mut s2, r2) = make_scene(110.0, 360.0);
        let c2 = s2.layout(r2, stage.text()).unwrap();
        let first = stage.present(s2, r2, c2, 1, 2.0, start).unwrap();
        assert!(first.next_frame.is_some());

        let mid = stage
            .tick_at(start + Duration::from_millis(50))
            .unwrap()
            .unwrap();
        let end = stage
            .tick_at(start + Duration::from_millis(200))
            .unwrap()
            .unwrap();
        assert!(end.next_frame.is_none());

        // 对照：直接整张画终点帧，必须逐像素完全一致
        stage.forget();
        let (mut s_end, r_end) = make_scene(110.0, 360.0);
        let c_end = s_end.layout(r_end, stage.text()).unwrap();
        let direct = stage.present(s_end, r_end, c_end, 1, 2.0, start).unwrap();
        assert_eq!(end.pixmap, direct.pixmap);

        // 中途帧与终点帧不同（确实画了插值位置）
        assert_ne!(mid.pixmap, direct.pixmap);
    }
}
