//! 分体键盘 Phase 2 单元测试：可定制工具栏、功能面板宫格、快捷切换状态机、渲染快照与 C FFI。

use std::collections::HashSet;
use std::ffi::CString;

use bamboo_slip::{Canvas, FontLibrary, TextPainter, TouchEvent, TouchPhase};

use crate::ffi::{
    QjMetrics, qj_mobile_accessibility_json, qj_mobile_create, qj_mobile_destroy, qj_mobile_render,
    qj_mobile_set_split_config,
};
use crate::overlays::OverlayState;
use crate::panel::chrome::content_card_rect;
use crate::panel::{
    ActivePanel, ClipboardData, FunctionFeature, PanelHit, QuickToggles, ToolbarAction,
    ToolbarTool, draw_functions_panel, functions_accessibility_nodes, hit_functions_panel,
    toolbar_buttons_for,
};
use crate::top_bar::TopBar;
use crate::{
    InputLanguage, KeyAction, KeyboardLayout, KeyboardMode, KeyboardSurface, LayoutSpec,
    MobilePalette, SPLIT_GAP_PERCENT_MAX, SPLIT_GAP_PERCENT_MIN, STRIP_HEIGHT_PT, ShellCommand,
    SplitConfig, SplitMode, SurfaceMetrics,
};

use super::super::{SAMPLE_DICT, find_key_center, sample_keyboard, tap_at};
use super::{narrow_metrics, static_frame, wide_metrics};

fn has_brand_pixel_in_rect(
    pixels: &[u8],
    stride_px: usize,
    palette: &MobilePalette,
    x0: usize,
    y0: usize,
    x1: usize,
    y1: usize,
) -> bool {
    let br = palette.brand.r as i32;
    let bg = palette.brand.g as i32;
    let bb = palette.brand.b as i32;
    for y in y0..y1 {
        for x in x0..x1 {
            let off = (y * stride_px + x) * 4;
            let dr = (pixels[off] as i32 - br).abs();
            let dg = (pixels[off + 1] as i32 - bg).abs();
            let db = (pixels[off + 2] as i32 - bb).abs();
            if dr <= 18 && dg <= 18 && db <= 18 {
                return true;
            }
        }
    }
    false
}

