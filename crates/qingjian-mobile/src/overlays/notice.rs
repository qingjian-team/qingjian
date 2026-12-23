//! 顶部轻提示条（Notice）与剪贴板验证码胶囊（OTP Chip），均渲染在候选条/工具栏区域内。

use bamboo_slip::{Canvas, FontWeight, TextPainter};

use crate::layout::KeyboardLayout;
use crate::panel::chrome::text_style;
use crate::panel::expand_button_rect;
use crate::theme::MobilePalette;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NoticeState {
    pub message: String,
    pub action_id: String,
    pub expires_at_ms: u64,

    /// 按在提示条上的手指 id。
    pub pressed: Option<u64>,

    /// 右侧的展开候选键露在外面、照常能点（显示提示时候选条上有候选）。
    pub keeps_expand: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NoticeSnapshot {
    pub message: String,
    pub actionable: bool,
    pub pressed: bool,
}

impl NoticeState {
    pub fn snapshot(&self) -> NoticeSnapshot {
        NoticeSnapshot {
            message: self.message.clone(),
            actionable: !self.action_id.is_empty(),
            pressed: self.pressed.is_some(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OtpPart {
    Fill,
    Close,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OtpChipState {
    pub code: String,
    pub expires_at_ms: u64,

    /// 按在胶囊上的手指 id 与按下的部位。
    pub pressed: Option<(u64, OtpPart)>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OtpChipSnapshot {
    pub code: String,
    pub pressed: Option<OtpPart>,
}

impl OtpChipState {
    pub fn snapshot(&self) -> OtpChipSnapshot {
        OtpChipSnapshot {
            code: self.code.clone(),
            pressed: self.pressed.map(|(_, part)| part),
        }
    }
}

/// 顶部提示条矩形：盖住候选条或工具栏，有候选时让出展开键。
pub fn notice_rect(layout: &KeyboardLayout, notice: &NoticeState) -> (f32, f32, f32, f32) {
    let width = if notice.keeps_expand {
        expand_button_rect(layout).0
    } else {
        layout.width_px as f32
    };
    (0.0, layout.strip_top_px(), width, layout.strip_height_px)
}

/// 命中测试：点是否落在顶部提示条区域内。
pub fn hit_test_notice(layout: &KeyboardLayout, notice: &NoticeState, x: f32, y: f32) -> bool {
    let (rx, ry, rw, rh) = notice_rect(layout, notice);
    x >= rx && x <= rx + rw && y >= ry && y <= ry + rh
}

/// 计算验证码胶囊的整体矩形与关闭区左边界。
pub fn otp_chip_geometry(
    layout: &KeyboardLayout,
    painter: &mut TextPainter,
    palette: &MobilePalette,
    code: &str,
) -> (f32, f32, f32, f32, f32) {
    let scale = layout.scale;
    let w = layout.width_px as f32;
    let strip_top = layout.strip_top_px();
    let strip_h = layout.strip_height_px;
    let label = format!("验证码 {code}");
    let style = text_style(
        13.5,
        scale,
        FontWeight(600),
        palette.on_brand,
        palette.text_gamma,
    );
    let sz = painter.measure(&label, &style);
    let close_w = 28.0 * scale;
    let chip_h = (30.0 * scale).min((strip_h - 6.0 * scale).max(20.0 * scale));
    let btn_w = (sz.width + 20.0 * scale).max(92.0 * scale);
    let chip_w = (btn_w + close_w + 4.0 * scale).min((w - 24.0 * scale).max(80.0 * scale));
    let x = (w - chip_w) * 0.5;
    let y = strip_top + (strip_h - chip_h) * 0.5;
    let close_x = x + chip_w - close_w;
    (x, y, chip_w, chip_h, close_x)
}

/// 命中测试验证码胶囊：区分主体一键填入与右侧关闭按钮。
pub fn hit_test_otp_chip(
    layout: &KeyboardLayout,
    painter: &mut TextPainter,
    palette: &MobilePalette,
    code: &str,
    x: f32,
    y: f32,
) -> Option<OtpPart> {
    let (cx, cy, cw, ch, close_x) = otp_chip_geometry(layout, painter, palette, code);
    let pad = 4.0 * layout.scale;
    if x < cx - pad || x > cx + cw + pad || y < cy - pad || y > cy + ch + pad {
        return None;
    }
    if x >= close_x {
        Some(OtpPart::Close)
    } else {
        Some(OtpPart::Fill)
    }
}

/// 绘制顶部轻提示条（Notice），覆盖候选条/工具栏，按主题配色适配深浅色。
pub fn draw_notice(
    canvas: &mut Canvas,
    painter: &mut TextPainter,
    layout: &KeyboardLayout,
    palette: &MobilePalette,
    notice: &NoticeState,
) {
    let scale = layout.scale;
    let (x, y, w, h) = notice_rect(layout, notice);
    let bg = if notice.pressed.is_some() {
        palette.pressed
    } else {
        palette.strip_bg
    };
    canvas.fill_rect(x, y, w, h, bg);
    let div_h = (0.7 * scale).max(1.0);
    canvas.fill_rect(x, y + h - div_h, w, div_h, palette.faint);

    let pad_x = 12.0 * scale;
    let max_text_w = (w - pad_x * 2.0).max(20.0 * scale);
    let display = if notice.action_id.is_empty() {
        notice.message.clone()
    } else {
        format!("{} ›", notice.message)
    };
    let style = text_style(
        13.5,
        scale,
        FontWeight(500),
        palette.brand,
        palette.text_gamma,
    );
    let clipped = clip_notice_text(painter, &display, &style, max_text_w);
    let sz = painter.measure(&clipped, &style);
    let tx = x + ((w - sz.width) * 0.5).max(pad_x);
    let ty = y + (h - sz.height) * 0.5;
    painter.draw(canvas, &clipped, &style, tx, ty);
}

/// 绘制验证码一键填入胶囊（居中叠在工具栏上方）。
pub fn draw_otp_chip(
    canvas: &mut Canvas,
    painter: &mut TextPainter,
    layout: &KeyboardLayout,
    palette: &MobilePalette,
    otp: &OtpChipState,
) {
    let scale = layout.scale;
    let (cx, cy, cw, ch, close_x) = otp_chip_geometry(layout, painter, palette, &otp.code);
    let radius = ch * 0.5;

    // 柔和阴影 + 品牌色胶囊
    canvas.fill_round_rect(cx, cy + 1.5 * scale, cw, ch, radius, palette.shadow);
    canvas.fill_round_rect(cx, cy, cw, ch, radius, palette.brand);
    if otp.pressed.is_some() {
        canvas.fill_round_rect(
            cx,
            cy,
            cw,
            ch,
            radius,
            bamboo_slip::Color::rgba(0, 0, 0, 32),
        );
    }

    let label = format!("验证码 {}", otp.code);
    let style = text_style(
        13.5,
        scale,
        FontWeight(600),
        palette.on_brand,
        palette.text_gamma,
    );
    let fill_w = (close_x - cx - 6.0 * scale).max(20.0 * scale);
    let clipped = clip_notice_text(painter, &label, &style, fill_w);
    let sz = painter.measure(&clipped, &style);
    painter.draw(
        canvas,
        &clipped,
        &style,
        cx + 6.0 * scale + (fill_w - sz.width) * 0.5,
        cy + (ch - sz.height) * 0.5,
    );

    let close_color = bamboo_slip::Color::rgba(
        palette.on_brand.r,
        palette.on_brand.g,
        palette.on_brand.b,
        210,
    );
    let close_style = text_style(
        15.5,
        scale,
        FontWeight(500),
        close_color,
        palette.text_gamma,
    );
    let xsz = painter.measure("×", &close_style);
    let close_w = (cx + cw - close_x).max(1.0);
    painter.draw(
        canvas,
        "×",
        &close_style,
        close_x + (close_w - xsz.width) * 0.5,
        cy + (ch - xsz.height) * 0.5,
    );
}

fn clip_notice_text(
    painter: &mut TextPainter,
    text: &str,
    style: &bamboo_slip::TextStyle,
    max_w: f32,
) -> String {
    if painter.measure(text, style).width <= max_w {
        return text.to_owned();
    }
    let mut out = String::new();
    for ch in text.chars() {
        let mut next = out.clone();
        next.push(ch);
        next.push('…');
        if painter.measure(&next, style).width > max_w {
            break;
        }
        out.push(ch);
    }
    out.push('…');
    out
}
