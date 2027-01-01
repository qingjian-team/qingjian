//! 分体键盘布局几何、重复键、中缝宽度、滑行去重与底图缓存失效测试。

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use qingjian_core::{ShuangpinScheme, SwipePoint};

use crate::keyboard::action::build_swipe_keys;
use crate::overlays::OverlayState;
use crate::panel::{ActivePanel, ClipboardData, ToolbarTool};
use crate::top_bar::TopBar;
use crate::{
    InputLanguage, KeyAction, KeySlot, KeyboardLayout, KeyboardMode, KeyboardSurface, LayoutSpec,
    MobilePalette, SPLIT_AUTO_MIN_WIDTH_PT, SPLIT_GAP_PERCENT_DEFAULT, SPLIT_GAP_PERCENT_MAX,
    SPLIT_GAP_PERCENT_MIN, SplitConfig, SplitMode, supports_split,
};

use super::{assert_layout_invariants, letter_slots, narrow_metrics, static_frame, wide_metrics};

#[test]
fn split_mode_conversions_active_and_quick_toggle() {
    assert_eq!(SplitMode::default(), SplitMode::Auto);
    assert_eq!(SplitMode::from_u8(0), SplitMode::Off);
    assert_eq!(SplitMode::from_u8(1), SplitMode::Auto);
    assert_eq!(SplitMode::from_u8(2), SplitMode::Always);
    assert_eq!(SplitMode::from_u8(99), SplitMode::Auto);
    assert_eq!(SplitMode::Off.to_u8(), 0);
    assert_eq!(SplitMode::Auto.to_u8(), 1);
    assert_eq!(SplitMode::Always.to_u8(), 2);

    assert_eq!(SplitMode::from_setting(" off "), SplitMode::Off);
    assert_eq!(SplitMode::from_setting("AUTO"), SplitMode::Auto);
    assert_eq!(SplitMode::from_setting("Always"), SplitMode::Always);
    assert_eq!(SplitMode::from_setting("unknown"), SplitMode::Auto);
    assert_eq!(SplitMode::Off.setting_value(), "OFF");
    assert_eq!(SplitMode::Auto.setting_value(), "AUTO");
    assert_eq!(SplitMode::Always.setting_value(), "ALWAYS");

    assert!(!SplitMode::Off.is_active(SPLIT_AUTO_MIN_WIDTH_PT + 200.0));
    assert!(!SplitMode::Auto.is_active(SPLIT_AUTO_MIN_WIDTH_PT - 0.1));
    assert!(SplitMode::Auto.is_active(SPLIT_AUTO_MIN_WIDTH_PT));
    assert!(SplitMode::Always.is_active(360.0));

    // 宽屏快捷切换：关 -> 自动 -> 关，始终 -> 关
    assert_eq!(SplitMode::Off.quick_toggle(800.0), SplitMode::Auto);
    assert_eq!(SplitMode::Auto.quick_toggle(800.0), SplitMode::Off);
    assert_eq!(SplitMode::Always.quick_toggle(800.0), SplitMode::Off);
    assert_eq!(
        SplitMode::Off.quick_toggle(SPLIT_AUTO_MIN_WIDTH_PT),
        SplitMode::Auto
    );

    // 窄屏快捷切换：关/自动 -> 始终 -> 关
    assert_eq!(SplitMode::Off.quick_toggle(390.0), SplitMode::Always);
    assert_eq!(SplitMode::Auto.quick_toggle(390.0), SplitMode::Always);
    assert_eq!(SplitMode::Always.quick_toggle(390.0), SplitMode::Off);

    // 配置裁剪与抑制标记
    let default_cfg = SplitConfig::default();
    assert_eq!(default_cfg.mode, SplitMode::Auto);
    assert!(default_cfg.duplicate_keys);
    assert_eq!(default_cfg.gap_percent, SPLIT_GAP_PERCENT_DEFAULT);
    assert!((default_cfg.gap_ratio() - 0.5).abs() < 1e-6);

    let below = SplitConfig {
        gap_percent: 10,
        ..default_cfg
    };
    assert_eq!(below.clamped_gap_percent(), SPLIT_GAP_PERCENT_MIN);
    assert!(below.gap_ratio().abs() < 1e-6);

    let above = SplitConfig {
        gap_percent: 300,
        ..default_cfg
    };
    assert_eq!(above.clamped_gap_percent(), SPLIT_GAP_PERCENT_MAX);
    assert!((above.gap_ratio() - 1.0).abs() < 1e-6);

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
fn supports_split_matches_keyboard_build_dispatch_order() {
    for lang in InputLanguage::ALL {
        assert!(!supports_split(KeyboardMode::Numeric, lang));
        assert!(supports_split(KeyboardMode::Symbols, lang));
        assert!(supports_split(KeyboardMode::Qwerty, lang));
        assert!(supports_split(KeyboardMode::Wubi, lang));
        assert!(supports_split(KeyboardMode::Shuangpin, lang));
    }

    for mode in [
        KeyboardMode::FourteenKey,
        KeyboardMode::Zhuyin,
        KeyboardMode::NineKey,
        KeyboardMode::Stroke,
    ] {
        assert!(!supports_split(mode, InputLanguage::Chinese));
        assert!(supports_split(mode, InputLanguage::English));
        assert!(supports_split(mode, InputLanguage::Japanese));
    }
}

#[test]
fn qwerty_split_geometry_duplicate_keys_and_gap_scaling() {
    let spec_auto = LayoutSpec::default();
    let narrow = KeyboardLayout::build(KeyboardMode::Qwerty, narrow_metrics(), &spec_auto);
    assert!(!narrow.split_enabled);
    assert!(!narrow.is_split);

    let wide = KeyboardLayout::build(KeyboardMode::Qwerty, wide_metrics(), &spec_auto);
    assert!(wide.split_enabled);
    assert!(wide.is_split);
    assert!(wide.split_duplicate_keys);
    assert_eq!(wide.split_gap_percent, SPLIT_GAP_PERCENT_DEFAULT);
    assert_layout_invariants(&wide);

    // 重复 G 与 V 各两个，分别位于左右半区，且角标一致
    let gs = letter_slots(&wide, 'g');
    let vs = letter_slots(&wide, 'v');
    assert_eq!(gs.len(), 2);
    assert_eq!(vs.len(), 2);
    assert!(gs[0].x + gs[0].width < gs[1].x);
    assert!(vs[0].x + vs[0].width < vs[1].x);
    assert_eq!(gs[0].sub_label.as_deref(), Some("%"));
    assert_eq!(gs[1].sub_label.as_deref(), Some("%"));
    assert_eq!(vs[0].sub_label.as_deref(), Some("_"));
    assert_eq!(vs[1].sub_label.as_deref(), Some("_"));

    // 顶排 T 与 Y 之间有明显中缝，且底排空格横跨中缝不与相邻键重叠
    let t_slot = letter_slots(&wide, 't')[0];
    let y_slot = letter_slots(&wide, 'y')[0];
    let gap_100 = y_slot.x - (t_slot.x + t_slot.width);
    assert!(gap_100 > 100.0, "800pt 分体应留出明显中缝: {gap_100}");

    let space_idx = wide
        .keys
        .iter()
        .position(|k| matches!(k.action, KeyAction::Space))
        .expect("space key");
    let space = &wide.keys[space_idx];
    let before_space = &wide.keys[space_idx - 1];
    let after_space = &wide.keys[space_idx + 1];
    assert!(before_space.x + before_space.width < space.x);
    assert!(space.x + space.width < after_space.x);
    assert!(space.x < t_slot.x + t_slot.width);
    assert!(space.x + space.width > y_slot.x);

    // 关闭句号键时，空格向右扩宽
    let spec_no_period = LayoutSpec {
        show_period_key: false,
        ..spec_auto.clone()
    };
    let wide_no_period =
        KeyboardLayout::build(KeyboardMode::Qwerty, wide_metrics(), &spec_no_period);
    let space_no_period = wide_no_period
        .keys
        .iter()
        .find(|k| matches!(k.action, KeyAction::Space))
        .expect("space key");
    assert!(space_no_period.width > space.width + 20.0);

    // 关闭重复键时：G/V 各 1 个，右二排 hjkl 在右半区居中，右三排退格贴右缘
    let spec_no_dup = LayoutSpec {
        split: SplitConfig {
            duplicate_keys: false,
            ..SplitConfig::default()
        },
        ..spec_auto.clone()
    };
    let wide_no_dup = KeyboardLayout::build(KeyboardMode::Qwerty, wide_metrics(), &spec_no_dup);
    assert_layout_invariants(&wide_no_dup);
    assert_eq!(letter_slots(&wide_no_dup, 'g').len(), 1);
    assert_eq!(letter_slots(&wide_no_dup, 'v').len(), 1);
    let y_nd = letter_slots(&wide_no_dup, 'y')[0];
    let p_nd = letter_slots(&wide_no_dup, 'p')[0];
    let h_nd = letter_slots(&wide_no_dup, 'h')[0];
    let l_nd = letter_slots(&wide_no_dup, 'l')[0];
    assert!(h_nd.x > y_nd.x + 1.0);
    assert!(l_nd.x + l_nd.width < p_nd.x + p_nd.width - 1.0);
    let bs_nd = wide_no_dup
        .keys
        .iter()
        .find(|k| matches!(k.action, KeyAction::Backspace))
        .expect("backspace");
    assert!(((bs_nd.x + bs_nd.width) - (p_nd.x + p_nd.width)).abs() < 1.0);

    // 中缝百分比 50 < 100 < 150 单调递增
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
    let gap_50 = gap_for(SPLIT_GAP_PERCENT_MIN);
    let gap_150 = gap_for(SPLIT_GAP_PERCENT_MAX);
    assert!(gap_50 < gap_100 && gap_100 < gap_150);

    // 窄屏强制 Always 也能无越界排版
    let spec_always = LayoutSpec {
        split: SplitConfig {
            mode: SplitMode::Always,
            ..SplitConfig::default()
        },
        ..LayoutSpec::default()
    };
    let narrow_split = KeyboardLayout::build(KeyboardMode::Qwerty, narrow_metrics(), &spec_always);
    assert!(narrow_split.is_split);
    assert_layout_invariants(&narrow_split);
}

#[test]
fn shuangpin_japanese_symbols_and_english_fallback_modes() {
    // 1. 紫光双拼（带分号）+ 重复 G/V：右半二排 6 键 ghjkl; 不越界且保留双拼提示
    let spec_ziguang = LayoutSpec {
        shuangpin_layout: Arc::new(ShuangpinScheme::Ziguang.layout().clone()),
        shuangpin_hints: true,
        ..LayoutSpec::default()
    };
    let sp = KeyboardLayout::build(KeyboardMode::Shuangpin, wide_metrics(), &spec_ziguang);
    assert!(sp.is_split);
    assert_layout_invariants(&sp);
    let semi = letter_slots(&sp, ';');
    assert_eq!(semi.len(), 1);
    assert_eq!(semi[0].sub_label.as_deref(), Some("："));
    let sp_gs = letter_slots(&sp, 'g');
    assert_eq!(sp_gs.len(), 2);
    assert_eq!(sp_gs[0].top_hint, sp_gs[1].top_hint);
    assert_eq!(sp_gs[0].bottom_hint, sp_gs[1].bottom_hint);
    assert_eq!(sp_gs[0].sub_label, sp_gs[1].sub_label);

    // 2. 微软双拼：分体左三排首位为 SemicolonShift
    let spec_ms = LayoutSpec {
        shuangpin_layout: Arc::new(ShuangpinScheme::Microsoft.layout().clone()),
        ..LayoutSpec::default()
    };
    let sp_ms = KeyboardLayout::build(KeyboardMode::Shuangpin, wide_metrics(), &spec_ms);
    assert!(sp_ms.is_split);
    assert_layout_invariants(&sp_ms);
    assert!(
        sp_ms
            .keys
            .iter()
            .any(|k| matches!(k.action, KeyAction::SemicolonShift))
    );

    // 3. 日语罗马音分体：右二排 6 键 ghjklー 不越界，底排保留「、」「。」
    let spec_ja = LayoutSpec {
        language: InputLanguage::Japanese,
        ..LayoutSpec::default()
    };
    let ja = KeyboardLayout::build(KeyboardMode::Qwerty, wide_metrics(), &spec_ja);
    assert!(ja.is_split);
    assert_layout_invariants(&ja);
    assert_eq!(letter_slots(&ja, 'g').len(), 2);
    assert_eq!(letter_slots(&ja, '-').len(), 1);
    assert!(ja.keys.iter().any(|k| k.label == "、"));
    assert!(ja.keys.iter().any(|k| k.label == "。"));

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
    assert!(sym_zh.keys.iter().any(|k| k.label == "…"));
    assert!(sym_zh.keys.iter().any(|k| k.label == "《"));

    let mut en_metrics = wide_metrics();
    en_metrics.chinese_mode = false;
    let sym_en = KeyboardLayout::build(KeyboardMode::Symbols, en_metrics, &LayoutSpec::default());
    assert!(sym_en.is_split);
    assert_layout_invariants(&sym_en);
    assert!(sym_en.keys.iter().any(|k| k.label == "更多"));
    assert!(sym_en.keys.iter().any(|k| k.label == "ABC"));

    // 5. 数字模式无论中英都不分体；九宫格/十四键/注音/笔画中文态不分体，英文 26 键回退态分体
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
    let num_zh = KeyboardLayout::build(KeyboardMode::Numeric, wide_metrics(), &spec_always);
    let num_en = KeyboardLayout::build(KeyboardMode::Numeric, en_metrics, &spec_en_always);
    assert!(num_zh.split_enabled && !num_zh.is_split);
    assert!(num_en.split_enabled && !num_en.is_split);

    for mode in [
        KeyboardMode::NineKey,
        KeyboardMode::FourteenKey,
        KeyboardMode::Zhuyin,
        KeyboardMode::Stroke,
    ] {
        let zh_layout = KeyboardLayout::build(mode, wide_metrics(), &spec_always);
        assert!(zh_layout.split_enabled);
        assert!(!zh_layout.is_split, "{mode:?} 中文态不应启用分体");
        assert_layout_invariants(&zh_layout);

        let en_layout = KeyboardLayout::build(mode, en_metrics, &spec_en_always);
        assert!(en_layout.split_enabled);
        assert!(en_layout.is_split, "{mode:?} 切英文 26 键回退时应启用分体");
        assert_layout_invariants(&en_layout);
        assert_eq!(letter_slots(&en_layout, 'g').len(), 2);
        let t = letter_slots(&en_layout, 't')[0];
        let y = letter_slots(&en_layout, 'y')[0];
        assert!(y.x - (t.x + t.width) > 100.0);
    }
}

#[test]
fn build_swipe_keys_deduplicates_by_trace_proximity() {
    let layout =
        KeyboardLayout::build(KeyboardMode::Qwerty, wide_metrics(), &LayoutSpec::default());
    let gs = letter_slots(&layout, 'g');
    let vs = letter_slots(&layout, 'v');
    assert_eq!(gs.len(), 2);
    assert_eq!(vs.len(), 2);

    let center = |slot: &KeySlot| SwipePoint {
        x: slot.x + slot.width * 0.5,
        y: slot.y + slot.height * 0.5,
    };
    let g_left = center(gs[0]);
    let g_right = center(gs[1]);
    let v_left = center(vs[0]);
    let v_right = center(vs[1]);

    // 贴近左半区的轨迹应选中左侧 G 与 V
    let left_trace = vec![
        SwipePoint {
            x: g_left.x - 10.0,
            y: g_left.y,
        },
        SwipePoint {
            x: v_left.x - 5.0,
            y: v_left.y,
        },
    ];
    let left_keys = build_swipe_keys(&layout.keys, &left_trace);
    assert_eq!(left_keys.len(), 26);
    let left_map: HashMap<char, f32> = left_keys.iter().map(|k| (k.letter, k.x)).collect();
    assert_eq!(left_map.len(), 26);
    assert!((left_map[&'g'] - g_left.x).abs() < 1e-3);
    assert!((left_map[&'v'] - v_left.x).abs() < 1e-3);

    // 贴近右半区的轨迹应选中右侧 G 与 V
    let right_trace = vec![
        SwipePoint {
            x: g_right.x + 8.0,
            y: g_right.y,
        },
        SwipePoint {
            x: v_right.x + 8.0,
            y: v_right.y,
        },
    ];
    let right_keys = build_swipe_keys(&layout.keys, &right_trace);
    let right_map: HashMap<char, f32> = right_keys.iter().map(|k| (k.letter, k.x)).collect();
    assert!((right_map[&'g'] - g_right.x).abs() < 1e-3);
    assert!((right_map[&'v'] - v_right.x).abs() < 1e-3);

    // 线段投影检验：两点本身远离右侧 G，但连线段恰好穿过右侧 G 上方
    let segment_trace = vec![
        SwipePoint {
            x: g_right.x,
            y: g_right.y - 300.0,
        },
        SwipePoint {
            x: g_right.x,
            y: g_right.y + 300.0,
        },
    ];
    let seg_keys = build_swipe_keys(&layout.keys, &segment_trace);
    let seg_g = seg_keys.iter().find(|k| k.letter == 'g').expect("g");
    assert!((seg_g.x - g_right.x).abs() < 1e-3);

    // 单点轨迹与空轨迹兜底
    let single_keys = build_swipe_keys(&layout.keys, &[g_right]);
    let single_g = single_keys.iter().find(|k| k.letter == 'g').expect("g");
    assert!((single_g.x - g_right.x).abs() < 1e-3);

    let empty_keys = build_swipe_keys(&layout.keys, &[]);
    assert_eq!(empty_keys.len(), 26);
    let empty_g = empty_keys.iter().find(|k| k.letter == 'g').expect("g");
    assert!((empty_g.x - g_left.x).abs() < 1e-3);
}

#[test]
fn base_cache_rebuilds_and_narrow_symbols_label_does_not_bleed() {
    let mut surface = KeyboardSurface::new().expect("surface init");
    let palette = MobilePalette::from_theme_id("qingjian", false);
    let pressed = HashSet::new();
    let overlays = OverlayState::default();
    let panel = ActivePanel::None;
    let top_bar = TopBar::None;
    let clipboard_data = ClipboardData::default();

    let render_with = |surface: &mut KeyboardSurface, spec: &LayoutSpec| {
        let layout = KeyboardLayout::build(KeyboardMode::Qwerty, wide_metrics(), spec);
        let frame = static_frame(
            &layout,
            &palette,
            &pressed,
            &panel,
            &top_bar,
            &overlays,
            &clipboard_data,
            &ToolbarTool::DEFAULT,
            InputLanguage::Chinese,
            InputLanguage::English,
            1.0,
        );
        let dirty = surface.render(&frame).expect("render");
        (dirty, layout.width_px, layout.height_px)
    };

    let spec_split = LayoutSpec::default();
    let (dirty0, w, h) = render_with(&mut surface, &spec_split);
    assert_eq!((dirty0.width, dirty0.height), (w, h));

    // 同配置再次渲染命中底图缓存，脏矩形为空
    let (dirty_same, _, _) = render_with(&mut surface, &spec_split);
    assert!(dirty_same.is_empty());

    // 仅切换 split_suppressed（保持 duplicate_keys / gap_percent 不变），独立验证 is_split 失效
    let spec_suppressed = LayoutSpec {
        split_suppressed: true,
        ..spec_split.clone()
    };
    let (dirty_suppressed, _, _) = render_with(&mut surface, &spec_suppressed);
    assert_eq!((dirty_suppressed.width, dirty_suppressed.height), (w, h));

    // 恢复分体后，仅切换 duplicate_keys 必须触发底图重建
    let (dirty_restored, _, _) = render_with(&mut surface, &spec_split);
    assert_eq!((dirty_restored.width, dirty_restored.height), (w, h));

    let spec_no_dup = LayoutSpec {
        split: SplitConfig {
            duplicate_keys: false,
            ..SplitConfig::default()
        },
        ..LayoutSpec::default()
    };
    let (dirty_dup, _, _) = render_with(&mut surface, &spec_no_dup);
    assert_eq!((dirty_dup.width, dirty_dup.height), (w, h));

    // 仅调整中缝宽度必须触发底图重建
    let spec_wide_gap = LayoutSpec {
        split: SplitConfig {
            duplicate_keys: false,
            gap_percent: 140,
            ..SplitConfig::default()
        },
        ..LayoutSpec::default()
    };
    let (dirty_gap, _, _) = render_with(&mut surface, &spec_wide_gap);
    assert_eq!((dirty_gap.width, dirty_gap.height), (w, h));

    // 关闭分体必须触发底图重建
    let spec_off = LayoutSpec {
        split: SplitConfig {
            mode: SplitMode::Off,
            ..SplitConfig::default()
        },
        ..LayoutSpec::default()
    };
    let (dirty_off, _, _) = render_with(&mut surface, &spec_off);
    assert_eq!((dirty_off.width, dirty_off.height), (w, h));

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
    let narrow_frame = static_frame(
        &narrow_sym,
        &palette,
        &pressed,
        &panel,
        &top_bar,
        &overlays,
        &clipboard_data,
        &ToolbarTool::DEFAULT,
        InputLanguage::English,
        InputLanguage::Chinese,
        narrow_spec.key_text_scale(),
    );
    let narrow_dirty = surface
        .render(&narrow_frame)
        .expect("narrow split symbols render");
    assert_eq!(
        (narrow_dirty.width, narrow_dirty.height),
        (narrow_sym.width_px, narrow_sym.height_px)
    );
    let more_key = narrow_sym
        .keys
        .iter()
        .find(|k| k.label == "更多")
        .expect("English symbols split should contain 更多 key");
    let pixels = surface.pixels().expect("rendered pixels");
    let stride = narrow_sym.width_px as usize * 4;
    let left_gap_x = (more_key.x - 2.0).max(0.0) as usize;
    let right_gap_x =
        (more_key.x + more_key.width + 2.0).min(narrow_sym.width_px as f32 - 1.0) as usize;
    for y in (more_key.y.ceil() as usize)..(more_key.y + more_key.height).floor() as usize {
        let board_px = &pixels[y * stride..y * stride + 4];
        let left_px = &pixels[y * stride + left_gap_x * 4..y * stride + left_gap_x * 4 + 4];
        let right_px = &pixels[y * stride + right_gap_x * 4..y * stride + right_gap_x * 4 + 4];
        assert_eq!(
            left_px, board_px,
            "「更多」文字不应向左溢出键帽边界 (y={y})"
        );
        assert_eq!(
            right_px, board_px,
            "「更多」文字不应向右溢出键帽边界 (y={y})"
        );
    }
}
