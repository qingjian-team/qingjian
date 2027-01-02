//! 分体键盘可定制工具栏、功能面板宫格、快捷切换状态机与渲染快照测试。

use bamboo_slip::{Canvas, FontLibrary, TextPainter, TouchEvent, TouchPhase};

use crate::panel::chrome::content_card_rect;
use crate::panel::{
    ActivePanel, FunctionFeature, PanelHit, QuickToggles, ToolbarAction, ToolbarTool,
    draw_functions_panel, functions_accessibility_nodes, hit_functions_panel, toolbar_buttons_for,
};
use crate::{
    InputLanguage, KeyAction, KeyboardLayout, KeyboardMode, KeyboardSurface, LayoutSpec,
    MobilePalette, SPLIT_GAP_PERCENT_MAX, SPLIT_GAP_PERCENT_MIN, STRIP_HEIGHT_PT, ShellCommand,
    SplitConfig, SplitMode, SurfaceMetrics,
};

use super::super::{find_key_center, sample_keyboard, tap_at};
use super::{narrow_metrics, render_static, split_auto_config, split_auto_spec, wide_metrics};

fn has_brand_pixel_in_rect(
    pixels: &[u8],
    stride_px: usize,
    palette: &MobilePalette,
    x0: usize,
    y0: usize,
    x1: usize,
    y1: usize,
) -> bool {
    let (br, bg, bb) = (
        palette.brand.r as i32,
        palette.brand.g as i32,
        palette.brand.b as i32,
    );
    (y0..y1).any(|y| {
        (x0..x1).any(|x| {
            let off = (y * stride_px + x) * 4;
            (pixels[off] as i32 - br).abs() <= 18
                && (pixels[off + 1] as i32 - bg).abs() <= 18
                && (pixels[off + 2] as i32 - bb).abs() <= 18
        })
    })
}

