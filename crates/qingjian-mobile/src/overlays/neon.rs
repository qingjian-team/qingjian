//! 剪贴板局域网同步边缘霓虹灯：与桌面端（`apps/clipboard/src/system/neon/mod.rs`）同配色与同节奏，
//! 由 `MobileKeyboard::on_tick` 驱动，空闲零 CPU / 零内存占用。

use std::f32::consts::TAU;

use bamboo_slip::Canvas;
use bamboo_slip::tiny_skia::{
    Color as SkiaColor, GradientStop, LinearGradient, PathBuilder, Point, Rect, SpreadMode,
    Transform,
};

use crate::layout::KeyboardLayout;

const FRAME_MS: u64 = 33;
const MIN_FLOW_MS: u64 = 600;
const CLOSE_MS: f32 = 550.0;
const FAIL_CLOSE_MS: f32 = 900.0;
const STALL_LIMIT_MS: u64 = 20_000;
const THICKNESS_PT: f32 = 14.0;
const SEGMENT_PT: f32 = 24.0;
const SLOW_BYTES: u64 = 1024 * 1024;
const FAST_BYTES: u64 = 10 * 1024 * 1024;

const BLUE: [f32; 3] = [64.0, 140.0, 255.0];
const CYAN: [f32; 3] = [40.0, 220.0, 235.0];
const VIOLET: [f32; 3] = [175.0, 95.0, 255.0];
const GREEN: [f32; 3] = [55.0, 225.0, 120.0];
const RED: [f32; 3] = [255.0, 70.0, 70.0];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum NeonPhase {
    Idle,
    Flowing,
    Closing { success: bool },
}

#[derive(Debug, Clone)]
pub struct NeonEdgeState {
    phase: NeonPhase,
    started_at_ms: u64,
    closing_at_ms: u64,
    heard_at_ms: u64,
    now_ms: u64,
    color: [f32; 3],
    target: [f32; 3],
    pending_success: Option<bool>,
    animated: bool,
    frame_seq: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NeonEdgeSnapshot {
    pub frame_seq: u64,
}

impl Default for NeonEdgeState {
    fn default() -> Self {
        Self {
            phase: NeonPhase::Idle,
            started_at_ms: 0,
            closing_at_ms: 0,
            heard_at_ms: 0,
            now_ms: 0,
            color: BLUE,
            target: BLUE,
            pending_success: None,
            animated: true,
            frame_seq: 0,
        }
    }
}

impl NeonEdgeState {
    pub fn is_active(&self) -> bool {
        self.phase != NeonPhase::Idle
    }

    pub fn snapshot(&self) -> Option<NeonEdgeSnapshot> {
        self.is_active().then_some(NeonEdgeSnapshot {
            frame_seq: self.frame_seq,
        })
    }

    pub fn start(&mut self, now_ms: u64, animated: bool) {
        self.heard_at_ms = now_ms;
        self.now_ms = now_ms;
        self.animated = animated;
        if self.phase == NeonPhase::Flowing {
            return;
        }
        self.phase = NeonPhase::Flowing;
        self.started_at_ms = now_ms;
        self.color = BLUE;
        self.target = BLUE;
        self.pending_success = None;
        self.frame_seq = self.frame_seq.wrapping_add(1);
    }

    pub fn update_speed(&mut self, bytes_per_second: u64, now_ms: u64) {
        self.heard_at_ms = now_ms;
        self.now_ms = now_ms;
        if bytes_per_second > 0 {
            self.target = speed_color(bytes_per_second);
        }
        if self.is_active() {
            self.frame_seq = self.frame_seq.wrapping_add(1);
        }
    }

    pub fn finish(&mut self, success: bool, now_ms: u64, animated: bool) {
        self.now_ms = now_ms;
        self.animated = animated;
        if self.phase == NeonPhase::Idle {
            self.phase = NeonPhase::Flowing;
            self.started_at_ms = now_ms.saturating_sub(MIN_FLOW_MS);
            self.heard_at_ms = now_ms;
            self.color = BLUE;
            self.target = BLUE;
        }
        self.pending_success = Some(success);
        self.advance(now_ms);
    }

    pub fn stop(&mut self) -> bool {
        let was_active = self.is_active();
        self.phase = NeonPhase::Idle;
        self.pending_success = None;
        was_active
    }

    /// 推进一帧动画；若有视觉变化或刚结束返回 `true`。
    pub fn tick(&mut self, now_ms: u64) -> bool {
        if !self.is_active() {
            return false;
        }
        self.advance(now_ms);
        true
    }

    pub fn next_tick_ms(&self) -> Option<u64> {
        self.is_active().then_some(FRAME_MS)
    }

    fn advance(&mut self, now_ms: u64) {
        self.now_ms = now_ms;
        if self.phase == NeonPhase::Flowing
            && self.pending_success.is_none()
            && now_ms.saturating_sub(self.heard_at_ms) > STALL_LIMIT_MS
        {
            self.pending_success = Some(false);
        }
        if self.phase == NeonPhase::Flowing
            && let Some(success) = self.pending_success
            && now_ms.saturating_sub(self.started_at_ms) >= MIN_FLOW_MS
        {
            self.phase = NeonPhase::Closing { success };
            self.closing_at_ms = now_ms;
        }
        match self.phase {
            NeonPhase::Idle => {}
            NeonPhase::Flowing => {
                self.color = mix(self.color, self.target, 0.12);
                self.frame_seq = self.frame_seq.wrapping_add(1);
            }
            NeonPhase::Closing { success } => {
                let dur = if success { CLOSE_MS } else { FAIL_CLOSE_MS };
                let progress = now_ms.saturating_sub(self.closing_at_ms) as f32 / dur;
                if progress >= 1.0 {
                    self.phase = NeonPhase::Idle;
                    self.pending_success = None;
                    return;
                }
                let result = if success { GREEN } else { RED };
                let turn = if success { 3.0 } else { 6.0 };
                self.color = mix(self.color, result, (progress * turn).min(1.0));
                self.frame_seq = self.frame_seq.wrapping_add(1);
            }
        }
    }