#[test]
fn toolbar_split_tool_csv_active_highlight_and_tap_action() {
    assert_eq!(ToolbarTool::ALL.len(), 12);
    assert!(ToolbarTool::ALL.contains(&ToolbarTool::SplitKeyboard));
    assert!(!ToolbarTool::DEFAULT.contains(&ToolbarTool::SplitKeyboard));
    assert_eq!(ToolbarTool::SplitKeyboard.key(), "SPLIT_KEYBOARD");
    assert_eq!(ToolbarTool::SplitKeyboard.short_label(), "分离");
    assert_eq!(ToolbarTool::SplitKeyboard.label(), "分离键盘");
    assert_eq!(
        ToolbarTool::from_key("SPLIT_KEYBOARD"),
        Some(ToolbarTool::SplitKeyboard)
    );
    assert_eq!(
        ToolbarTool::SplitKeyboard.to_action(),
        ToolbarAction::ToggleSplitKeyboard
    );
    let csv = ToolbarTool::format_csv(&[ToolbarTool::Emoji, ToolbarTool::SplitKeyboard]);
    assert_eq!(csv, "EMOJI,SPLIT_KEYBOARD");
    assert_eq!(
        ToolbarTool::parse_csv(Some(&csv)),
        vec![ToolbarTool::Emoji, ToolbarTool::SplitKeyboard]
    );

    // 1. toolbar_buttons_for 的 active 状态跟随 layout.split_enabled（含 suppressed）
    let tools = [ToolbarTool::SplitKeyboard];
    let wide_on = KeyboardLayout::build(
        KeyboardMode::Numeric,
        wide_metrics(),
        &LayoutSpec::default(),
    );
    let wide_off = KeyboardLayout::build(
        KeyboardMode::Numeric,
        wide_metrics(),
        &LayoutSpec {
            split: SplitConfig {
                mode: SplitMode::Off,
                ..SplitConfig::default()
            },
            ..LayoutSpec::default()
        },
    );
    let wide_suppressed = KeyboardLayout::build(
        KeyboardMode::Numeric,
        wide_metrics(),
        &LayoutSpec {
            split_suppressed: true,
            ..LayoutSpec::default()
        },
    );

    let find_split_btn = |layout: &KeyboardLayout| {
        toolbar_buttons_for(layout, &tools, false, 0.0)
            .0
            .into_iter()
            .find(|b| b.action == ToolbarAction::ToggleSplitKeyboard)
            .expect("split toolbar button")
    };
    let btn_on = find_split_btn(&wide_on);
    assert!(btn_on.active);
    assert!(!find_split_btn(&wide_off).active);
    assert!(!find_split_btn(&wide_suppressed).active);

    // 2. 用 Numeric 模式（is_split 恒为 false）隔离验证 StripSnapshot.split_active 触发增量重画与品牌色高亮
    let mut surface = KeyboardSurface::new().expect("surface init");
    let palette = MobilePalette::from_theme_id("qingjian", false);
    let pressed = HashSet::new();
    let overlays = OverlayState::default();
    let panel = ActivePanel::None;
    let top_bar = TopBar::None;
    let clipboard_data = ClipboardData::default();

    let frame_on = static_frame(
        &wide_on,
        &palette,
        &pressed,
        &panel,
        &top_bar,
        &overlays,
        &clipboard_data,
        &tools,
        InputLanguage::Chinese,
        InputLanguage::English,
        1.0,
    );
    let _ = surface.render(&frame_on).expect("render active toolbar");
    let stride_px = wide_on.width_px as usize;
    let x0 = btn_on.x.ceil() as usize;
    let x1 = (btn_on.x + btn_on.width).floor() as usize;
    let y0 = btn_on.y.ceil() as usize;
    let y1 = (btn_on.y + btn_on.height).floor() as usize;
    assert!(
        has_brand_pixel_in_rect(
            surface.pixels().expect("pixels"),
            stride_px,
            &palette,
            x0,
            y0,
            x1,
            y1,
        ),
        "split_enabled=true 时工具栏分离图标应绘制品牌色高亮"
    );

    let frame_off = static_frame(
        &wide_off,
        &palette,
        &pressed,
        &panel,
        &top_bar,
        &overlays,
        &clipboard_data,
        &tools,
        InputLanguage::Chinese,
        InputLanguage::English,
        1.0,
    );
    let dirty_strip = surface.render(&frame_off).expect("render inactive toolbar");
    assert!(
        !dirty_strip.is_empty(),
        "StripSnapshot.split_active 变化必须标脏候选条"
    );
    assert!(
        dirty_strip.height < wide_off.height_px,
        "Numeric 下底图未变，应仅增量重画候选条区域: {dirty_strip:?}"
    );
    assert!(
        !has_brand_pixel_in_rect(
            surface.pixels().expect("pixels"),
            stride_px,
            &palette,
            x0,
            y0,
            x1,
            y1,
        ),
        "split_enabled=false 时工具栏分离图标不应带品牌色高亮"
    );

    // 3. 点按工具栏「分离键盘」触发快捷切换并发出 SetSetting("split_mode", ...)
    let mut kb = sample_keyboard(wide_metrics());
    kb.set_toolbar_csv(Some("SPLIT_KEYBOARD"));
    let _ = kb.render().expect("initial render");
    let node = kb
        .accessibility_nodes()
        .into_iter()
        .find(|n| n.label == "分离键盘")
        .expect("toolbar split a11y node");
    assert!(node.active);
    let cmds = tap_at(
        &mut kb,
        1,
        node.x + node.width * 0.5,
        node.y + node.height * 0.5,
        10,
    );
    assert_eq!(
        cmds,
        vec![ShellCommand::SetSetting {
            key: "split_mode".to_owned(),
            value: "OFF".to_owned(),
        }]
    );
    assert!(!kb.layout().split_enabled);
    let node_after = kb
        .accessibility_nodes()
        .into_iter()
        .find(|n| n.label == "分离键盘")
        .expect("toolbar split a11y node after toggle");
    assert!(!node_after.active);
}

