//! 分体键盘布局几何、重复键、中缝宽度、滑行去重与底图缓存失效测试。

use std::collections::HashMap;
use std::sync::Arc;

use qingjian_core::{ShuangpinScheme, SwipePoint};

use crate::keyboard::action::build_swipe_keys;
use crate::panel::{ActivePanel, ToolbarTool};
use crate::{
    InputLanguage, KeyAction, KeySlot, KeyboardLayout, KeyboardMode, KeyboardSurface, LayoutSpec,
    MobilePalette, SPLIT_AUTO_MIN_WIDTH_PT, SPLIT_GAP_PERCENT_DEFAULT, SPLIT_GAP_PERCENT_MAX,
    SPLIT_GAP_PERCENT_MIN, SplitConfig, SplitMode,
};

use super::{assert_layout_invariants, letter_slots, narrow_metrics, render_static, wide_metrics};

#[test]
fn split_mode_and_config_rules() {
    assert_eq!(SplitMode::default(), SplitMode::Auto);
    assert_eq!(SplitMode::from_u8(0), SplitMode::Off);
    assert_eq!(SplitMode::from_u8(1), SplitMode::Auto);
    assert_eq!(SplitMode::from_u8(2), SplitMode::Always);
    assert_eq!(SplitMode::from_u8(99), SplitMode::Auto);
    assert_eq!(SplitMode::Off.setting_value(), "OFF");
    assert_eq!(SplitMode::Auto.setting_value(), "AUTO");
    assert_eq!(SplitMode::Always.setting_value(), "ALWAYS");

    assert!(!SplitMode::Off.is_active(SPLIT_AUTO_MIN_WIDTH_PT + 200.0));
    assert!(!SplitMode::Auto.is_active(SPLIT_AUTO_MIN_WIDTH_PT - 0.1));
    assert!(SplitMode::Auto.is_active(SPLIT_AUTO_MIN_WIDTH_PT));
    assert!(SplitMode::Always.is_active(360.0));

    // 宽屏在 Auto / Off 间切，窄屏在 Always / Off 间切
    assert_eq!(SplitMode::Off.quick_toggle(800.0), SplitMode::Auto);
    assert_eq!(SplitMode::Auto.quick_toggle(800.0), SplitMode::Off);
    assert_eq!(SplitMode::Always.quick_toggle(800.0), SplitMode::Off);
    assert_eq!(
        SplitMode::Off.quick_toggle(SPLIT_AUTO_MIN_WIDTH_PT),
        SplitMode::Auto
    );
    assert_eq!(SplitMode::Off.quick_toggle(390.0), SplitMode::Always);
    assert_eq!(SplitMode::Auto.quick_toggle(390.0), SplitMode::Always);
    assert_eq!(SplitMode::Always.quick_toggle(390.0), SplitMode::Off);

    let default_cfg = SplitConfig::default();
    assert_eq!(default_cfg.mode, SplitMode::Auto);
    assert!(default_cfg.duplicate_keys);
    assert_eq!(default_cfg.gap_percent, SPLIT_GAP_PERCENT_DEFAULT);
    assert_eq!(
        SplitConfig {
            gap_percent: 10,
            ..default_cfg
        }
        .clamped_gap_percent(),
        SPLIT_GAP_PERCENT_MIN
    );
    assert_eq!(
        SplitConfig {
            gap_percent: 300,
            ..default_cfg
        }
        .clamped_gap_percent(),
        SPLIT_GAP_PERCENT_MAX
    );

    let suppressed = LayoutSpec {
        split: SplitConfig {
            mode: SplitMode::Always,
            ..default_cfg
        },
        split_suppressed: true,
        ..LayoutSpec::default()
    };
    assert!(!suppressed.is_split_enabled(800.0));
}

