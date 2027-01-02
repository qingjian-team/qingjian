//! 功能面板：「常用功能」宫格与「键盘设置」就地开关，绘制、命中与无障碍节点。

pub(in crate::panel) mod feature;
pub(in crate::panel) mod grid;
pub(in crate::panel) mod visual;

use crate::accessibility::{AccessibilityNode, AccessibilityRole};
use crate::layout::KeyboardLayout;
use crate::panel::QuickToggles;
use crate::panel::chrome::{
    content_card_rect, draw_check_badge, draw_content_card, draw_panel_header, fitted_style,
    header_left_rect, header_right_icon_rect, header_tab_rects, text_style,
};
use crate::panel::functions::feature::FunctionFeature;
use crate::panel::functions::grid::FunctionGridLayout;
use crate::panel::functions::visual::FeatureVisual;
use crate::panel::hit::PanelHit;
use crate::panel::rect::PanelRect;
use crate::surface::icons::{PanelIcon, draw_panel_icon, fill_circle};
use crate::theme::MobilePalette;
use bamboo_slip::{Canvas, FontWeight, TextPainter};

pub(in crate::panel) const FUNCTION_FEATURES: &[(FunctionFeature, FeatureVisual, &str)] = &[
    (
        FunctionFeature::Emoji,
        FeatureVisual::Icon(PanelIcon::Emoji),
        "表情",
    ),
    (
        FunctionFeature::Symbols,
        FeatureVisual::Icon(PanelIcon::Symbols),
        "符号",
    ),
    (
        FunctionFeature::Keyboards,
        FeatureVisual::Icon(PanelIcon::Keyboard),
        "切换键盘",
    ),
    (
        FunctionFeature::Traditional,
        FeatureVisual::Glyph("繁"),
        "繁体",
    ),
    (
        FunctionFeature::LeftThumb,
        FeatureVisual::Glyph("手"),
        "常用手",
    ),
    (
        FunctionFeature::Resize,
        FeatureVisual::Icon(PanelIcon::Resize),
        "键盘高度",
    ),
    (
        FunctionFeature::Toolbar,
        FeatureVisual::Icon(PanelIcon::Tune),
        "定制工具栏",
    ),
    (
        FunctionFeature::SwitchInputMethod,
        FeatureVisual::Icon(PanelIcon::Globe),
        "切换输入法",
    ),
    (
        FunctionFeature::Settings,
        FeatureVisual::Icon(PanelIcon::Settings),
        "设置",
    ),
    #[cfg(not(target_os = "ios"))]
    (
        FunctionFeature::SplitKeyboard,
        FeatureVisual::Icon(PanelIcon::SplitKeyboard),
        "分离键盘",
    ),
];

pub(in crate::panel) const GAME_KEYBOARD_FEATURE: (FunctionFeature, FeatureVisual, &str) = (
    FunctionFeature::GameKeyboard,
    FeatureVisual::Glyph("游"),
    "游戏键盘",
);

pub(in crate::panel) const QUICK_TOGGLE_SPECS: [(&str, &str, &str); 4] = [
    ("haptic", "按键震动", ""),
    ("key_popup", "按键气泡", "按下字母时在上面放大显示"),
    (
        "fullscreen_adapt",
        "全面屏适配",
        "抬高键盘底部，两个角可以各放一个键",
    ),
    (
        "keep_chinese",
        "换语言时保留中文",
        "开着时总在中文和选的语言之间切",
    ),
];