#[test]
fn function_panel_grid_layout_hit_a11y_and_split_toggle() {
    let expected_10 = [
        (FunctionFeature::Emoji, "表情"),
        (FunctionFeature::Symbols, "符号"),
        (FunctionFeature::Keyboards, "切换键盘"),
        (FunctionFeature::Traditional, "繁体"),
        (FunctionFeature::LeftThumb, "常用手"),
        (FunctionFeature::Resize, "键盘高度"),
        (FunctionFeature::Toolbar, "定制工具栏"),
        (FunctionFeature::SwitchInputMethod, "切换输入法"),
        (FunctionFeature::Settings, "设置"),
        (FunctionFeature::SplitKeyboard, "分离键盘"),
    ];
    let mut expected_11 = expected_10.to_vec();
    expected_11.push((FunctionFeature::GameKeyboard, "游戏键盘"));

    let widths = [360.0_f32, 390.0, 432.0, 600.0, 700.0, 800.0, 1280.0];
    let height_percents = [70_u16, 100, 150];

    for &width_pt in &widths {
        for &height_pct in &height_percents {
            let metrics = SurfaceMetrics {
                width_pt,
                height_pt: STRIP_HEIGHT_PT + 216.0 * (f32::from(height_pct) / 100.0),
                scale: 2.0,
                needs_globe_key: false,
                height_percent: height_pct,
                ..SurfaceMetrics::default()
            };
            let layout =
                KeyboardLayout::build(KeyboardMode::Qwerty, metrics, &LayoutSpec::default());
            let card = content_card_rect(&layout);

            for show_game in [false, true] {
                let toggles = QuickToggles {
                    game_keyboard: show_game.then_some(false),
                    ..QuickToggles::default()
                };
                let expected = if show_game {
                    &expected_11[..]
                } else {
                    &expected_10[..]
                };
                let nodes = functions_accessibility_nodes(&layout, 0, false, toggles);
                // 前 4 个为表头节点（返回、常用功能、键盘设置、设置），之后即宫格项
                let cell_nodes = &nodes[4..];
                assert_eq!(cell_nodes.len(), expected.len());

                // 验证列数规则：10 项固定 5 列；11 项时 card.w/scale >= 432 为 6 列，否则 4 列
                let expected_cols = if !show_game {
                    5
                } else if card.w / layout.scale >= 432.0 {
                    6
                } else {
                    4
                };
                let first_row_y = cell_nodes[0].y;
                let actual_cols = cell_nodes
                    .iter()
                    .take_while(|n| (n.y - first_row_y).abs() < 0.5)
                    .count();
                assert_eq!(
                    actual_cols, expected_cols,
                    "width={width_pt}, height_pct={height_pct}, show_game={show_game}"
                );

                // 每个格子严格落在内容卡片内，两两不重叠，中心命中与无障碍节点一一对应
                for (i, (node, &(feat, label))) in cell_nodes.iter().zip(expected).enumerate() {
                    assert_eq!(node.label, label);
                    assert!(
                        node.x >= card.x - 0.5
                            && node.y >= card.y - 0.5
                            && node.x + node.width <= card.x + card.w + 0.5
                            && node.y + node.height <= card.y + card.h + 0.5,
                        "格子 {label} 越出卡片边界: width={width_pt}, height_pct={height_pct}, rect=({},{},{},{}), card={card:?}",
                        node.x,
                        node.y,
                        node.width,
                        node.height
                    );
                    if feat == FunctionFeature::SplitKeyboard {
                        assert_eq!(node.active, layout.split_enabled);
                    }
                    let hit = hit_functions_panel(
                        &layout,
                        0,
                        show_game,
                        node.x + node.width * 0.5,
                        node.y + node.height * 0.5,
                    );
                    assert_eq!(hit, Some(PanelHit::RunFunction(feat)));

                    for other in &cell_nodes[i + 1..] {
                        let sep_x = node.x + node.width <= other.x + 0.5
                            || other.x + other.width <= node.x + 0.5;
                        let sep_y = node.y + node.height <= other.y + 0.5
                            || other.y + other.height <= node.y + 0.5;
                        assert!(sep_x || sep_y, "功能宫格不应重叠: {node:?} vs {other:?}");
                    }
                }
            }
        }
    }

    // 紧凑 360dp / 70% 高度 + 11 项 + 亮起徽章渲染不崩溃
    let compact_metrics = SurfaceMetrics {
        width_pt: 360.0,
        height_pt: STRIP_HEIGHT_PT + 216.0 * 0.7,
        scale: 2.0,
        height_percent: 70,
        ..SurfaceMetrics::default()
    };
    let compact_layout = KeyboardLayout::build(
        KeyboardMode::Qwerty,
        compact_metrics,
        &LayoutSpec {
            split: SplitConfig {
                mode: SplitMode::Always,
                ..SplitConfig::default()
            },
            ..LayoutSpec::default()
        },
    );
    let palette = MobilePalette::from_theme_id("qingjian", false);
    let mut canvas =
        Canvas::new(compact_layout.width_px, compact_layout.height_px).expect("canvas");
    let mut painter = TextPainter::new(FontLibrary::system("zh-CN").expect("fonts"));
    draw_functions_panel(
        &mut canvas,
        &mut painter,
        &compact_layout,
        &palette,
        0,
        true,
        QuickToggles {
            game_keyboard: Some(true),
            ..QuickToggles::default()
        },
    );

    // 端到端：在功能面板点击「分离键盘」切换模式、发 SetSetting 并关闭面板
    let mut kb = sample_keyboard(wide_metrics());
    kb.set_game_keyboard(Some(false));
    kb.open_functions_panel(Some(0));
    let split_node = kb
        .accessibility_nodes()
        .into_iter()
        .find(|n| n.label == "分离键盘")
        .expect("function panel split node");
    assert!(split_node.active);
    let cmds = tap_at(
        &mut kb,
        1,
        split_node.x + split_node.width * 0.5,
        split_node.y + split_node.height * 0.5,
        20,
    );
    assert_eq!(
        cmds,
        vec![ShellCommand::SetSetting {
            key: "split_mode".to_owned(),
            value: "OFF".to_owned(),
        }]
    );
    assert_eq!(*kb.active_panel(), ActivePanel::None);
    assert_eq!(kb.split_config().mode, SplitMode::Off);
    assert!(!kb.layout().is_split);
}

