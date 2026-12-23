//! 自绘浮层导出给 TalkBack / VoiceOver 的无障碍节点。

use bamboo_slip::TextPainter;

use crate::accessibility::{AccessibilityNode, AccessibilityRole};
use crate::layout::KeyboardLayout;
use crate::overlays::OverlayState;
use crate::overlays::image_preview::{preview_button_rects, preview_button_title};
use crate::overlays::notice::{notice_rect, otp_chip_geometry};
use crate::theme::MobilePalette;

/// 浮层节点 id 的起点，与键区、面板的编号错开。
const FIRST_ID: u32 = 9000;

/// 把浮层并进键盘已有的节点：预览盖住整个键盘，提示条盖住候选条，盖住的节点不再朗读。
/// `panel_open` 时胶囊不显示。
pub(crate) fn merge_overlay_nodes(
    nodes: Vec<AccessibilityNode>,
    layout: &KeyboardLayout,
    painter: &mut TextPainter,
    palette: &MobilePalette,
    overlays: &OverlayState,
    panel_open: bool,
) -> Vec<AccessibilityNode> {
    let mut out: Vec<AccessibilityNode> = Vec::new();
    let mut push = |label: String, rect: (f32, f32, f32, f32)| {
        out.push(AccessibilityNode {
            id: FIRST_ID + out.len() as u32,
            label,
            role: AccessibilityRole::Button,
            x: rect.0,
            y: rect.1,
            width: rect.2,
            height: rect.3,
            active: false,
        });
    };
    if let Some(notice) = &overlays.notice {
        push(notice.message.clone(), notice_rect(layout, notice));
    } else if let Some(otp) = overlays.otp.as_ref().filter(|_| !panel_open) {
        let (x, y, w, h, close_x) = otp_chip_geometry(layout, painter, palette, &otp.code);
        push(format!("填入验证码 {}", otp.code), (x, y, close_x - x, h));
        push("关闭验证码".to_owned(), (close_x, y, x + w - close_x, h));
    }
    if overlays.image_preview.is_some() {
        for (button, rect) in preview_button_rects(layout) {
            push(preview_button_title(button).to_owned(), rect);
        }
        return out;
    }
    let covered = overlays
        .notice
        .as_ref()
        .map(|notice| notice_rect(layout, notice));
    out.extend(nodes.into_iter().filter(|node| {
        covered.is_none_or(|(x, y, w, h)| {
            let (cx, cy) = (node.x + node.width * 0.5, node.y + node.height * 0.5);
            cx < x || cx > x + w || cy < y || cy > y + h
        })
    }));
    out
}
