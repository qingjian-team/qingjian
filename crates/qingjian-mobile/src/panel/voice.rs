//! 全自绘语音输入面板：
//! 底板上一团主题色径向光晕、上方细波形、中间左右两段圆弧靶区（左「撤回输入」、右回车动作）、
//! 中间提示语与话筒圆钮、最底一排收起与回键盘矢量图标。

use bamboo_slip::tiny_skia::{
    Color as SkiaColor, GradientStop, PathBuilder, Point, RadialGradient, SpreadMode, Transform,
};
use bamboo_slip::{Canvas, Color, FontWeight, TextPainter};

use crate::accessibility::{AccessibilityNode, AccessibilityRole};
use crate::layout::KeyboardLayout;
use crate::surface::icons::{PanelIcon, draw_panel_icon, fill_circle};
use crate::theme::MobilePalette;

use super::chrome::text_style;
use super::hit::PanelHit;
use super::rect::PanelRect;

/// 波形竖条数量。
pub const VOICE_WAVE_BARS: usize = 24;

/// 两块弧离正上方的角度范围（度，与安卓 `VoicePanel.PAD_FROM / PAD_TO` 同值）。
const PAD_FROM_DEG: f32 = 4.0;
const PAD_TO_DEG: f32 = 28.0;

/// 按着空格说时手指停在哪块操作区。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum VoiceTarget {
    /// 未停在撤回或动作区（松手即普通结束上屏）。
    #[default]
    None,

    /// 停在左侧「撤回输入」弧区（松手取消）。
    Cancel,

    /// 停在右侧动作弧区（松手上屏并执行发送/搜索等回车动作）。
    Action,
}

struct ArcMetrics {
    cx: f32,
    radius: f32,
    arc_top: f32,
    centre_y: f32,
    thickness: f32,
    button_y: f32,
    row_y: f32,
}

fn arc_metrics(layout: &KeyboardLayout) -> ArcMetrics {
    let w = layout.width_px as f32;
    let h = layout.height_px as f32;
    let radius = w;
    let arc_top = h * 0.5;
    ArcMetrics {
        cx: w * 0.5,
        radius,
        arc_top,
        centre_y: arc_top + radius,
        thickness: h * 0.18,
        button_y: h * 0.8,
        row_y: h - 22.0 * layout.scale,
    }
}

fn pad_center(m: &ArcMetrics, sign: f32) -> (f32, f32) {
    let mid_rad = (sign * (PAD_FROM_DEG + PAD_TO_DEG) * 0.5).to_radians();
    (
        m.cx + m.radius * mid_rad.sin(),
        m.centre_y - m.radius * mid_rad.cos(),
    )
}

fn pad_a11y_rect(m: &ArcMetrics, sign: f32, scale: f32) -> PanelRect {
    let (tx, ty) = pad_center(m, sign);
    let half_w = (m.radius * ((PAD_TO_DEG - PAD_FROM_DEG) * 0.5).to_radians()).max(44.0 * scale);
    let half_h = (m.thickness * 0.5).max(20.0 * scale);
    PanelRect {
        x: tx - half_w,
        y: ty - half_h,
        w: half_w * 2.0,
        h: half_h * 2.0,
    }
}

/// 根据手指坐标判定命中的语音弧形拖选区。
pub fn voice_target_at(layout: &KeyboardLayout, px: f32, py: f32) -> VoiceTarget {
    let m = arc_metrics(layout);
    let scale = layout.scale;
    let dist = (px - m.cx).hypot(py - m.centre_y);
    if dist < m.radius - m.thickness * 0.5 - 24.0 * scale
        || dist > m.radius + m.thickness * 0.5 + 40.0 * scale
    {
        return VoiceTarget::None;
    }
    let angle = (px - m.cx).atan2(m.centre_y - py).to_degrees();
    if (-PAD_TO_DEG - 20.0..=-PAD_FROM_DEG + 2.0).contains(&angle) {
        VoiceTarget::Cancel
    } else if (PAD_FROM_DEG - 2.0..=PAD_TO_DEG + 20.0).contains(&angle) {
        VoiceTarget::Action
    } else {
        VoiceTarget::None
    }
}