#[test]
fn qwerty_split_geometry_duplicate_keys_and_gap_scaling() {
    let spec_auto = LayoutSpec::default();
    let narrow = KeyboardLayout::build(KeyboardMode::Qwerty, narrow_metrics(), &spec_auto);
    assert!(!narrow.split_enabled && !narrow.is_split);

    let wide = KeyboardLayout::build(KeyboardMode::Qwerty, wide_metrics(), &spec_auto);
    assert!(wide.split_enabled && wide.is_split && wide.split_duplicate_keys);
    assert_eq!(wide.split_gap_percent, SPLIT_GAP_PERCENT_DEFAULT);
    assert_layout_invariants(&wide);

    // 重复 G 与 V 各两个，位于左右半区且角标一致；A / L 向内缩进，G / V 内缘与 T / Y 齐平，Z / B 与 S / H 纵向对齐
    let q_slot = letter_slots(&wide, 'q')[0];
    let p_slot = letter_slots(&wide, 'p')[0];
    let a_slot = letter_slots(&wide, 'a')[0];
    let s_slot = letter_slots(&wide, 's')[0];
    let h_slot = letter_slots(&wide, 'h')[0];
    let l_slot = letter_slots(&wide, 'l')[0];
    let t_slot = letter_slots(&wide, 't')[0];
    let y_slot = letter_slots(&wide, 'y')[0];
    let z_slot = letter_slots(&wide, 'z')[0];
    let b_slot = letter_slots(&wide, 'b')[0];
    assert!(a_slot.x > q_slot.x + 1.0);
    assert!(l_slot.x + l_slot.width < p_slot.x + p_slot.width - 1.0);
    assert!((z_slot.x - s_slot.x).abs() < 1.0);
    assert!((b_slot.x - h_slot.x).abs() < 1.0);

    let gs = letter_slots(&wide, 'g');
    let vs = letter_slots(&wide, 'v');
    assert_eq!((gs.len(), vs.len()), (2, 2));
    assert!(((gs[0].x + gs[0].width) - (t_slot.x + t_slot.width)).abs() < 1.0);
    assert!((gs[1].x - y_slot.x).abs() < 1.0);
    assert!(((vs[0].x + vs[0].width) - (t_slot.x + t_slot.width)).abs() < 1.0);
    assert!((vs[1].x - y_slot.x).abs() < 1.0);
    assert!(gs[0].x + gs[0].width < gs[1].x && vs[0].x + vs[0].width < vs[1].x);
    assert_eq!(gs[0].sub_label.as_deref(), Some("%"));
    assert_eq!(gs[1].sub_label.as_deref(), Some("%"));
    assert_eq!(vs[0].sub_label.as_deref(), Some("_"));
    assert_eq!(vs[1].sub_label.as_deref(), Some("_"));

    // 顶排 T 与 Y 之间有中缝，底排空格贯通中缝且与相邻键无重叠
    let gap_default = y_slot.x - (t_slot.x + t_slot.width);
    assert!(
        gap_default > 100.0,
        "800pt 分体应留出明显中缝: {gap_default}"
    );

    let space_idx = wide
        .keys
        .iter()
        .position(|k| matches!(k.action, KeyAction::Space))
        .expect("space key");
    let space = &wide.keys[space_idx];
    assert!(wide.keys[space_idx - 1].x + wide.keys[space_idx - 1].width < space.x);
    assert!(space.x + space.width < wide.keys[space_idx + 1].x);
    assert!(space.x < t_slot.x + t_slot.width && space.x + space.width > y_slot.x);

    // 关闭句号键时空格向右扩宽
    let wide_no_period = KeyboardLayout::build(
        KeyboardMode::Qwerty,
        wide_metrics(),
        &LayoutSpec {
            show_period_key: false,
            ..spec_auto.clone()
        },
    );
    let space_no_period = wide_no_period
        .keys
        .iter()
        .find(|k| matches!(k.action, KeyAction::Space))
        .expect("space key");
    assert!(space_no_period.width > space.width + 20.0);

    // 关闭重复键：G/V 各 1 个，右半区 Y / H / B 内缘齐平，L 外缘留白，B N M 与 H J K 纵向对齐，退格从 L 左缘贴右缘
    let wide_no_dup = KeyboardLayout::build(
        KeyboardMode::Qwerty,
        wide_metrics(),
        &LayoutSpec {
            split: SplitConfig {
                duplicate_keys: false,
                ..SplitConfig::default()
            },
            ..spec_auto
        },
    );
    assert_layout_invariants(&wide_no_dup);
    assert_eq!(letter_slots(&wide_no_dup, 'g').len(), 1);
    assert_eq!(letter_slots(&wide_no_dup, 'v').len(), 1);
    let y_nd = letter_slots(&wide_no_dup, 'y')[0];
    let p_nd = letter_slots(&wide_no_dup, 'p')[0];
    let h_nd = letter_slots(&wide_no_dup, 'h')[0];
    let l_nd = letter_slots(&wide_no_dup, 'l')[0];
    let b_nd = letter_slots(&wide_no_dup, 'b')[0];
    assert!((h_nd.x - y_nd.x).abs() < 1.0);
    assert!((b_nd.x - y_nd.x).abs() < 1.0);
    assert!((b_nd.width - h_nd.width).abs() < 1.0);
    assert!(l_nd.x + l_nd.width < p_nd.x + p_nd.width - 1.0);
    let bs_nd = wide_no_dup
        .keys
        .iter()
        .find(|k| matches!(k.action, KeyAction::Backspace))
        .expect("backspace");
    assert!((bs_nd.x - l_nd.x).abs() < 1.0);
    assert!(((bs_nd.x + bs_nd.width) - (p_nd.x + p_nd.width)).abs() < 1.0);

    // 默认宽度位于滑杆中点，占最窄到最宽可调区间的 20%。
    let gap_for = |pct: u16| {
        let spec = LayoutSpec {
            split: SplitConfig {
                gap_percent: pct,
                ..SplitConfig::default()
            },
            ..LayoutSpec::default()
        };
        let layout = KeyboardLayout::build(KeyboardMode::Qwerty, wide_metrics(), &spec);
        assert_layout_invariants(&layout);
        let t = letter_slots(&layout, 't')[0];
        let y = letter_slots(&layout, 'y')[0];
        y.x - (t.x + t.width)
    };
    let min = gap_for(SPLIT_GAP_PERCENT_MIN);
    let max = gap_for(SPLIT_GAP_PERCENT_MAX);
    assert_eq!(SPLIT_GAP_PERCENT_DEFAULT, 100);
    assert!((gap_default - (min + (max - min) * 0.2)).abs() < 0.01);
    assert!((50..=150).map(gap_for).is_sorted_by(|a, b| a < b));

    let narrow_split = KeyboardLayout::build(
        KeyboardMode::Qwerty,
        narrow_metrics(),
        &LayoutSpec {
            split: SplitConfig {
                mode: SplitMode::Always,
                gap_percent: SPLIT_GAP_PERCENT_MIN,
                ..SplitConfig::default()
            },
            ..LayoutSpec::default()
        },
    );
    assert!(narrow_split.is_split);
    assert_layout_invariants(&narrow_split);
    let narrow_gs = letter_slots(&narrow_split, 'g');
    assert!(narrow_gs[0].x + narrow_gs[0].width < narrow_gs[1].x);
}

