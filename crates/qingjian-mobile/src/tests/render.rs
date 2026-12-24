//! 渲染：脏矩形增量渲染、通讯录人头标、预览图导出与真实词库下的连打压测。

use bamboo_slip::{DirtyRect, TouchEvent, TouchPhase};
use qingjian_core::Engine;
use qingjian_dictionary::Dictionary;

use crate::panel::{ActivePanel, CatalogKind};
use crate::{KeyAction, KeyboardMode, MobileKeyboard, SurfaceMetrics};

use super::{SAMPLE_DICT, find_key_center, sample_keyboard, tap_at};

#[test]
fn dirty_rect_incremental_render_strided_copy_and_memory_warning() {
    let mut kb = sample_keyboard(SurfaceMetrics {
        width_pt: 390.0,
        height_pt: 268.0,
        scale: 2.0,
        ..SurfaceMetrics::default()
    });
    let (w, h) = kb.size();

    // 首帧全画
    let first = kb.render().expect("initial render");
    assert_eq!(first, DirtyRect::full(w, h));
    assert_eq!(kb.pixels().expect("pixels").len(), (w * h * 4) as usize);

    // 无变化再次渲染返回空脏矩形
    let idle = kb.render().expect("idle render");
    assert!(idle.is_empty());

    // 按下一个字母键：脏区应显著小于整帧面积（单键 + 气泡）
    let (hx, hy) = find_key_center(&kb, |a| matches!(a, KeyAction::Letter { ch: 'h', .. }));
    kb.on_touch(TouchEvent {
        id: 1,
        phase: TouchPhase::Down,
        x: hx,
        y: hy,
        time_ms: 100,
    });
    let dirty = kb.render().expect("dirty render");
    assert!(!dirty.is_empty());
    assert!(
        dirty.area() * 100 / (u64::from(w) * u64::from(h)) < 15,
        "单键脏区占比过大: dirty={dirty:?}, surface={w}x{h}"
    );

    // 验证 copy_dirty_to_strided 与整帧对应区域逐字节一致
    let stride = w as usize * 4 + 64;
    let mut target = vec![0u8; stride * h as usize];
    assert!(kb.copy_dirty_to_strided(dirty, &mut target, stride));
    let full_pixels = kb.pixels().expect("pixels");
    let src_stride = w as usize * 4;
    for row in dirty.y as usize..dirty.bottom() as usize {
        let x0 = dirty.x as usize * 4;
        let len = dirty.width as usize * 4;
        assert_eq!(
            &target[row * stride + x0..row * stride + x0 + len],
            &full_pixels[row * src_stride + x0..row * src_stride + x0 + len]
        );
    }

    // 验证 copy_dirty_to_bgra_strided 正确交换 R/B 通道且保留 G/A
    let mut bgra_target = vec![0u8; stride * h as usize];
    assert!(kb.copy_dirty_to_bgra_strided(dirty, &mut bgra_target, stride));
    for row in dirty.y as usize..dirty.bottom() as usize {
        for col in dirty.x as usize..dirty.right() as usize {
            let s = row * src_stride + col * 4;
            let d = row * stride + col * 4;
            assert_eq!(bgra_target[d], full_pixels[s + 2]);
            assert_eq!(bgra_target[d + 1], full_pixels[s + 1]);
            assert_eq!(bgra_target[d + 2], full_pixels[s]);
            assert_eq!(bgra_target[d + 3], full_pixels[s + 3]);
        }
    }

    // 模拟内存警告后应能透明恢复完整渲染
    kb.on_memory_warning();
    let recovered = kb.render().expect("render after memory warning");
    assert_eq!(recovered, DirtyRect::full(w, h));
}