/// 绘制功能面板（浮起圆角表头 + 16dp 圆角白卡 + 自适应矢量宫格 / 开关列表）。
#[allow(clippy::too_many_arguments)]
pub fn draw_functions_panel(
    canvas: &mut Canvas,
    painter: &mut TextPainter,
    layout: &KeyboardLayout,
    palette: &MobilePalette,
    tab: usize,
    traditional: bool,
    toggles: QuickToggles,
) {
    let scale = layout.scale;
    draw_panel_header(
        canvas,
        painter,
        layout,
        palette,
        &["常用功能", "键盘设置"],
        tab,
        PanelIcon::Back,
        Some(PanelIcon::Settings),
        None,
    );
    let card = draw_content_card(canvas, layout, palette);

    if tab == 0 {
        let extra = toggles.game_keyboard.map(|_| &GAME_KEYBOARD_FEATURE);
        let count = FUNCTION_FEATURES.len() + usize::from(extra.is_some());
        let grid = FunctionGridLayout::new(card, scale, count);
        let vs = grid.visual_scale;
        let icon_size = 30.0 * scale * vs;
        let badge_scale = scale * vs;
        let badge_r = 7.5 * badge_scale;
        for (idx, (feat, visual, label)) in FUNCTION_FEATURES.iter().chain(extra).enumerate() {
            let rect = grid.cell_rect(idx);
            let cx = rect.x + rect.w * 0.5;
            let cy = rect.y + rect.h * 0.5;
            let on = match feat {
                FunctionFeature::Traditional => traditional,
                FunctionFeature::LeftThumb => layout.thumb_side.is_active(),
                FunctionFeature::SplitKeyboard => layout.split_enabled,
                FunctionFeature::GameKeyboard => toggles.game_keyboard == Some(true),
                _ => false,
            };
            let dynamic_glyph = matches!(feat, FunctionFeature::LeftThumb)
                .then(|| layout.thumb_side.feature_glyph());
            let label = if matches!(feat, FunctionFeature::LeftThumb) {
                layout.thumb_side.feature_label()
            } else {
                *label
            };
            let color = if on { palette.brand } else { palette.text };
            let glyph = dynamic_glyph.or(match visual {
                FeatureVisual::Glyph(g) => Some(*g),
                FeatureVisual::Icon(_) => None,
            });
            let icon_y = (cy - 12.0 * scale * vs).max(rect.y + icon_size * 0.5 + 1.0 * scale);
            if let Some(glyph) = glyph {
                let gstyle =
                    text_style(24.0 * vs, scale, FontWeight(600), color, palette.text_gamma);
                let gsz = painter.measure(glyph, &gstyle);
                let glyph_y = (cy - 12.0 * scale * vs).max(rect.y + gsz.height * 0.5 + 1.0 * scale);
                painter.draw(
                    canvas,
                    glyph,
                    &gstyle,
                    cx - gsz.width * 0.5,
                    glyph_y - gsz.height * 0.5,
                );
            } else if let FeatureVisual::Icon(icon) = visual {
                draw_panel_icon(canvas, *icon, cx, icon_y, icon_size, color);
            }
            if on {
                let badge_x = (cx + 18.0 * scale * vs).min(rect.x + rect.w - badge_r - 1.0 * scale);
                let badge_y = (cy - 26.0 * scale * vs).max(rect.y + badge_r + 1.0 * scale);
                draw_check_badge(canvas, badge_x, badge_y, badge_scale, palette);
            }
            let lbl_color = if on { palette.brand } else { palette.gloss };
            let lbl_style = fitted_style(
                painter,
                label,
                13.0 * vs,
                (rect.w - 4.0 * scale).max(1.0),
                scale,
                FontWeight::REGULAR,
                lbl_color,
                palette.text_gamma,
            );
            let lsz = painter.measure(label, &lbl_style);
            let lbl_y =
                (cy + 20.0 * scale * vs).min(rect.y + rect.h - lsz.height * 0.5 - 1.0 * scale);
            painter.draw(
                canvas,
                label,
                &lbl_style,
                cx - lsz.width * 0.5,
                lbl_y - lsz.height * 0.5,
            );
        }
    } else {
        let rows = QUICK_TOGGLE_SPECS.len();
        let row_h = card.h / rows as f32;
        let left = card.x + 20.0 * scale;
        let right = card.x + card.w - 20.0 * scale;
        let switch_cx = card.x + card.w - 44.0 * scale;
        let line_h = (0.7 * scale).max(1.0);

        for (i, &(key, label, note)) in QUICK_TOGGLE_SPECS.iter().enumerate() {
            let top = card.y + i as f32 * row_h;
            let cy = top + row_h * 0.5;
            if i > 0 {
                canvas.fill_rect(left, top, (right - left).max(1.0), line_h, palette.faint);
            }
            let on = match key {
                "haptic" => toggles.haptic,
                "key_popup" => toggles.key_popup,
                "fullscreen_adapt" => toggles.fullscreen_adapt,
                "keep_chinese" => toggles.keep_chinese,
                _ => false,
            };
            let max_text_w = (switch_cx - 30.0 * scale - left).max(1.0);
            let title_style = fitted_style(
                painter,
                label,
                16.0,
                max_text_w,
                scale,
                FontWeight::REGULAR,
                palette.text,
                palette.text_gamma,
            );
            let tsz = painter.measure(label, &title_style);
            if note.is_empty() {
                painter.draw(canvas, label, &title_style, left, cy - tsz.height * 0.5);
            } else {
                let note_style = fitted_style(
                    painter,
                    note,
                    12.0,
                    max_text_w,
                    scale,
                    FontWeight::REGULAR,
                    palette.gloss,
                    palette.text_gamma,
                );
                let nsz = painter.measure(note, &note_style);
                painter.draw(
                    canvas,
                    label,
                    &title_style,
                    left,
                    cy - 10.0 * scale - tsz.height * 0.5,
                );
                painter.draw(
                    canvas,
                    note,
                    &note_style,
                    left,
                    cy + 12.0 * scale - nsz.height * 0.5,
                );
            }

            // 44dp × 26dp 圆角轨道 + 10dp 半径圆球
            canvas.fill_round_rect(
                switch_cx - 22.0 * scale,
                cy - 13.0 * scale,
                44.0 * scale,
                26.0 * scale,
                13.0 * scale,
                if on {
                    palette.brand
                } else {
                    palette.function_key
                },
            );
            let kx = if on {
                switch_cx + 9.0 * scale
            } else {
                switch_cx - 9.0 * scale
            };
            fill_circle(canvas, kx, cy, 10.0 * scale, palette.key);
        }
    }
}