#[test]
fn mobile_keyboard_split_quick_toggle_and_suppression() {
    // 1. 宽屏（>= 600dp）：Auto <-> Off
    let mut wide_kb = sample_keyboard(wide_metrics());
    assert_eq!(wide_kb.split_config().mode, SplitMode::Auto);
    assert!(wide_kb.layout().is_split);

    assert_eq!(
        wide_kb.toggle_split_keyboard(),
        Some(ShellCommand::SetSetting {
            key: "split_mode".to_owned(),
            value: "OFF".to_owned(),
        })
    );
    assert_eq!(wide_kb.split_config().mode, SplitMode::Off);
    assert!(!wide_kb.layout().is_split);

    assert_eq!(
        wide_kb.toggle_split_keyboard(),
        Some(ShellCommand::SetSetting {
            key: "split_mode".to_owned(),
            value: "AUTO".to_owned(),
        })
    );
    assert_eq!(wide_kb.split_config().mode, SplitMode::Auto);
    assert!(wide_kb.layout().is_split);

    // 2. 窄屏（< 600dp）：Auto -> Always <-> Off
    let mut narrow_kb = sample_keyboard(narrow_metrics());
    assert!(!narrow_kb.layout().is_split);
    assert_eq!(
        narrow_kb.toggle_split_keyboard(),
        Some(ShellCommand::SetSetting {
            key: "split_mode".to_owned(),
            value: "ALWAYS".to_owned(),
        })
    );
    assert_eq!(narrow_kb.split_config().mode, SplitMode::Always);
    assert!(narrow_kb.layout().is_split);

    assert_eq!(
        narrow_kb.toggle_split_keyboard(),
        Some(ShellCommand::SetSetting {
            key: "split_mode".to_owned(),
            value: "OFF".to_owned(),
        })
    );
    assert_eq!(narrow_kb.split_config().mode, SplitMode::Off);
    assert!(!narrow_kb.layout().is_split);

    // 3. 悬浮抑制态：保持持久化配置不变、快捷切换无操作、解除抑制后立即恢复分体
    wide_kb.set_split_config(SplitConfig {
        mode: SplitMode::Auto,
        duplicate_keys: false,
        gap_percent: 250,
    });
    assert_eq!(wide_kb.split_config().gap_percent, SPLIT_GAP_PERCENT_MAX);
    wide_kb.set_split_suppressed(true);
    assert!(!wide_kb.layout().split_enabled);
    assert!(!wide_kb.layout().is_split);
    assert_eq!(wide_kb.toggle_split_keyboard(), None);
    assert_eq!(wide_kb.split_config().mode, SplitMode::Auto);

    wide_kb.set_split_suppressed(false);
    assert!(wide_kb.layout().split_enabled);
    assert!(wide_kb.layout().is_split);

    wide_kb.set_split_config(SplitConfig {
        mode: SplitMode::Always,
        duplicate_keys: true,
        gap_percent: 10,
    });
    assert_eq!(wide_kb.split_config().gap_percent, SPLIT_GAP_PERCENT_MIN);
}