/// 绘制全自绘语音输入面板。
#[allow(clippy::too_many_arguments)]
pub fn draw_voice_panel(
    canvas: &mut Canvas,
    painter: &mut TextPainter,
    layout: &KeyboardLayout,
    palette: &MobilePalette,
    holding: bool,
    preparing: bool,
    recognizing: bool,
    target: VoiceTarget,
    action_label: &str,
    levels: &[f32; VOICE_WAVE_BARS],
) {
    let scale = layout.scale;
    let w = layout.width_px as f32;
    let h = layout.height_px as f32;
    let m = arc_metrics(layout);

    // 1) 底板上一团主题色径向光晕（alpha 0x38 → 0x00）
    let mut bg_pb = PathBuilder::new();
    bg_pb.move_to(0.0, 0.0);
    bg_pb.line_to(w, 0.0);
    bg_pb.line_to(w, h);
    bg_pb.line_to(0.0, h);
    bg_pb.close();
    if let (Some(bg_path), Some(shader)) = (
        bg_pb.finish(),
        RadialGradient::new(
            Point::from_xy(w * 0.5, h * 0.55),
            0.0,
            Point::from_xy(w * 0.5, h * 0.55),
            (w * 0.6).max(1.0),
            vec![
                GradientStop::new(
                    0.0,
                    SkiaColor::from_rgba8(palette.brand.r, palette.brand.g, palette.brand.b, 0x38),
                ),
                GradientStop::new(
                    1.0,
                    SkiaColor::from_rgba8(palette.brand.r, palette.brand.g, palette.brand.b, 0x00),
                ),
            ],
            SpreadMode::Pad,
            Transform::identity(),
        ),
    ) {
        canvas.fill_path_with(&bg_path, shader, None);
    }

    // 2) 上方细波形（y = 0.17 * h，两头淡中间浓，识别中压成圆点）
    let wave_cy = h * 0.17;
    let span = w * 0.42;
    let left = (w - span) * 0.5;
    let step = span / VOICE_WAVE_BARS as f32;
    let bar_w = 3.0 * scale;
    let max_half = 18.0 * scale;
    let mid = (VOICE_WAVE_BARS - 1) as f32 * 0.5;
    for (i, &raw) in levels.iter().enumerate() {
        let edge = 1.0 - (i as f32 - mid).abs() / VOICE_WAVE_BARS as f32;
        let level = if recognizing {
            0.0
        } else {
            raw.clamp(0.0, 1.0)
        };
        let half = bar_w * 0.5 + (max_half - bar_w * 0.5) * level * edge;
        let cx = left + step * (i as f32 + 0.5);
        let alpha = (140.0 + 115.0 * edge).min(255.0) as u8;
        let color = Color::rgba(palette.brand.r, palette.brand.g, palette.brand.b, alpha);
        canvas.fill_round_rect(
            cx - bar_w * 0.5,
            wave_cy - half,
            bar_w,
            half * 2.0,
            bar_w * 0.5,
            color,
        );
    }

    // 3) 中间左右两段粗圆弧靶区（圆头描边粗弧）
    let action_text = if action_label.trim().is_empty() {
        "完成"
    } else {
        action_label
    };
    draw_arc_pad(
        canvas,
        painter,
        &m,
        -1.0,
        target == VoiceTarget::Cancel,
        "撤回输入",
        scale,
        palette,
    );
    draw_arc_pad(
        canvas,
        painter,
        &m,
        1.0,
        target == VoiceTarget::Action,
        action_text,
        scale,
        palette,
    );

    // 4) 中间提示语（13sp，palette.gloss）
    let hint = if recognizing {
        "正在识别…".to_owned()
    } else if preparing {
        "准备中…".to_owned()
    } else if !holding {
        "说完点下面的话筒".to_owned()
    } else {
        match target {
            VoiceTarget::Cancel => "松手撤回".to_owned(),
            VoiceTarget::Action => format!("松手{action_text}"),
            VoiceTarget::None => "松手结束".to_owned(),
        }
    };
    let hint_style = text_style(
        13.0,
        scale,
        FontWeight::REGULAR,
        palette.gloss,
        palette.text_gamma,
    );
    let hsz = painter.measure(&hint, &hint_style);
    let hint_cy = m.arc_top + m.thickness * 0.5 + h * 0.09;
    painter.draw(
        canvas,
        &hint,
        &hint_style,
        (w - hsz.width) * 0.5,
        hint_cy - hsz.height * 0.5,
    );

    // 5) 中央话筒圆钮（白底 + 半透明品牌色 1.5dp 描边 + 点按态 22dp 矢量话筒）
    let btn_r = if holding { 18.0 * scale } else { 24.0 * scale };
    fill_circle(canvas, m.cx, m.button_y, btn_r, palette.key);
    let mut ring = PathBuilder::new();
    add_circle_path(&mut ring, m.cx, m.button_y, btn_r);
    if let Some(path) = ring.finish() {
        let ring_color = Color::rgba(palette.brand.r, palette.brand.g, palette.brand.b, 0x80);
        canvas.stroke_path_round(&path, 1.5 * scale, ring_color);
    }
    if !holding {
        draw_panel_icon(
            canvas,
            PanelIcon::Mic,
            m.cx,
            m.button_y,
            22.0 * scale,
            palette.brand,
        );
    }

    // 6) 最底一排左收起、右回键盘矢量图标
    draw_panel_icon(
        canvas,
        PanelIcon::Hide,
        40.0 * scale,
        m.row_y,
        22.0 * scale,
        palette.gloss,
    );
    draw_panel_icon(
        canvas,
        PanelIcon::Keyboard,
        w - 40.0 * scale,
        m.row_y,
        24.0 * scale,
        palette.gloss,
    );
}