    fn render_params(&self) -> Option<([f32; 3], f32, f32)> {
        let strength = match self.phase {
            NeonPhase::Idle => return None,
            NeonPhase::Flowing => {
                (self.now_ms.saturating_sub(self.started_at_ms) as f32 / 200.0).min(1.0)
            }
            NeonPhase::Closing { success } => {
                let dur = if success { CLOSE_MS } else { FAIL_CLOSE_MS };
                let progress =
                    (self.now_ms.saturating_sub(self.closing_at_ms) as f32 / dur).clamp(0.0, 1.0);
                closing_strength(progress, success)
            }
        };
        if strength <= 0.002 {
            return None;
        }
        let time = if self.animated {
            self.now_ms.saturating_sub(self.started_at_ms) as f32 / 1000.0
        } else {
            0.0
        };
        Some((self.color, strength, time))
    }
}

/// 在整帧四条边缘绘制同步霓虹流光（不拦截触摸）。
pub fn draw_neon_edge(canvas: &mut Canvas, layout: &KeyboardLayout, neon: &NeonEdgeState) {
    let Some((color, strength, time)) = neon.render_params() else {
        return;
    };
    let w = layout.width_px as f32;
    let h = layout.height_px as f32;
    if w <= 4.0 || h <= 4.0 {
        return;
    }
    let scale = layout.scale;
    let thick = (THICKNESS_PT * scale).min(w.min(h) * 0.25);
    let seg_px = (SEGMENT_PT * scale).max(8.0);
    let perimeter = 2.0 * (w + h);
    let steps = (((w + h) / seg_px) as usize).max(8);

    for i in 0..steps {
        let x0 = w * i as f32 / steps as f32;
        let x1 = w * (i + 1) as f32 / steps as f32;
        let y0 = h * i as f32 / steps as f32;
        let y1 = h * (i + 1) as f32 / steps as f32;

        draw_segment(
            canvas,
            x0,
            0.0,
            (x1 - x0 + 0.5).max(1.0),
            thick,
            (0.0, 0.0),
            (0.0, thick),
            color,
            wave(x0 / perimeter, time) * strength,
        );
        draw_segment(
            canvas,
            x0,
            h - thick,
            (x1 - x0 + 0.5).max(1.0),
            thick,
            (0.0, h),
            (0.0, h - thick),
            color,
            wave((w + h + w - x0) / perimeter, time) * strength,
        );
        draw_segment(
            canvas,
            0.0,
            y0,
            thick,
            (y1 - y0 + 0.5).max(1.0),
            (0.0, 0.0),
            (thick, 0.0),
            color,
            wave((2.0 * w + h + h - y0) / perimeter, time) * strength,
        );
        draw_segment(
            canvas,
            w - thick,
            y0,
            thick,
            (y1 - y0 + 0.5).max(1.0),
            (w, 0.0),
            (w - thick, 0.0),
            color,
            wave((w + y0) / perimeter, time) * strength,
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_segment(
    canvas: &mut Canvas,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    from: (f32, f32),
    to: (f32, f32),
    color: [f32; 3],
    alpha: f32,
) {
    let a = alpha.clamp(0.0, 1.0);
    if a <= 0.002 {
        return;
    }
    let Some(rect) = Rect::from_xywh(x, y, w, h) else {
        return;
    };
    let path = PathBuilder::from_rect(rect);
    let r = (color[0] / 255.0).clamp(0.0, 1.0);
    let g = (color[1] / 255.0).clamp(0.0, 1.0);
    let b = (color[2] / 255.0).clamp(0.0, 1.0);
    let Some(start) = SkiaColor::from_rgba(r, g, b, a) else {
        return;
    };
    let Some(end) = SkiaColor::from_rgba(r, g, b, 0.0) else {
        return;
    };
    let Some(shader) = LinearGradient::new(
        Point::from_xy(from.0, from.1),
        Point::from_xy(to.0, to.1),
        vec![GradientStop::new(0.0, start), GradientStop::new(1.0, end)],
        SpreadMode::Pad,
        Transform::identity(),
    ) else {
        return;
    };
    canvas.fill_path_with(&path, shader, None);
}

fn speed_color(bytes_per_second: u64) -> [f32; 3] {
    if bytes_per_second >= FAST_BYTES {
        VIOLET
    } else if bytes_per_second >= SLOW_BYTES {
        CYAN
    } else {
        BLUE
    }
}

fn mix(from: [f32; 3], to: [f32; 3], amount: f32) -> [f32; 3] {
    let t = amount.clamp(0.0, 1.0);
    std::array::from_fn(|i| from[i] + (to[i] - from[i]) * t)
}

fn wave(phase: f32, time: f32) -> f32 {
    0.62 + 0.38 * ((phase * 3.0 - time * 0.7) * TAU).cos()
}

/// 收起亮度曲线：成功平滑淡出；失败双闪方便色弱用户分辨。
pub(crate) fn closing_strength(progress: f32, success: bool) -> f32 {
    let fade = 1.0 - ((progress - 0.5).max(0.0) * 2.0).powi(2);
    if success {
        return fade;
    }
    let flash = 0.5 - 0.5 * (progress * 2.0 * TAU).cos();
    fade * flash
}