#[test]
fn shuangpin_japanese_symbols_and_english_fallback_modes() {
    // 1. 紫光双拼（带分号，10 键二排）：A 与 Q 齐平不缩进，右二排 6 键不越界且保留声韵母与角标
    let sp = KeyboardLayout::build(
        KeyboardMode::Shuangpin,
        wide_metrics(),
        &LayoutSpec {
            shuangpin_layout: Arc::new(ShuangpinScheme::Ziguang.layout().clone()),
            shuangpin_hints: true,
            ..LayoutSpec::default()
        },
    );
    assert!(sp.is_split);
    assert_layout_invariants(&sp);
    assert!((letter_slots(&sp, 'a')[0].x - letter_slots(&sp, 'q')[0].x).abs() < 1.0);
    assert_eq!(letter_slots(&sp, ';')[0].sub_label.as_deref(), Some("："));
    let sp_gs = letter_slots(&sp, 'g');
    assert_eq!(sp_gs.len(), 2);
    assert_eq!(sp_gs[0].top_hint, sp_gs[1].top_hint);
    assert_eq!(sp_gs[0].bottom_hint, sp_gs[1].bottom_hint);

    // 2. 微软双拼：分体左三排首位为 SemicolonShift
    let sp_ms = KeyboardLayout::build(
        KeyboardMode::Shuangpin,
        wide_metrics(),
        &LayoutSpec {
            shuangpin_layout: Arc::new(ShuangpinScheme::Microsoft.layout().clone()),
            ..LayoutSpec::default()
        },
    );
    assert!(sp_ms.is_split);
    assert_layout_invariants(&sp_ms);
    assert!(
        sp_ms
            .keys
            .iter()
            .any(|k| matches!(k.action, KeyAction::SemicolonShift))
    );

    // 3. 日语罗马音分体（10 键二排）：A 与 Q、ー 与 P 均齐平不缩进，右二排 6 键 ghjklー 不越界
    let ja = KeyboardLayout::build(
        KeyboardMode::Qwerty,
        wide_metrics(),
        &LayoutSpec {
            language: InputLanguage::Japanese,
            ..LayoutSpec::default()
        },
    );
    assert!(ja.is_split);
    assert_layout_invariants(&ja);
    assert!((letter_slots(&ja, 'a')[0].x - letter_slots(&ja, 'q')[0].x).abs() < 1.0);
    let ja_dash = letter_slots(&ja, '-')[0];
    let ja_p = letter_slots(&ja, 'p')[0];
    assert!(((ja_dash.x + ja_dash.width) - (ja_p.x + ja_p.width)).abs() < 1.0);
    assert_eq!(
        (letter_slots(&ja, 'g').len(), letter_slots(&ja, '-').len()),
        (2, 1)
    );
    assert!(ja.keys.iter().any(|k| k.label == "、") && ja.keys.iter().any(|k| k.label == "。"));

    // 4. 常用符号子页（中 / 英）分体排布
    let sym_zh = KeyboardLayout::build(
        KeyboardMode::Symbols,
        wide_metrics(),
        &LayoutSpec::default(),
    );
    assert!(sym_zh.is_split);
    assert_layout_invariants(&sym_zh);
    let k5 = sym_zh.keys.iter().find(|k| k.label == "5").expect("5");
    let k6 = sym_zh.keys.iter().find(|k| k.label == "6").expect("6");
    assert!(k6.x - (k5.x + k5.width) > 100.0);

    let mut en_metrics = wide_metrics();
    en_metrics.chinese_mode = false;
    let sym_en = KeyboardLayout::build(KeyboardMode::Symbols, en_metrics, &LayoutSpec::default());
    assert!(sym_en.is_split);
    assert_layout_invariants(&sym_en);
    assert!(sym_en.keys.iter().any(|k| k.label == "更多"));

    // 5. 数字不分体；九宫格/十四键/注音/笔画中文态不分体，英文 26 键回退态分体
    let spec_always = LayoutSpec {
        split: SplitConfig {
            mode: SplitMode::Always,
            ..SplitConfig::default()
        },
        ..LayoutSpec::default()
    };
    let spec_en_always = LayoutSpec {
        language: InputLanguage::English,
        partner: InputLanguage::Chinese,
        ..spec_always.clone()
    };
    assert!(!KeyboardLayout::build(KeyboardMode::Numeric, wide_metrics(), &spec_always).is_split);
    assert!(!KeyboardLayout::build(KeyboardMode::Numeric, en_metrics, &spec_en_always).is_split);

    for mode in [
        KeyboardMode::NineKey,
        KeyboardMode::FourteenKey,
        KeyboardMode::Zhuyin,
        KeyboardMode::Stroke,
    ] {
        let zh = KeyboardLayout::build(mode, wide_metrics(), &spec_always);
        assert!(zh.split_enabled && !zh.is_split, "{mode:?} 中文态不应分体");
        assert_layout_invariants(&zh);

        let en = KeyboardLayout::build(mode, en_metrics, &spec_en_always);
        assert!(en.split_enabled && en.is_split, "{mode:?} 英文回退应分体");
        assert_layout_invariants(&en);
        assert_eq!(letter_slots(&en, 'g').len(), 2);
    }
}