#[test]
fn toolbar_split_tool_csv_active_highlight_and_tap_action() {
    assert_eq!(ToolbarTool::ALL.len(), 12);
    assert!(ToolbarTool::ALL.contains(&ToolbarTool::SplitKeyboard));
    assert!(!ToolbarTool::DEFAULT.contains(&ToolbarTool::SplitKeyboard));
    assert_eq!(
        ToolbarTool::from_key("SPLIT_KEYBOARD"),
        Some(ToolbarTool::SplitKeyboard)
    );
    assert_eq!(
        ToolbarTool::SplitKeyboard.to_action(),
        ToolbarAction::ToggleSplitKeyboard
    );
    let csv = ToolbarTool::format_csv(&[ToolbarTool::Emoji, ToolbarTool::SplitKeyboard]);
    assert_eq!(
        ToolbarTool::parse_csv(Some(&csv)),
        vec![ToolbarTool::Emoji, ToolbarTool::SplitKeyboard]
    );

    // 1. active 状态跟随 layout.split_enabled（含 suppressed）
    let tools = [ToolbarTool::SplitKeyboard];
    let wide_on = KeyboardLayout::build(KeyboardMode::Numeric, wide_metrics(), &split_auto_spec());
    let wide_off = KeyboardLayout::build(
        KeyboardMode::Numeric,
        wide_metrics(),
        &LayoutSpec::default(),
    );
    let wide_suppressed = KeyboardLayout::build(
        KeyboardMode::Numeric,
        wide_metrics(),
        &LayoutSpec {
            split_suppressed: true,
            ..split_auto_spec()
        },
    );
    let find_btn = |layout: &KeyboardLayout| {
        toolbar_buttons_for(layout, &tools, false, 0.0)
            .0
            .into_iter()
            .find(|b| b.action == ToolbarAction::ToggleSplitKeyboard)
            .expect("split toolbar button")
    };
    let btn_on = find_btn(&wide_on);
    assert!(btn_on.active && !find_btn(&wide_off).active && !find_btn(&wide_suppressed).active);

    // 2. 用 Numeric 模式隔离验证 StripSnapshot.split_active 触发增量重画与品牌色高亮
    let mut surface = KeyboardSurface::new().expect("surface init");
    let palette = MobilePalette::from_theme_id("qingjian", false);
    let panel = ActivePanel::None;
    let _ = render_static(&mut surface, &wide_on, &palette, &panel, &tools, 1.0);
    let stride_px = wide_on.width_px as usize;
    let (x0, x1) = (
        btn_on.x.ceil() as usize,
        (btn_on.x + btn_on.width).floor() as usize,
    );
    let (y0, y1) = (
        btn_on.y.ceil() as usize,
        (btn_on.y + btn_on.height).floor() as usize,
    );
    assert!(has_brand_pixel_in_rect(
        surface.pixels().expect("pixels"),
        stride_px,
        &palette,
        x0,
        y0,
        x1,
        y1,
    ));

    let dirty_strip = render_static(&mut surface, &wide_off, &palette, &panel, &tools, 1.0);
    assert!(!dirty_strip.is_empty() && dirty_strip.height < wide_off.height_px);
    assert!(!has_brand_pixel_in_rect(
        surface.pixels().expect("pixels"),
        stride_px,
        &palette,
        x0,
        y0,
        x1,
        y1,
    ));

    // 3. 默认宽屏不主动分体；开启 Auto 后点按工具栏「分离键盘」发出 SetSetting 并同步更新无障碍 active
    let mut kb = sample_keyboard(wide_metrics());
    assert!(!kb.layout().split_enabled && !kb.layout().is_split);
    kb.set_split_config(split_auto_config());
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
    assert!(
        !kb.accessibility_nodes()
            .into_iter()
            .find(|n| n.label == "分离键盘")
            .expect("split node after toggle")
            .active
    );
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

    // 4 组代表尺寸覆盖全部排布分支（5×2、4×3 紧凑 70%、6×2 宽卡、1280×150%）
    for (width_pt, height_pct) in [
        (360.0_f32, 70_u16),
        (432.0, 100),
        (800.0, 100),
        (1280.0, 150),
    ] {
        let metrics = SurfaceMetrics {
            width_pt,
            height_pt: STRIP_HEIGHT_PT + 216.0 * (f32::from(height_pct) / 100.0),
            scale: 2.0,
            needs_globe_key: false,
            height_percent: height_pct,
            ..SurfaceMetrics::default()
        };
        let layout = KeyboardLayout::build(KeyboardMode::Qwerty, metrics, &split_auto_spec());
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
            let cell_nodes = &functions_accessibility_nodes(&layout, 0, false, toggles)[4..];
            assert_eq!(cell_nodes.len(), expected.len());

            let expected_cols = if !show_game {
                5
            } else if card.w / layout.scale >= 432.0 {
                6
            } else {
                4
            };
            let first_y = cell_nodes[0].y;
            let actual_cols = cell_nodes
                .iter()
                .take_while(|n| (n.y - first_y).abs() < 0.5)
                .count();
            assert_eq!(actual_cols, expected_cols);

            for (i, (node, &(feat, label))) in cell_nodes.iter().zip(expected).enumerate() {
                assert_eq!(node.label, label);
                assert!(
                    node.x >= card.x - 0.5
                        && node.y >= card.y - 0.5
                        && node.x + node.width <= card.x + card.w + 0.5
                        && node.y + node.height <= card.y + card.h + 0.5
                );
                if feat == FunctionFeature::SplitKeyboard {
                    assert_eq!(node.active, layout.split_enabled);
                }
                assert_eq!(
                    hit_functions_panel(
                        &layout,
                        0,
                        show_game,
                        node.x + node.width * 0.5,
                        node.y + node.height * 0.5,
                    ),
                    Some(PanelHit::RunFunction(feat))
                );
                for other in &cell_nodes[i + 1..] {
                    assert!(
                        node.x + node.width <= other.x + 0.5
                            || other.x + other.width <= node.x + 0.5
                            || node.y + node.height <= other.y + 0.5
                            || other.y + other.height <= node.y + 0.5
                    );
                }
            }
        }
    }

    // 紧凑 360dp / 70% 高度 + 11 项亮起徽章绘制不崩溃
    let compact_layout = KeyboardLayout::build(
        KeyboardMode::Qwerty,
        SurfaceMetrics {
            width_pt: 360.0,
            height_pt: STRIP_HEIGHT_PT + 216.0 * 0.7,
            scale: 2.0,
            height_percent: 70,
            ..SurfaceMetrics::default()
        },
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

    // 端到端：在功能面板点按「分离键盘」切换模式、发 SetSetting 并立即收起面板
    let mut kb = sample_keyboard(wide_metrics());
    kb.set_split_config(split_auto_config());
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
    assert!(!kb.layout().is_split);
}

