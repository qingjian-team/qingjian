//! 移动端共享自绘浮层：剪贴板图片低内存解码缓存、全屏图片预览、顶部提示条、OTP 验证码胶囊与同步霓虹灯。

pub(crate) mod accessibility;
pub(crate) mod image_cache;
pub(crate) mod image_preview;
pub(crate) mod neon;
pub(crate) mod notice;

pub use image_cache::ImageCache;
pub use image_preview::{
    ImagePreviewSnapshot, ImagePreviewState, PreviewButton, draw_image_preview,
    hit_test_image_preview,
};
pub use neon::{NeonEdgeSnapshot, NeonEdgeState, draw_neon_edge};
pub use notice::{
    NoticeSnapshot, NoticeState, OtpChipSnapshot, OtpChipState, OtpPart, draw_notice,
    draw_otp_chip, hit_test_notice, hit_test_otp_chip,
};

#[derive(Debug, Default)]
pub struct OverlayState {
    pub image_preview: Option<ImagePreviewState>,
    pub notice: Option<NoticeState>,
    pub otp: Option<OtpChipState>,
    pub neon: NeonEdgeState,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct OverlaySnapshot {
    pub image_preview: Option<ImagePreviewSnapshot>,
    pub notice: Option<NoticeSnapshot>,
    pub otp: Option<OtpChipSnapshot>,
    pub neon: Option<NeonEdgeSnapshot>,
}

use bamboo_slip::{Canvas, TextPainter};

use crate::layout::KeyboardLayout;
use crate::theme::MobilePalette;

impl OverlayState {
    pub fn snapshot(&self) -> OverlaySnapshot {
        OverlaySnapshot {
            image_preview: self.image_preview.as_ref().map(ImagePreviewState::snapshot),
            notice: self.notice.as_ref().map(NoticeState::snapshot),
            otp: self.otp.as_ref().map(OtpChipState::snapshot),
            neon: self.neon.snapshot(),
        }
    }
}

/// 绘制候选条上的轻量浮层（提示条优先于验证码胶囊）。
pub fn draw_strip_overlays(
    canvas: &mut Canvas,
    painter: &mut TextPainter,
    layout: &KeyboardLayout,
    palette: &MobilePalette,
    overlays: &OverlayState,
) {
    if let Some(notice) = &overlays.notice {
        draw_notice(canvas, painter, layout, palette, notice);
    } else if let Some(otp) = &overlays.otp {
        draw_otp_chip(canvas, painter, layout, palette, otp);
    }
}

/// 绘制全画布浮层（图片预览、盖在预览或面板之上的提示条，以及最顶层同步霓虹灯）。
pub fn draw_top_overlays(
    canvas: &mut Canvas,
    painter: &mut TextPainter,
    image_cache: &mut ImageCache,
    layout: &KeyboardLayout,
    palette: &MobilePalette,
    overlays: &OverlayState,
    draw_strip_notice_when_no_preview: bool,
) {
    if let Some(preview) = &overlays.image_preview {
        draw_image_preview(canvas, painter, image_cache, layout, palette, preview);
        if let Some(notice) = &overlays.notice {
            draw_notice(canvas, painter, layout, palette, notice);
        }
    } else if draw_strip_notice_when_no_preview && let Some(notice) = &overlays.notice {
        draw_notice(canvas, painter, layout, palette, notice);
    }
    if overlays.neon.is_active() {
        draw_neon_edge(canvas, layout, &overlays.neon);
    }
}

impl OverlaySnapshot {
    pub fn strip_differs(&self, other: &Self) -> bool {
        self.notice != other.notice || self.otp != other.otp
    }

    pub fn full_frame_differs(&self, other: &Self) -> bool {
        self.image_preview != other.image_preview
            || self.neon != other.neon
            || self.neon.is_some()
            || other.neon.is_some()
    }
}