#[test]
fn build_swipe_keys_deduplicates_by_trace_proximity() {
    let layout =
        KeyboardLayout::build(KeyboardMode::Qwerty, wide_metrics(), &LayoutSpec::default());
    let gs = letter_slots(&layout, 'g');
    let vs = letter_slots(&layout, 'v');
    let center = |slot: &KeySlot| SwipePoint {
        x: slot.x + slot.width * 0.5,
        y: slot.y + slot.height * 0.5,
    };
    let (g_l, g_r) = (center(gs[0]), center(gs[1]));
    let (v_l, v_r) = (center(vs[0]), center(vs[1]));

    let key_x = |trace: &[SwipePoint]| -> HashMap<char, f32> {
        let keys = build_swipe_keys(&layout.keys, trace);
        assert_eq!(keys.len(), 26);
        keys.into_iter().map(|k| (k.letter, k.x)).collect()
    };

    let left = key_x(&[
        SwipePoint {
            x: g_l.x - 10.0,
            y: g_l.y,
        },
        SwipePoint {
            x: v_l.x - 5.0,
            y: v_l.y,
        },
    ]);
    assert!((left[&'g'] - g_l.x).abs() < 1e-3 && (left[&'v'] - v_l.x).abs() < 1e-3);

    let right = key_x(&[
        SwipePoint {
            x: g_r.x + 8.0,
            y: g_r.y,
        },
        SwipePoint {
            x: v_r.x + 8.0,
            y: v_r.y,
        },
    ]);
    assert!((right[&'g'] - g_r.x).abs() < 1e-3 && (right[&'v'] - v_r.x).abs() < 1e-3);

    // 线段投影穿过右侧 G，以及单点 / 空轨迹兜底
    let seg = key_x(&[
        SwipePoint {
            x: g_r.x,
            y: g_r.y - 300.0,
        },
        SwipePoint {
            x: g_r.x,
            y: g_r.y + 300.0,
        },
    ]);
    assert!((seg[&'g'] - g_r.x).abs() < 1e-3);
    assert!((key_x(&[g_r])[&'g'] - g_r.x).abs() < 1e-3);
    assert!((key_x(&[])[&'g'] - g_l.x).abs() < 1e-3);
}