#[allow(clippy::too_many_arguments)]
fn draw_arc_pad(
    canvas: &mut Canvas,
    painter: &mut TextPainter,
    m: &ArcMetrics,
    sign: f32,
    active: bool,
    label: &str,
    scale: f32,
    palette: &MobilePalette,
) {
    let start_deg = if sign < 0.0 {
        -90.0 - PAD_TO_DEG
    } else {
        -90.0 + PAD_FROM_DEG
    };
    let sweep_deg = PAD_TO_DEG - PAD_FROM_DEG;
    let steps = 16usize;
    let mut pb = PathBuilder::new();
    for i in 0..=steps {
        let deg = start_deg + sweep_deg * (i as f32 / steps as f32);
        let rad = deg.to_radians();
        let x = m.cx + m.radius * rad.cos();
        let y = m.centre_y + m.radius * rad.sin();
        if i == 0 {
            pb.move_to(x, y);
        } else {
            pb.line_to(x, y);
        }
    }
    if let Some(path) = pb.finish() {
        let color = if active {
            palette.brand
        } else {
            Color::rgba(
                palette.function_key.r,
                palette.function_key.g,
                palette.function_key.b,
                0xA0,
            )
        };
        canvas.stroke_path_round(&path, m.thickness, color);
    }

    let (tx, ty) = pad_center(m, sign);
    let style = text_style(
        16.0,
        scale,
        if active {
            FontWeight(600)
        } else {
            FontWeight::REGULAR
        },
        if active {
            palette.on_brand
        } else {
            palette.text
        },
        palette.text_gamma,
    );
    let sz = painter.measure(label, &style);
    painter.draw(
        canvas,
        label,
        &style,
        tx - sz.width * 0.5,
        ty - sz.height * 0.5,
    );
}

fn add_circle_path(pb: &mut PathBuilder, cx: f32, cy: f32, r: f32) {
    let k = r * 0.552_284_8;
    pb.move_to(cx + r, cy);
    pb.cubic_to(cx + r, cy + k, cx + k, cy + r, cx, cy + r);
    pb.cubic_to(cx - k, cy + r, cx - r, cy + k, cx - r, cy);
    pb.cubic_to(cx - r, cy - k, cx - k, cy - r, cx, cy - r);
    pb.cubic_to(cx + k, cy - r, cx + r, cy - k, cx + r, cy);
    pb.close();
}

/// 点按进入语音面板时的点击命中测试。
pub fn hit_voice_panel(
    layout: &KeyboardLayout,
    holding: bool,
    recognizing: bool,
    px: f32,
    py: f32,
) -> Option<PanelHit> {
    if holding || recognizing {
        return None;
    }
    let m = arc_metrics(layout);
    let scale = layout.scale;
    let near = 32.0 * scale;
    let w = layout.width_px as f32;
    match voice_target_at(layout, px, py) {
        VoiceTarget::Cancel => return Some(PanelHit::VoiceCancel),
        VoiceTarget::Action => {
            return Some(PanelHit::VoiceFinish {
                act: true,
                hide: false,
            });
        }
        VoiceTarget::None => {}
    }
    if (px - m.cx).hypot(py - m.button_y) < near {
        return Some(PanelHit::VoiceFinish {
            act: false,
            hide: false,
        });
    }
    if py > m.row_y - near && px < 80.0 * scale {
        return Some(PanelHit::VoiceFinish {
            act: false,
            hide: true,
        });
    }
    if py > m.row_y - near && px > w - 80.0 * scale {
        return Some(PanelHit::VoiceFinish {
            act: false,
            hide: false,
        });
    }
    None
}

/// 导出语音面板无障碍节点。
pub fn voice_accessibility_nodes(
    layout: &KeyboardLayout,
    action_label: &str,
) -> Vec<AccessibilityNode> {
    let m = arc_metrics(layout);
    let scale = layout.scale;
    let w = layout.width_px as f32;
    let act_lbl = if action_label.trim().is_empty() {
        "完成"
    } else {
        action_label
    };
    let mic_r = PanelRect {
        x: m.cx - 24.0 * scale,
        y: m.button_y - 24.0 * scale,
        w: 48.0 * scale,
        h: 48.0 * scale,
    };
    let hide_r = PanelRect {
        x: 12.0 * scale,
        y: m.row_y - 20.0 * scale,
        w: 56.0 * scale,
        h: 40.0 * scale,
    };
    let kb_r = PanelRect {
        x: (w - 68.0 * scale).max(0.0),
        y: m.row_y - 20.0 * scale,
        w: 56.0 * scale,
        h: 40.0 * scale,
    };
    [
        ("撤回输入", pad_a11y_rect(&m, -1.0, scale), false),
        (act_lbl, pad_a11y_rect(&m, 1.0, scale), false),
        ("完成说话", mic_r, true),
        ("收起键盘", hide_r, false),
        ("返回键盘", kb_r, false),
    ]
    .into_iter()
    .enumerate()
    .map(|(i, (label, r, active))| AccessibilityNode {
        id: 1600 + i as u32,
        label: label.to_owned(),
        role: AccessibilityRole::Button,
        x: r.x,
        y: r.y,
        width: r.w,
        height: r.h,
        active,
    })
    .collect()
}