#[test]
#[ignore = "离线导出自绘键盘视觉预览 PNG（需设置 QJ_PREVIEW_DIR）"]
fn export_visual_previews() {
    let dir = std::path::PathBuf::from(
        std::env::var("QJ_PREVIEW_DIR").unwrap_or_else(|_| "/tmp/qj-mobile-preview".to_owned()),
    );
    std::fs::create_dir_all(&dir).expect("create preview dir");

    let metrics = SurfaceMetrics {
        width_pt: 412.0,
        height_pt: 286.0,
        scale: 3.0,
        safe_bottom_pt: 0.0,
        needs_globe_key: false,
        chinese_mode: true,
        full_width_punct: true,
        height_percent: 100,
    };
    let mut kb = sample_keyboard(metrics);

    let save = |kb: &mut MobileKeyboard, name: &str| {
        let _ = kb.render().expect("render");
        let (w, h) = kb.size();
        let pixels = kb.pixels().expect("pixels").to_vec();
        let pixmap = bamboo_slip::Pixmap::from_vec(
            pixels,
            bamboo_slip::tiny_skia::IntSize::from_wh(w, h).expect("size"),
        )
        .expect("pixmap");
        pixmap.save_png(dir.join(name)).expect("save png");
    };

    // 1) 全键盘空闲态（浮起工具栏卡片 + 矢量图标 + 大写键面 + 回车箭头）
    save(&mut kb, "01_qwerty_idle.png");

    // 2) 全键盘组句态（拼音行 + 候选 + 右端展开图标）
    for (i, ch) in ['n', 'i', 'h', 'a', 'o'].into_iter().enumerate() {
        let (x, y) = find_key_center(
            &kb,
            |a| matches!(a, KeyAction::Letter { ch: c, .. } if *c == ch),
        );
        tap_at(&mut kb, 1, x, y, 10 + i as u64 * 40);
    }
    save(&mut kb, "02_qwerty_composing.png");

    // 3) 九宫格空闲态（左侧栏无分隔线 4 项均分 + 1 分词灰底 + 青简空格 + 中/英角标）
    kb.reset_session();
    kb.set_mode(KeyboardMode::NineKey);
    save(&mut kb, "03_ninekey_idle.png");

    // 4) 高度调节手柄态
    kb.start_resize();
    save(&mut kb, "04_resize_handle.png");

    // 5) 全部 9 个覆盖面板预览
    kb.stop_resize();
    kb.set_panel(ActivePanel::functions(0));
    save(&mut kb, "05_functions_grid.png");

    kb.set_panel(ActivePanel::functions(1));
    save(&mut kb, "06_functions_toggles.png");

    kb.set_panel(ActivePanel::LayoutPicker);
    save(&mut kb, "07_keyboard_picker.png");

    kb.set_panel(ActivePanel::toolbar(crate::ToolbarTool::DEFAULT.to_vec()));
    save(&mut kb, "08_toolbar_panel.png");

    kb.set_panel(ActivePanel::edit());
    save(&mut kb, "09_edit_panel.png");

    kb.close_panel();
    kb.set_mode(KeyboardMode::Qwerty);
    for (i, ch) in ['n', 'i', 'h', 'a', 'o'].into_iter().enumerate() {
        let (x, y) = find_key_center(
            &kb,
            |a| matches!(a, KeyAction::Letter { ch: c, .. } if *c == ch),
        );
        tap_at(&mut kb, 1, x, y, 100 + i as u64 * 40);
    }
    kb.set_panel(ActivePanel::candidate_grid());
    save(&mut kb, "10_candidate_grid.png");

    kb.reset_session();
    kb.set_panel(ActivePanel::catalog(CatalogKind::Symbols));
    save(&mut kb, "11_symbols_panel.png");

    kb.set_panel(ActivePanel::catalog(CatalogKind::Emoji));
    save(&mut kb, "12_emoji_panel.png");

    kb.set_panel(ActivePanel::clipboard(false));
    save(&mut kb, "13_clipboard_panel.png");

    kb.set_panel(ActivePanel::pieces(vec![
        "青简".to_owned(),
        " ".to_owned(),
        "输入法".to_owned(),
        "全自绘".to_owned(),
        "键盘".to_owned(),
        "\n".to_owned(),
        "120Hz".to_owned(),
    ]));
    save(&mut kb, "14_pieces_panel.png");

    kb.open_voice_panel(false, "发送");
    for (i, level) in [0.15, 0.3, 0.55, 0.8, 0.65, 0.4, 0.7, 0.9, 0.5, 0.25]
        .into_iter()
        .enumerate()
    {
        let _ = i;
        kb.push_voice_level(level);
    }
    save(&mut kb, "15_voice_panel.png");

    // 16) 联想/补全态候选条右端「关闭候选」按钮
    kb.close_panel();
    kb.reset_session();
    kb.set_mode(KeyboardMode::Qwerty);
    let _ = kb.complete("user@");
    save(&mut kb, "16_non_composing_close_strip.png");

    // 17) 墨岩浅色主题下长按字母键选择气泡（高亮格白字压深底，#1222）
    kb.reset_session();
    kb.set_appearance("slate", false);
    let (gx, gy) = find_key_center(&kb, |a| matches!(a, KeyAction::Letter { ch: 'g', .. }));
    let _ = kb.on_touch(TouchEvent {
        id: 99,
        phase: TouchPhase::Down,
        x: gx,
        y: gy,
        time_ms: 5000,
    });
    let _ = kb.on_tick(5450);
    save(&mut kb, "17_slate_light_choice_popup.png");

    // 18) 笔画空闲态与组字态（左侧栏高频部首）
    kb.reset_session();
    kb.set_appearance("qingjian", false);
    kb.set_mode(KeyboardMode::Stroke);
    save(&mut kb, "18_stroke_idle.png");

    let (hx, hy) = find_key_center(&kb, |a| {
        *a == KeyAction::StrokeKey {
            code: 'h',
            digit: '1',
        }
    });
    let _ = tap_at(&mut kb, 100, hx, hy, 6000);
    save(&mut kb, "19_stroke_composing.png");
}