/// 功能面板点击命中测试。
pub fn hit_functions_panel(
    layout: &KeyboardLayout,
    tab: usize,
    show_game_keyboard: bool,
    px: f32,
    py: f32,
) -> Option<PanelHit> {
    if header_left_rect(layout).contains(px, py) {
        return Some(PanelHit::Close);
    }
    if header_right_icon_rect(layout).contains(px, py) {
        return Some(PanelHit::OpenSettings);
    }
    let tabs = header_tab_rects(layout, 2, false);
    if tabs[0].contains(px, py) {
        return Some(PanelHit::SwitchFunctionTab(0));
    }
    if tabs[1].contains(px, py) {
        return Some(PanelHit::SwitchFunctionTab(1));
    }
    let card = content_card_rect(layout);
    if !card.contains(px, py) {
        return None;
    }
    if tab == 0 {
        let count = FUNCTION_FEATURES.len() + usize::from(show_game_keyboard);
        let grid = FunctionGridLayout::new(card, layout.scale, count);
        let idx = grid.hit_index(px, py, count)?;
        if let Some((feat, _, _)) = FUNCTION_FEATURES.get(idx) {
            Some(PanelHit::RunFunction(*feat))
        } else if show_game_keyboard && idx == FUNCTION_FEATURES.len() {
            Some(PanelHit::RunFunction(FunctionFeature::GameKeyboard))
        } else {
            None
        }
    } else {
        let row_h = card.h / QUICK_TOGGLE_SPECS.len() as f32;
        let idx = ((py - card.y) / row_h).floor() as usize;
        QUICK_TOGGLE_SPECS
            .get(idx)
            .map(|(key, _, _)| PanelHit::ToggleQuickSetting(key))
    }
}

/// 导出功能面板无障碍节点。
pub fn functions_accessibility_nodes(
    layout: &KeyboardLayout,
    tab: usize,
    traditional: bool,
    toggles: QuickToggles,
) -> Vec<AccessibilityNode> {
    let mut nodes = Vec::new();
    let mut next_id = 1200_u32;
    let mut push = |label: &str, rect: PanelRect, active: bool| {
        nodes.push(AccessibilityNode {
            id: next_id,
            label: label.to_owned(),
            role: AccessibilityRole::Button,
            x: rect.x,
            y: rect.y,
            width: rect.w,
            height: rect.h,
            active,
        });
        next_id += 1;
    };
    let tabs = header_tab_rects(layout, 2, false);
    push("返回", header_left_rect(layout), false);
    push("常用功能", tabs[0], tab == 0);
    push("键盘设置", tabs[1], tab == 1);
    push("设置", header_right_icon_rect(layout), false);

    let card = content_card_rect(layout);
    if tab == 0 {
        let extra = toggles.game_keyboard.map(|_| &GAME_KEYBOARD_FEATURE);
        let count = FUNCTION_FEATURES.len() + usize::from(extra.is_some());
        let grid = FunctionGridLayout::new(card, layout.scale, count);
        for (idx, (feat, _, label)) in FUNCTION_FEATURES.iter().chain(extra).enumerate() {
            let rect = grid.cell_rect(idx);
            let on = match feat {
                FunctionFeature::Traditional => traditional,
                FunctionFeature::LeftThumb => layout.thumb_side.is_active(),
                FunctionFeature::SplitKeyboard => layout.split_enabled,
                FunctionFeature::GameKeyboard => toggles.game_keyboard == Some(true),
                _ => false,
            };
            let label = if matches!(feat, FunctionFeature::LeftThumb) {
                layout.thumb_side.feature_label()
            } else {
                *label
            };
            push(label, rect, on);
        }
    } else {
        let row_h = card.h / QUICK_TOGGLE_SPECS.len() as f32;
        for (i, &(key, label, _)) in QUICK_TOGGLE_SPECS.iter().enumerate() {
            let rect = PanelRect {
                x: card.x,
                y: card.y + i as f32 * row_h,
                w: card.w,
                h: row_h,
            };
            let on = match key {
                "haptic" => toggles.haptic,
                "key_popup" => toggles.key_popup,
                "fullscreen_adapt" => toggles.fullscreen_adapt,
                "keep_chinese" => toggles.keep_chinese,
                _ => false,
            };
            push(label, rect, on);
        }
    }
    nodes
}