#[test]
fn mobile_keyboard_split_suppression_narrow_toggle_and_panel_snapshot() {
    // 1. 窄屏快捷切换（Off -> Always）
    let mut narrow_kb = sample_keyboard(narrow_metrics());
    assert!(!narrow_kb.layout().is_split);
    assert_eq!(
        narrow_kb.toggle_split_keyboard(),
        Some(ShellCommand::SetSetting {
            key: "split_mode".to_owned(),
            value: "ALWAYS".to_owned(),
        })
    );
    assert!(narrow_kb.layout().is_split);

    // 2. 宽屏悬浮抑制态：保持持久化配置不变、快捷切换无操作、解除抑制后恢复，以及中缝限幅
    let mut wide_kb = sample_keyboard(wide_metrics());
    wide_kb.set_split_config(SplitConfig {
        mode: SplitMode::Auto,
        duplicate_keys: false,
        gap_percent: 250,
    });
    assert_eq!(wide_kb.split_config().gap_percent, SPLIT_GAP_PERCENT_MAX);
    wide_kb.set_split_suppressed(true);
    assert!(!wide_kb.layout().split_enabled && !wide_kb.layout().is_split);
    assert_eq!(wide_kb.toggle_split_keyboard(), None);
    assert_eq!(wide_kb.split_config().mode, SplitMode::Auto);

    wide_kb.set_split_suppressed(false);
    assert!(wide_kb.layout().split_enabled && wide_kb.layout().is_split);
    wide_kb.set_split_config(SplitConfig {
        mode: SplitMode::Always,
        duplicate_keys: true,
        gap_percent: 10,
    });
    assert_eq!(wide_kb.split_config().gap_percent, SPLIT_GAP_PERCENT_MIN);

    // 3. 功能面板打开时，仅翻转 split_enabled 必须触发 PanelSnapshot 重画
    let mut surface = KeyboardSurface::new().expect("surface init");
    let palette = MobilePalette::from_theme_id("qingjian", false);
    let panel = ActivePanel::functions(0);
    let layout_on = KeyboardLayout::build(KeyboardMode::Qwerty, wide_metrics(), &split_auto_spec());
    let layout_off = KeyboardLayout::build(
        KeyboardMode::Qwerty,
        wide_metrics(),
        &LayoutSpec {
            split_suppressed: true,
            ..split_auto_spec()
        },
    );
    let _ = render_static(
        &mut surface,
        &layout_on,
        &palette,
        &panel,
        &ToolbarTool::DEFAULT,
        1.0,
    );
    assert!(
        render_static(
            &mut surface,
            &layout_on,
            &palette,
            &panel,
            &ToolbarTool::DEFAULT,
            1.0,
        )
        .is_empty()
    );
    let flipped = render_static(
        &mut surface,
        &layout_off,
        &palette,
        &panel,
        &ToolbarTool::DEFAULT,
        1.0,
    );
    assert_eq!(
        (flipped.width, flipped.height),
        (layout_off.width_px, layout_off.height_px)
    );
}

#[test]
fn split_layout_rebuild_cancels_held_pointers_without_misfire() {
    let mut kb = sample_keyboard(wide_metrics());
    kb.set_split_config(split_auto_config());
    kb.choose_language(InputLanguage::English);
    kb.set_toolbar_csv(Some("SPLIT_KEYBOARD"));

    let assert_cancels_on =
        |kb: &mut crate::MobileKeyboard,
         pointer_id: u64,
         pred: fn(&KeyAction) -> bool,
         trigger: &dyn Fn(&mut crate::MobileKeyboard)| {
            let (kx, ky) = find_key_center(kb, pred);
            let _ = kb.on_touch(TouchEvent {
                id: pointer_id,
                phase: TouchPhase::Down,
                x: kx,
                y: ky,
                time_ms: pointer_id * 100,
            });
            trigger(kb);
            let up = kb.on_touch(TouchEvent {
                id: pointer_id,
                phase: TouchPhase::Up,
                x: kx,
                y: ky,
                time_ms: pointer_id * 100 + 40,
            });
            assert!(
                up.commands.is_empty(),
                "重建分体后抬指不应误触: {:?}",
                up.commands
            );
            assert!(kb.session().preedit().is_empty());
        };

    // 1. 按住句号时另一指点工具栏关闭分体
    assert_cancels_on(
        &mut kb,
        1,
        |a| matches!(a, KeyAction::Punct { half: '.', .. }),
        &|kb| {
            let btn = kb
                .accessibility_nodes()
                .into_iter()
                .find(|n| n.label == "分离键盘")
                .expect("toolbar split button");
            let cmds = tap_at(
                kb,
                2,
                btn.x + btn.width * 0.5,
                btn.y + btn.height * 0.5,
                110,
            );
            assert_eq!(cmds.len(), 1);
            assert!(!kb.layout().is_split);
        },
    );

    // 2. 按住 H 时经 set_split_config 关闭重复 G/V
    kb.set_split_config(split_auto_config());
    assert_cancels_on(
        &mut kb,
        3,
        |a| matches!(a, KeyAction::Letter { ch: 'h', .. }),
        &|kb| {
            kb.set_split_config(SplitConfig {
                duplicate_keys: false,
                ..split_auto_config()
            });
        },
    );

    // 3. 按住 H 时经 set_split_suppressed 抑制分体
    assert_cancels_on(
        &mut kb,
        4,
        |a| matches!(a, KeyAction::Letter { ch: 'h', .. }),
        &|kb| kb.set_split_suppressed(true),
    );
}
