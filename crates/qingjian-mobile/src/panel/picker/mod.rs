//! 键盘选择面板：可选布局与语言的宫格，绘制与命中。

pub(in crate::panel) mod choice;
pub(in crate::panel) mod target;

use crate::layout::{KeyboardLayout, KeyboardMode};
use crate::panel::chrome::{
    content_card_rect, draw_check_badge, draw_content_card, draw_panel_header, fitted_style,
    header_left_rect, header_right_icon_rect, stroke_round_rect, text_style,
};
use crate::panel::hit::PanelHit;
use crate::panel::picker::choice::PickerChoice;
use crate::panel::picker::target::PickerTarget;
use crate::panel::rect::PanelRect;
use crate::session::InputLanguage;
use crate::surface::icons::PanelIcon;
use crate::theme::MobilePalette;
use bamboo_slip::{Canvas, FontWeight, TextPainter};

pub(in crate::panel) const PICKER_CHOICES: [PickerChoice; 9] = [
    PickerChoice {
        target: PickerTarget::Chinese(KeyboardMode::NineKey),
        glyph: "拼",
        keys: "9",
        label: "拼音 9 键",
    },
    PickerChoice {
        target: PickerTarget::Chinese(KeyboardMode::Qwerty),
        glyph: "拼",
        keys: "26",
        label: "拼音 26 键",
    },
    PickerChoice {
        target: PickerTarget::Chinese(KeyboardMode::FourteenKey),
        glyph: "拼",
        keys: "14",
        label: "拼音 14 键",
    },
    PickerChoice {
        target: PickerTarget::Chinese(KeyboardMode::Shuangpin),
        glyph: "双",
        keys: "26",
        label: "双拼",
    },
    PickerChoice {
        target: PickerTarget::Chinese(KeyboardMode::Wubi),
        glyph: "五",
        keys: "86",
        label: "五笔 86 版",
    },
    PickerChoice {
        target: PickerTarget::Chinese(KeyboardMode::Zhuyin),
        glyph: "ㄅ",
        keys: "",
        label: "注音 大千",
    },
    PickerChoice {
        target: PickerTarget::Chinese(KeyboardMode::Stroke),
        glyph: "笔",
        keys: "5",
        label: "笔画",
    },
    PickerChoice {
        target: PickerTarget::English,
        glyph: "EN",
        keys: "26",
        label: "英文 26 键",
    },
    PickerChoice {
        target: PickerTarget::Japanese,
        glyph: "あ",
        keys: "26",
        label: "日语 罗马音",
    },
];

pub(in crate::panel) fn draw_layout_picker(
    canvas: &mut Canvas,
    painter: &mut TextPainter,
    layout: &KeyboardLayout,
    palette: &MobilePalette,
    current_mode: KeyboardMode,
    language: InputLanguage,
) {
    let scale = layout.scale;
    draw_panel_header(
        canvas,
        painter,
        layout,
        palette,
        &["输入方式"],
        0,
        PanelIcon::Back,
        Some(PanelIcon::Settings),
        None,
    );
    let _card = draw_content_card(canvas, layout, palette);

    for (idx, rect) in layout_picker_cell_rects(layout).into_iter().enumerate() {
        let choice = PICKER_CHOICES[idx];
        let chosen = is_picker_selected(choice.target, current_mode, language);
        let color = if chosen { palette.brand } else { palette.text };
        let cx = rect.x + rect.w * 0.5;
        let cy = rect.y + rect.h * 0.5;

        // 44dp × 34dp 描边圆角方框（radius 4dp，strokeWidth 1.7dp）+ 偏左大字 + 右下角键数
        let gcy = cy - 12.0 * scale;
        let bx = cx - 22.0 * scale;
        let by = gcy - 17.0 * scale;
        let bw = 44.0 * scale;
        let bh = 34.0 * scale;
        stroke_round_rect(canvas, bx, by, bw, bh, 4.0 * scale, 1.7 * scale, color);

        let glyph_sp = if choice.glyph.chars().count() > 1 {
            14.0
        } else {
            17.0
        };
        let gstyle = text_style(glyph_sp, scale, FontWeight(600), color, palette.text_gamma);
        let gsz = painter.measure(choice.glyph, &gstyle);
        let gx = if choice.keys.is_empty() {
            cx - gsz.width * 0.5
        } else {
            cx - 5.0 * scale - gsz.width * 0.5
        };
        painter.draw(
            canvas,
            choice.glyph,
            &gstyle,
            gx,
            gcy - 2.0 * scale - gsz.height * 0.5,
        );

        if !choice.keys.is_empty() {
            let kstyle = text_style(10.0, scale, FontWeight::REGULAR, color, palette.text_gamma);
            let ksz = painter.measure(choice.keys, &kstyle);
            painter.draw(
                canvas,
                choice.keys,
                &kstyle,
                bx + bw - 10.0 * scale - ksz.width * 0.5,
                by + bh - 8.0 * scale - ksz.height * 0.5,
            );
        }

        if chosen {
            draw_check_badge(canvas, cx + 22.0 * scale, cy - 29.0 * scale, scale, palette);
        }

        let lstyle = fitted_style(
            painter,
            choice.label,
            13.0,
            (rect.w - 4.0 * scale).max(1.0),
            scale,
            FontWeight::REGULAR,
            if chosen { palette.brand } else { palette.gloss },
            palette.text_gamma,
        );
        let lsz = painter.measure(choice.label, &lstyle);
        painter.draw(
            canvas,
            choice.label,
            &lstyle,
            cx - lsz.width * 0.5,
            cy + 22.0 * scale - lsz.height * 0.5,
        );
    }
}

pub(in crate::panel) fn hit_layout_picker(
    layout: &KeyboardLayout,
    px: f32,
    py: f32,
) -> Option<PanelHit> {
    if header_left_rect(layout).contains(px, py) {
        return Some(PanelHit::Close);
    }
    if header_right_icon_rect(layout).contains(px, py) {
        return Some(PanelHit::OpenSettings);
    }
    for (idx, rect) in layout_picker_cell_rects(layout).into_iter().enumerate() {
        if rect.contains(px, py) {
            return Some(match PICKER_CHOICES[idx].target {
                PickerTarget::Chinese(mode) => PanelHit::PickMode(mode),
                PickerTarget::English => PanelHit::PickEnglish,
                PickerTarget::Japanese => PanelHit::PickJapanese,
            });
        }
    }
    None
}

pub(in crate::panel) fn layout_picker_cell_rects(layout: &KeyboardLayout) -> Vec<PanelRect> {
    let card = content_card_rect(layout);
    let cols = 5usize;
    let cell_w = card.w / cols as f32;
    let cell_h = (90.0 * layout.scale).min(card.h * 0.5);
    let top = card.y + 8.0 * layout.scale;
    (0..PICKER_CHOICES.len())
        .map(|i| PanelRect {
            x: card.x + (i % cols) as f32 * cell_w,
            y: top + (i / cols) as f32 * cell_h,
            w: cell_w,
            h: cell_h,
        })
        .collect()
}

pub(in crate::panel) fn is_picker_selected(
    target: PickerTarget,
    current_mode: KeyboardMode,
    language: InputLanguage,
) -> bool {
    match target {
        PickerTarget::Chinese(mode) => language == InputLanguage::Chinese && mode == current_mode,
        PickerTarget::English => language == InputLanguage::English,
        PickerTarget::Japanese => language == InputLanguage::Japanese,
    }
}