#[test]
fn base_cache_rebuilds_and_narrow_symbols_label_does_not_bleed() {
    let mut surface = KeyboardSurface::new().expect("surface init");
    let palette = MobilePalette::from_theme_id("qingjian", false);
    let panel = ActivePanel::None;

    let render_spec = |surface: &mut KeyboardSurface, spec: &LayoutSpec| {
        let layout = KeyboardLayout::build(KeyboardMode::Qwerty, wide_metrics(), spec);
        let dirty = render_static(
            surface,
            &layout,
            &palette,
            &panel,
            &ToolbarTool::DEFAULT,
            1.0,
        );
        (dirty, layout.width_px, layout.height_px)
    };

    let spec_split = LayoutSpec::default();
    let (dirty0, w, h) = render_spec(&mut surface, &spec_split);
    assert_eq!((dirty0.width, dirty0.height), (w, h));
    assert!(render_spec(&mut surface, &spec_split).0.is_empty());

    // 依次独立改变 is_split（通过 split_suppressed）、duplicate_keys 与 gap_percent 均应重建底图
    for spec in [
        LayoutSpec {
            split_suppressed: true,
            ..spec_split.clone()
        },
        spec_split.clone(),
        LayoutSpec {
            split: SplitConfig {
                duplicate_keys: false,
                ..SplitConfig::default()
            },
            ..spec_split.clone()
        },
        LayoutSpec {
            split: SplitConfig {
                duplicate_keys: false,
                gap_percent: 140,
                ..SplitConfig::default()
            },
            ..spec_split
        },
    ] {
        let (dirty, _, _) = render_spec(&mut surface, &spec);
        assert_eq!((dirty.width, dirty.height), (w, h));
    }

    // 窄屏 390dp + Always 分体 + 130% 键面字号下，英文符号页「更多」键应自动缩字且不溢出键帽边界
    let mut narrow_en = narrow_metrics();
    narrow_en.chinese_mode = false;
    let narrow_spec = LayoutSpec {
        language: InputLanguage::English,
        partner: InputLanguage::Chinese,
        key_text_scale_pct: 130,
        split: SplitConfig {
            mode: SplitMode::Always,
            ..SplitConfig::default()
        },
        ..LayoutSpec::default()
    };
    let narrow_sym = KeyboardLayout::build(KeyboardMode::Symbols, narrow_en, &narrow_spec);
    assert!(narrow_sym.is_split);
    assert_layout_invariants(&narrow_sym);
    let dirty = render_static(
        &mut surface,
        &narrow_sym,
        &palette,
        &panel,
        &ToolbarTool::DEFAULT,
        narrow_spec.key_text_scale(),
    );
    assert_eq!(
        (dirty.width, dirty.height),
        (narrow_sym.width_px, narrow_sym.height_px)
    );
    let more_key = narrow_sym
        .keys
        .iter()
        .find(|k| k.label == "更多")
        .expect("更多 key");
    let pixels = surface.pixels().expect("rendered pixels");
    let stride = narrow_sym.width_px as usize * 4;
    let left_gap_x = (more_key.x - 2.0).max(0.0) as usize;
    let right_gap_x =
        (more_key.x + more_key.width + 2.0).min(narrow_sym.width_px as f32 - 1.0) as usize;
    for y in (more_key.y.ceil() as usize)..(more_key.y + more_key.height).floor() as usize {
        let board_px = &pixels[y * stride..y * stride + 4];
        let left_px = &pixels[y * stride + left_gap_x * 4..y * stride + left_gap_x * 4 + 4];
        let right_px = &pixels[y * stride + right_gap_x * 4..y * stride + right_gap_x * 4 + 4];
        assert_eq!(left_px, board_px, "「更多」文字不应向左溢出 (y={y})");
        assert_eq!(right_px, board_px, "「更多」文字不应向右溢出 (y={y})");
    }
}