#[test]
fn panel_snapshot_split_active_triggers_redraw_when_function_panel_open() {
    let mut surface = KeyboardSurface::new().expect("surface init");
    let palette = MobilePalette::from_theme_id("qingjian", false);
    let pressed = HashSet::new();
    let overlays = OverlayState::default();
    let panel = ActivePanel::functions(0);
    let top_bar = TopBar::None;
    let clipboard_data = ClipboardData::default();

    let layout_on =
        KeyboardLayout::build(KeyboardMode::Qwerty, wide_metrics(), &LayoutSpec::default());
    let layout_off = KeyboardLayout::build(
        KeyboardMode::Qwerty,
        wide_metrics(),
        &LayoutSpec {
            split_suppressed: true,
            ..LayoutSpec::default()
        },
    );

    let frame_on = static_frame(
        &layout_on,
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
    let dirty0 = surface.render(&frame_on).expect("initial panel render");
    assert_eq!(
        (dirty0.width, dirty0.height),
        (layout_on.width_px, layout_on.height_px)
    );

    // 同帧命中 PanelSnapshot 缓存
    let dirty_same = surface.render(&frame_on).expect("cached panel render");
    assert!(dirty_same.is_empty());

    // 仅翻转 split_enabled，不调用 surface.invalidate()，必须触发面板重画
    let frame_off = static_frame(
        &layout_off,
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
    let dirty_flipped = surface.render(&frame_off).expect("flipped panel render");
    assert_eq!(
        (dirty_flipped.width, dirty_flipped.height),
        (layout_off.width_px, layout_off.height_px)
    );
}

#[test]
fn c_ffi_set_split_config_roundtrip_and_null_safety() {
    let temp_dir =
        std::env::temp_dir().join(format!("qingjian-split-ffi-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&temp_dir);
    std::fs::create_dir_all(&temp_dir).expect("create temp dir");
    std::fs::write(temp_dir.join("dict.tsv"), SAMPLE_DICT).expect("write dict.tsv");

    let c_dir = CString::new(temp_dir.to_str().expect("utf8 path")).expect("cstring");
    let metrics = QjMetrics {
        width_pt: 800.0,
        height_pt: 300.0,
        scale: 2.0,
        safe_bottom_pt: 0.0,
        needs_globe_key: 0,
        full_width_punct: 1,
        height_percent: 100,
    };

    unsafe {
        // 空句柄安全保护
        qj_mobile_set_split_config(std::ptr::null_mut(), 2, 1, 100);

        let handle = qj_mobile_create(c_dir.as_ptr(), std::ptr::null(), metrics, 0);
        assert!(!handle.is_null());

        let read_a11y = |h: *mut crate::ffi::QjMobileHandle| -> Vec<serde_json::Value> {
            let mut len = 0usize;
            let ptr = qj_mobile_accessibility_json(h, &mut len);
            assert!(!ptr.is_null() && len > 0);
            let slice = std::slice::from_raw_parts(ptr, len);
            serde_json::from_slice(slice).expect("valid a11y json")
        };
        let key_bounds = |nodes: &[serde_json::Value], label: &str| -> (f64, f64) {
            let node = nodes
                .iter()
                .find(|n| n["label"].as_str() == Some(label))
                .expect("expected key node");
            (
                node["x"].as_f64().expect("x"),
                node["width"].as_f64().expect("width"),
            )
        };
        let count_label = |nodes: &[serde_json::Value], label: &str| -> usize {
            nodes
                .iter()
                .filter(|n| n["label"].as_str() == Some(label))
                .count()
        };

        let _ = qj_mobile_render(handle);
        let default_nodes = read_a11y(handle);
        assert_eq!(
            count_label(&default_nodes, "G"),
            2,
            "800pt 默认 Auto 应分体且带重复 G"
        );

        // 切 Always + 关闭重复键 + 调整中缝 140
        qj_mobile_set_split_config(handle, 2, 0, 140);
        let dirty_always = qj_mobile_render(handle);
        assert_eq!((dirty_always.width, dirty_always.height), (1600, 600));
        let always_nodes = read_a11y(handle);
        assert_eq!(count_label(&always_nodes, "G"), 1);
        let (tx, tw) = key_bounds(&always_nodes, "T");
        let (yx, _) = key_bounds(&always_nodes, "Y");
        assert!(yx - (tx + tw) > 100.0);

        // 切 Off 关闭分体
        qj_mobile_set_split_config(handle, 0, 1, 50);
        let dirty_off = qj_mobile_render(handle);
        assert_eq!((dirty_off.width, dirty_off.height), (1600, 600));
        let off_nodes = read_a11y(handle);
        assert_eq!(count_label(&off_nodes, "G"), 1);
        let (tx_off, tw_off) = key_bounds(&off_nodes, "T");
        let (yx_off, _) = key_bounds(&off_nodes, "Y");
        assert!(yx_off - (tx_off + tw_off) < 30.0);

        // 切回 Auto 恢复分体
        qj_mobile_set_split_config(handle, 1, 1, 100);
        let dirty_auto = qj_mobile_render(handle);
        assert_eq!((dirty_auto.width, dirty_auto.height), (1600, 600));
        let auto_nodes = read_a11y(handle);
        assert_eq!(count_label(&auto_nodes, "G"), 2);

        qj_mobile_destroy(handle);
    }

    let _ = std::fs::remove_dir_all(&temp_dir);
}

#[test]
fn split_layout_rebuild_cancels_held_pointers_without_misfire() {
    // 1. 800dp 英文分体态按住句号键不放，另一指点工具栏「分离键盘」切回标准布局，抬起第一指不应误发回车或错字
    let mut kb = sample_keyboard(wide_metrics());
    kb.choose_language(InputLanguage::English);
    kb.set_toolbar_csv(Some("SPLIT_KEYBOARD"));
    assert!(kb.layout().is_split);

    let (dot_x, dot_y) = find_key_center(&kb, |a| matches!(a, KeyAction::Punct { half: '.', .. }));
    let _ = kb.on_touch(TouchEvent {
        id: 1,
        phase: TouchPhase::Down,
        x: dot_x,
        y: dot_y,
        time_ms: 10,
    });
    let split_btn = kb
        .accessibility_nodes()
        .into_iter()
        .find(|n| n.label == "分离键盘")
        .expect("toolbar split button");
    let toggle_cmds = tap_at(
        &mut kb,
        2,
        split_btn.x + split_btn.width * 0.5,
        split_btn.y + split_btn.height * 0.5,
        20,
    );
    assert_eq!(
        toggle_cmds,
        vec![ShellCommand::SetSetting {
            key: "split_mode".to_owned(),
            value: "OFF".to_owned(),
        }]
    );
    assert!(!kb.layout().is_split);

    let release_dot = kb.on_touch(TouchEvent {
        id: 1,
        phase: TouchPhase::Up,
        x: dot_x,
        y: dot_y,
        time_ms: 60,
    });
    assert!(
        release_dot.commands.is_empty(),
        "切分体后抬起旧指针不应误触新布局对应下标按键: {:?}",
        release_dot.commands
    );

    // 2. 按住 H 键期间经 set_split_config 关闭重复 G/V，抬指不应按偏移后的 key_id 误发字符
    kb.set_split_config(SplitConfig {
        mode: SplitMode::Auto,
        duplicate_keys: true,
        ..SplitConfig::default()
    });
    let (hx, hy) = find_key_center(&kb, |a| matches!(a, KeyAction::Letter { ch: 'h', .. }));
    let _ = kb.on_touch(TouchEvent {
        id: 3,
        phase: TouchPhase::Down,
        x: hx,
        y: hy,
        time_ms: 100,
    });
    kb.set_split_config(SplitConfig {
        mode: SplitMode::Auto,
        duplicate_keys: false,
        ..SplitConfig::default()
    });
    let release_h_dup = kb.on_touch(TouchEvent {
        id: 3,
        phase: TouchPhase::Up,
        x: hx,
        y: hy,
        time_ms: 130,
    });
    assert!(release_h_dup.commands.is_empty());
    assert!(kb.session().preedit().is_empty());

    // 3. 按住 H 键期间经 set_split_suppressed(true) 临时抑制分体，抬指同样干净取消
    let (hx2, hy2) = find_key_center(&kb, |a| matches!(a, KeyAction::Letter { ch: 'h', .. }));
    let _ = kb.on_touch(TouchEvent {
        id: 4,
        phase: TouchPhase::Down,
        x: hx2,
        y: hy2,
        time_ms: 200,
    });
    kb.set_split_suppressed(true);
    let release_h_sup = kb.on_touch(TouchEvent {
        id: 4,
        phase: TouchPhase::Up,
        x: hx2,
        y: hy2,
        time_ms: 230,
    });
    assert!(release_h_sup.commands.is_empty());
    assert!(kb.session().preedit().is_empty());
}