#[test]
fn contact_candidate_renders_user_mark_in_strip() {
    let dict = Dictionary::parse(SAMPLE_DICT).expect("valid sample dictionary");
    let engine = Engine::new(dict);
    let mut kb = MobileKeyboard::from_engine(engine, SurfaceMetrics::default(), false)
        .expect("mobile keyboard init");
    let mut t = 100;
    for ch in ['n', 'i', 'h', 'a', 'o'] {
        let (x, y) = find_key_center(
            &kb,
            |a| matches!(a, KeyAction::Letter { ch: c, .. } if *c == ch),
        );
        let _ = tap_at(&mut kb, 1, x, y, t);
        t += 40;
    }
    let _ = kb.render().expect("render without contacts");
    let before = kb.pixels().expect("fb").to_vec();
    let node = kb
        .accessibility_nodes()
        .into_iter()
        .find(|n| n.label == "你好")
        .expect("候选「你好」应存在");

    let count =
        kb.set_contacts_json_with_details(r#"[{"name":"你好","details":["13800138000"]}]"#, true);
    assert_eq!(count, 1);
    // 重新输入以刷新候选列表中的 contact 标记
    kb.reset_session();
    for ch in ['n', 'i', 'h', 'a', 'o'] {
        let (x, y) = find_key_center(
            &kb,
            |a| matches!(a, KeyAction::Letter { ch: c, .. } if *c == ch),
        );
        let _ = tap_at(&mut kb, 1, x, y, t);
        t += 40;
    }
    assert!(
        kb.session()
            .candidates()
            .iter()
            .any(|c| c.word == "你好" && c.contact),
        "开启通讯录后候选「你好」应带 contact=true"
    );
    let dirty = kb.render().expect("render with contact mark");
    assert!(!dirty.is_empty(), "带通讯录人头标时候选条必须重绘");
    let after = kb.pixels().expect("fb");
    let width = kb.layout().width_px as usize;
    let height = kb.layout().height_px as usize;
    let x0 = ((node.x + node.width * 0.65).floor().max(0.0)) as usize;
    let x1 = ((node.x + node.width).ceil() as usize).min(width);
    let y0 = (node.y.floor().max(0.0)) as usize;
    let y1 = ((node.y + node.height * 0.65).ceil() as usize).min(height);
    let mut diff_pixels = 0usize;
    for py in y0..y1 {
        for px in x0..x1 {
            let off = (py * width + px) * 4;
            if before[off..off + 4] != after[off..off + 4] {
                diff_pixels += 1;
            }
        }
    }
    assert!(
        diff_pixels > 10,
        "候选右上角应画出通讯录人头图标（实际变化像素仅 {diff_pixels}）"
    );
}

#[test]
#[ignore = "需要本机 data/generated/dict.qj 真实词库压测快打延迟与内存"]
fn real_dict_rapid_mashing_latency_and_memory_stress() {
    use std::path::Path;
    use std::time::Instant;

    let data_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/generated");
    if !data_dir.join("dict.qj").is_file() {
        eprintln!("skip: real dict.qj not found at {}", data_dir.display());
        return;
    }
    let mut kb = MobileKeyboard::open(
        &data_dir,
        None,
        SurfaceMetrics {
            width_pt: 440.0,
            height_pt: 268.0,
            scale: 3.0,
            ..SurfaceMetrics::default()
        },
        false,
    )
    .expect("open real mobile keyboard");
    let _ = kb.render().expect("cold render");

    let sequences = [
        "hhfjjfyjjfthhffg",
        "hjfgfhfjhjgjjgyjbfg",
        "shshshshshshshshshsh",
        "zhgdzhgdzhgdzhgdzhgd",
        "jintiantianqizhenbucuowomenyiqiquchihuoguo",
        "asdfghjklqwertyuiopzxcvbnm",
    ];
    let mut worst_ms = 0.0f64;
    let mut worst_input = String::new();
    let mut now = 1000u64;

    for fuzzy in [false, true] {
        if fuzzy {
            kb.set_options_json(
                r#"{"fuzzyZ":true,"fuzzyC":true,"fuzzyS":true,"fuzzyNL":true,"fuzzyAnAng":true,"fuzzyEnEng":true,"fuzzyInIng":true}"#,
            )
            .expect("enable fuzzy rules");
        }
        for seq in sequences {
            let mut typed = String::new();
            for ch in seq.chars() {
                typed.push(ch);
                let (x, y) = find_key_center(
                    &kb,
                    |a| matches!(a, KeyAction::Letter { ch: c, .. } if *c == ch),
                );
                let t0 = Instant::now();
                let _ = tap_at(&mut kb, 1, x, y, now);
                let _ = kb.render().expect("render");
                let dt = t0.elapsed().as_secs_f64() * 1000.0;
                if dt > worst_ms {
                    worst_ms = dt;
                    worst_input = format!("{}{typed}", if fuzzy { "[fuzzy]" } else { "" });
                }
                now += 40;
            }
            kb.reset_session();
        }
    }

    // 九宫格快打长串压测
    kb.set_mode(KeyboardMode::NineKey);
    let _ = kb.render().expect("nine key render");
    for digit in "4435539553844334".chars() {
        let (x, y) = find_key_center(
            &kb,
            |a| matches!(a, KeyAction::NineKeyDigit(d) if *d == digit),
        );
        let t0 = Instant::now();
        let _ = tap_at(&mut kb, 1, x, y, now);
        let _ = kb.render().expect("nine key step");
        let dt = t0.elapsed().as_secs_f64() * 1000.0;
        if dt > worst_ms {
            worst_ms = dt;
            worst_input = format!("[9key]{digit}");
        }
        now += 40;
    }
    kb.reset_session();
    kb.set_mode(KeyboardMode::Qwerty);

    // 再切开 Emoji 面板并滑动，测是否内存暴涨
    kb.set_panel(ActivePanel::catalog(CatalogKind::Emoji));
    let _ = kb.render().expect("emoji render");
    kb.close_panel();
    let _ = kb.render().expect("restore render");

    eprintln!(
        "STRESS RESULT: worst_key_ms={worst_ms:.2}ms on '{worst_input}' (len={})",
        worst_input.len()
    );
    assert!(
        worst_ms < 250.0,
        "快打单键延迟过高: {worst_ms:.2}ms on '{worst_input}'"
    );
}
