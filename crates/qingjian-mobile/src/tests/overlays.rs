//! 共享自绘浮层单测：剪贴板缩略图低内存缓存、全屏图片预览、顶部轻提示条、验证码胶囊与同步霓虹灯。

use std::ffi::CString;

use bamboo_slip::tiny_skia::PremultipliedColorU8;
use bamboo_slip::{Pixmap, TouchEvent, TouchPhase};

use super::{sample_keyboard, tap_at};
use crate::ffi::{
    QjMetrics, qj_mobile_clip_thumb_cache_count, qj_mobile_close_image_preview, qj_mobile_create,
    qj_mobile_destroy, qj_mobile_has_image_preview, qj_mobile_has_notice, qj_mobile_hide_notice,
    qj_mobile_hide_otp, qj_mobile_open_image_preview, qj_mobile_render, qj_mobile_show_notice,
    qj_mobile_show_otp, qj_mobile_trigger_sync_neon,
};
use crate::overlays::image_cache::ImageCache;
use crate::overlays::neon::closing_strength;
use crate::panel::{ActivePanel, CatalogKind};
use crate::{ShellCommand, SurfaceMetrics};

/// 生成一张上半纯红、下半纯蓝的真实 PNG 文件，用于验证解码方向与降采样。
fn write_two_tone_png(path: &std::path::Path, width: u32, height: u32) {
    let mut pixmap = Pixmap::new(width, height).expect("pixmap alloc");
    let red = PremultipliedColorU8::from_rgba(255, 0, 0, 255).unwrap();
    let blue = PremultipliedColorU8::from_rgba(0, 0, 255, 255).unwrap();
    let pixels = pixmap.pixels_mut();
    for y in 0..height {
        let color = if y < height / 2 { red } else { blue };
        for x in 0..width {
            pixels[(y * width + x) as usize] = color;
        }
    }
    pixmap.save_png(path).expect("save png");
}

#[test]
fn image_cache_downsamples_upright_and_respects_bounds() {
    let dir = std::env::temp_dir().join(format!("qj_overlay_img_{}", std::process::id()));
    let _ = std::fs::create_dir_all(&dir);
    let img_path = dir.join("two_tone.png");
    write_two_tone_png(&img_path, 400, 300);

    let mut cache = ImageCache::new();
    let thumb = cache
        .get_thumbnail(img_path.to_str().unwrap(), 120)
        .expect("decoded thumbnail");
    assert!(thumb.width().max(thumb.height()) <= 128);
    assert!(thumb.width() > thumb.height());
    // 顶部一行应为红色、底部一行应为蓝色，确认坐标系正向未倒置
    let top_px = thumb.pixels()[thumb.width() as usize / 2];
    let bot_px = thumb.pixels()[thumb.pixels().len() - thumb.width() as usize / 2];
    assert!(top_px.red() > 200 && top_px.blue() < 50, "top={top_px:?}");
    assert!(bot_px.blue() > 200 && bot_px.red() < 50, "bot={bot_px:?}");

    assert_eq!(cache.thumbnail_count(), 1);
    assert!(cache.thumbnail_bytes() > 0);
    cache.clear_thumbnails();
    assert_eq!(cache.thumbnail_count(), 0);
    assert_eq!(cache.thumbnail_bytes(), 0);

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn image_preview_buttons_and_cache_release() {
    let dir = std::env::temp_dir().join(format!("qj_overlay_prev_{}", std::process::id()));
    let _ = std::fs::create_dir_all(&dir);
    let img_path = dir.join("sample.png");
    write_two_tone_png(&img_path, 320, 240);
    let path_str = img_path.to_str().unwrap().to_owned();

    let mut kb = sample_keyboard(SurfaceMetrics::default());
    let _ = kb.render().unwrap();
    assert!(kb.open_image_preview(&path_str));
    assert!(kb.has_image_preview());
    let dirty = kb.render().unwrap();
    assert!(!dirty.is_empty());
    assert!(kb.overlay_image_cache_stats().2);

    let (w, h) = kb.size();
    let bar_y = h as f32 - 20.0 * kb.layout().scale;
    // 中间按钮：保存相册（发 SaveImage，不关闭预览）
    let cmds = tap_at(&mut kb, 1, w as f32 * 0.5, bar_y, 100);
    assert_eq!(cmds, vec![ShellCommand::SaveImage(path_str.clone())]);
    assert!(kb.has_image_preview());

    // 右侧主按钮：发送 / 复制图片（发 CommitImage 并关闭预览与释放位图缓存）
    let cmds = tap_at(&mut kb, 2, w as f32 * 0.85, bar_y, 200);
    assert_eq!(cmds, vec![ShellCommand::CommitImage(path_str)]);
    assert!(!kb.has_image_preview());
    assert!(!kb.overlay_image_cache_stats().2);

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn notice_renders_strip_dirty_expires_and_fires_action() {
    let mut kb = sample_keyboard(SurfaceMetrics::default());
    let _ = kb.render().unwrap();

    let next = kb.show_notice("请先配置云端服务", "cloud_settings", 5000, 1000);
    assert_eq!(next, Some(5000));
    assert!(kb.has_notice());

    // 仅脏候选条区域，不触发整帧重画
    let dirty = kb.render().unwrap();
    let strip = kb.layout().strip_dirty_rect();
    assert_eq!(dirty, strip);

    // 点击提示条触发 NoticeAction 并收起
    let cx = kb.layout().width_px as f32 * 0.5;
    let cy = kb.layout().strip_top_px() + kb.layout().strip_height_px * 0.5;
    let cmds = tap_at(&mut kb, 3, cx, cy, 1200);
    assert_eq!(
        cmds,
        vec![ShellCommand::NoticeAction("cloud_settings".to_owned())]
    );
    assert!(!kb.has_notice());

    // 定时自动过期
    let _ = kb.show_notice("已保存到相册", "", 2500, 2000);
    let tick_before = kb.on_tick(4000);
    assert!(kb.has_notice());
    assert!(!tick_before.needs_render);
    let tick_after = kb.on_tick(4500);
    assert!(!kb.has_notice());
    assert!(tick_after.needs_render);
}

#[test]
fn otp_chip_commits_and_dismisses() {
    let mut kb = sample_keyboard(SurfaceMetrics::default());
    let _ = kb.render().unwrap();

    let next = kb.show_otp_suggestion("618293", 120_000, 100);
    assert_eq!(next, Some(120_000));
    assert!(kb.has_otp_suggestion());
    let dirty = kb.render().unwrap();
    assert_eq!(dirty, kb.layout().strip_dirty_rect());

    // 点击居中主体：上屏验证码并通知宿主已消费
    let cx = kb.layout().width_px as f32 * 0.45;
    let cy = kb.layout().strip_top_px() + kb.layout().strip_height_px * 0.5;
    let cmds = tap_at(&mut kb, 4, cx, cy, 200);
    assert_eq!(
        cmds,
        vec![
            ShellCommand::CommitText("618293".to_owned()),
            ShellCommand::OtpConsumed("618293".to_owned()),
        ]
    );
    assert!(!kb.has_otp_suggestion());

    // 再次展示，点击键盘下方键区自动隐藏验证码胶囊
    let _ = kb.show_otp_suggestion("123456", 120_000, 300);
    let _ = kb.on_touch(TouchEvent {
        id: 5,
        phase: TouchPhase::Down,
        x: kb.layout().width_px as f32 * 0.5,
        y: kb.layout().height_px as f32 * 0.7,
        time_ms: 350,
    });
    assert!(!kb.has_otp_suggestion());
}

#[test]
fn sync_neon_lifecycle_and_failure_double_flash() {
    let mut kb = sample_keyboard(SurfaceMetrics::default());
    let _ = kb.render().unwrap();

    let (need_render, next) = kb.trigger_sync_neon("started", 0, true, 1000);
    assert!(need_render);
    assert_eq!(next, Some(33));
    assert!(kb.is_sync_neon_active());
    assert!(!kb.render().unwrap().is_empty());

    let _ = kb.trigger_sync_neon("progress", 2_000_000, true, 1100);
    let _ = kb.trigger_sync_neon("finished", 0, true, 1200);
    // 未满 MIN_FLOW_MS (600ms) 仍处于流动中
    let _ = kb.on_tick(1500);
    assert!(kb.is_sync_neon_active());
    // 满 600ms 后进入收起并经过 550ms 淡出回空闲
    let _ = kb.on_tick(1700);
    assert!(kb.is_sync_neon_active());
    let done = kb.on_tick(2400);
    assert!(!kb.is_sync_neon_active());
    assert!(done.needs_render);

    // 失败收起满足双闪（0.25 与 0.75 亮，0.0 / 0.5 / 1.0 暗）
    assert!(closing_strength(0.0, false) < 0.01);
    assert!(closing_strength(0.25, false) > 0.9);
    assert!(closing_strength(0.5, false) < 0.01);
    assert!(closing_strength(0.75, false) > 0.6);
    assert!(closing_strength(1.0, false) < 0.01);
}

#[test]
fn ffi_overlay_exports_roundtrip() {
    let dir = std::env::temp_dir().join(format!("qj_ffi_overlays_{}", std::process::id()));
    let _ = std::fs::create_dir_all(&dir);
    std::fs::write(dir.join("dict.tsv"), "你好\tni hao\t10000\n").unwrap();
    let img_path = dir.join("ffi.png");
    write_two_tone_png(&img_path, 160, 120);

    let data_c = CString::new(dir.to_str().unwrap()).unwrap();
    let img_c = CString::new(img_path.to_str().unwrap()).unwrap();
    let msg_c = CString::new("测试提示").unwrap();
    let act_c = CString::new("").unwrap();
    let code_c = CString::new("884812").unwrap();
    let phase_start = CString::new("started").unwrap();
    let phase_stop = CString::new("stop").unwrap();

    unsafe {
        let handle = qj_mobile_create(
            data_c.as_ptr(),
            data_c.as_ptr(),
            QjMetrics {
                width_pt: 390.0,
                height_pt: 260.0,
                scale: 2.0,
                safe_bottom_pt: 0.0,
                needs_globe_key: 1,
                full_width_punct: 1,
                height_percent: 100,
            },
            0,
        );
        assert!(!handle.is_null());

        assert!(qj_mobile_show_notice(handle, msg_c.as_ptr(), act_c.as_ptr(), 3000, 100) > 0);
        assert_eq!(qj_mobile_has_notice(handle), 1);
        assert_eq!(qj_mobile_hide_notice(handle), 1);
        assert_eq!(qj_mobile_has_notice(handle), 0);

        assert!(qj_mobile_show_otp(handle, code_c.as_ptr(), 60_000, 100) > 0);
        assert_eq!(qj_mobile_hide_otp(handle), 1);

        assert!(qj_mobile_trigger_sync_neon(handle, phase_start.as_ptr(), 0, 1, 100) > 0);
        assert_eq!(
            qj_mobile_trigger_sync_neon(handle, phase_stop.as_ptr(), 0, 1, 150),
            0
        );

        assert_eq!(qj_mobile_open_image_preview(handle, img_c.as_ptr()), 1);
        assert_eq!(qj_mobile_has_image_preview(handle), 1);
        let dirty = qj_mobile_render(handle);
        assert!(dirty.width > 0 && dirty.height > 0);
        assert_eq!(qj_mobile_close_image_preview(handle), 1);
        assert_eq!(qj_mobile_has_image_preview(handle), 0);
        assert_eq!(qj_mobile_clip_thumb_cache_count(handle), 0);

        qj_mobile_destroy(handle);
    }

    let _ = std::fs::remove_dir_all(&dir);
}

fn touch(id: u64, phase: TouchPhase, x: f32, y: f32, time_ms: u64) -> TouchEvent {
    TouchEvent {
        id,
        phase,
        x,
        y,
        time_ms,
    }
}

/// 候选条中央。
fn strip_center(kb: &crate::MobileKeyboard) -> (f32, f32) {
    let layout = kb.layout();
    (
        layout.width_px as f32 * 0.5,
        layout.strip_top_px() + layout.strip_height_px * 0.5,
    )
}

/// 某个字母键的中心。
fn key_center(kb: &crate::MobileKeyboard, label: &str) -> (f32, f32) {
    let key = kb
        .layout()
        .keys
        .iter()
        .find(|k| k.label.eq_ignore_ascii_case(label))
        .expect("key");
    (key.x + key.width * 0.5, key.y + key.height * 0.5)
}

/// 长按弹出肤色气泡的那一次定时不能丢掉灯的预约，否则灯停在亮着的那一帧。
#[test]
fn neon_keeps_ticking_through_long_press() {
    let mut kb = sample_keyboard(SurfaceMetrics::default());
    let (w, h) = (kb.layout().width_px as f32, kb.layout().height_px as f32);
    let mut now = 1000;
    let _ = kb.trigger_sync_neon("started", 0, true, now);
    for category_index in 0..8 {
        let mut panel = ActivePanel::catalog(CatalogKind::Emoji);
        if let ActivePanel::Catalog { category_idx, .. } = &mut panel {
            *category_idx = category_index;
        }
        kb.set_panel(panel);
        let _ = kb.render().unwrap();
        for cell in 0..24 {
            let x = w * (0.2 + 0.1 * (cell % 6) as f32);
            let y = h * (0.35 + 0.12 * (cell / 6) as f32);
            now += 10;
            let _ = kb.trigger_sync_neon("progress", 0, true, now);
            let _ = kb.on_touch(touch(1, TouchPhase::Down, x, y, now));
            now += 400;
            let ticked = kb.on_tick(now);
            if kb.choice_popup().is_some() {
                assert!(ticked.next_tick_ms.is_some_and(|ms| ms <= 33));
                return;
            }
            let _ = kb.on_touch(touch(1, TouchPhase::Cancel, x, y, now));
        }
    }
    panic!("没有找到带肤色变体的表情");
}

/// 提示条的预约不能顶掉正在流动的灯：宿主只留一个定时器。
#[test]
fn notice_does_not_delay_running_neon() {
    let mut kb = sample_keyboard(SurfaceMetrics::default());
    let _ = kb.trigger_sync_neon("started", 0, true, 1000);
    assert_eq!(kb.show_notice("已保存到相册", "", 2500, 1010), Some(33));
}

/// 按到键盘上就收起提示条，这一下照常打字。
#[test]
fn typing_dismisses_notice_and_still_types() {
    let mut kb = sample_keyboard(SurfaceMetrics::default());
    let _ = kb.render().unwrap();
    let _ = kb.show_notice("已降权", "", 2500, 100);
    let (x, y) = key_center(&kb, "n");
    let down = kb.on_touch(touch(1, TouchPhase::Down, x, y, 200));
    assert!(!kb.has_notice());
    assert!(down.needs_render);
    let _ = kb.on_touch(touch(1, TouchPhase::Up, x, y, 240));
    assert_eq!(kb.preedit(), "n");
}

/// 候选条上弹提示时展开键仍能点：降权之后常常接着去展开里找别的词。
#[test]
fn notice_keeps_expand_button_usable() {
    let mut kb = sample_keyboard(SurfaceMetrics::default());
    let (x, y) = key_center(&kb, "n");
    let _ = tap_at(&mut kb, 1, x, y, 100);
    assert!(!kb.session().candidates().is_empty());
    let _ = kb.show_notice("已降权", "", 2500, 200);
    let (ex, ey, ew, eh) = crate::panel::expand_button_rect(kb.layout());
    let _ = tap_at(&mut kb, 2, ex + ew * 0.5, ey + eh * 0.5, 300);
    assert!(matches!(
        kb.active_panel(),
        ActivePanel::CandidateGrid { .. }
    ));
}

/// 一根手指按着提示条时，另一根手指的抬起仍归键盘。
#[test]
fn notice_press_leaves_other_fingers_to_keyboard() {
    let mut kb = sample_keyboard(SurfaceMetrics::default());
    let (kx, ky) = key_center(&kb, "n");
    let _ = kb.on_touch(touch(1, TouchPhase::Down, kx, ky, 100));
    let _ = kb.show_notice("提示", "", 2500, 110);
    let (sx, sy) = strip_center(&kb);
    let _ = kb.on_touch(touch(2, TouchPhase::Down, sx, sy, 120));
    let _ = kb.on_touch(touch(1, TouchPhase::Up, kx, ky, 140));
    assert_eq!(kb.preedit(), "n");
    assert!(kb.has_notice());
    let _ = kb.on_touch(touch(2, TouchPhase::Up, sx, sy, 160));
    assert!(!kb.has_notice());
}

/// 预览只听第一根手指，其他手指抬起不会把它关掉。
#[test]
fn preview_ignores_other_fingers() {
    let mut kb = sample_keyboard(SurfaceMetrics::default());
    assert!(kb.open_image_preview("/nonexistent/a.png"));
    let _ = kb.on_touch(touch(7, TouchPhase::Up, 40.0, 40.0, 100));
    assert!(kb.has_image_preview());
    let _ = kb.on_touch(touch(1, TouchPhase::Down, 40.0, 40.0, 200));
    let _ = kb.on_touch(touch(1, TouchPhase::Up, 40.0, 40.0, 220));
    assert!(!kb.has_image_preview());
}

/// 预览盖住整个键盘时只朗读它的按钮，提示条盖住候选条时不朗读底下的工具。
#[test]
fn covered_nodes_are_not_read_out() {
    let mut kb = sample_keyboard(SurfaceMetrics::default());
    let _ = kb.show_notice("请先配置", "cloud", 5000, 100);
    let nodes = kb.accessibility_nodes();
    let strip_bottom = kb.layout().strip_bottom_px();
    let in_strip: Vec<_> = nodes
        .iter()
        .filter(|n| n.y + n.height * 0.5 < strip_bottom)
        .map(|n| n.label.as_str())
        .collect();
    assert_eq!(in_strip, ["请先配置"]);
    assert!(kb.hide_notice());
    assert!(kb.open_image_preview("/nonexistent/a.png"));
    let labels: Vec<_> = kb
        .accessibility_nodes()
        .into_iter()
        .map(|n| n.label)
        .collect();
    assert_eq!(labels.len(), 3);
    assert_eq!(labels[..2], ["返回", "保存相册"]);
}

/// 格式按内容认：扩展名写成 `.png` 的 GIF 也能出缩略图；认不出的不反复读盘。
#[test]
fn image_format_follows_content_not_extension() {
    let dir = std::env::temp_dir().join(format!("qj_overlay_fmt_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    // 1x1 的 GIF
    const GIF: &[u8] = b"GIF89a\x01\x00\x01\x00\x80\x00\x00\xff\x00\x00\x00\x00\x00\x2c\x00\x00\x00\x00\x01\x00\x01\x00\x00\x02\x02\x44\x01\x00\x3b";
    let gif = dir.join("gif_as.png");
    std::fs::write(&gif, GIF).unwrap();
    let bad = dir.join("bad.png");
    std::fs::write(&bad, b"not an image").unwrap();

    let mut cache = ImageCache::new();
    assert!(cache.get_thumbnail(gif.to_str().unwrap(), 96).is_some());
    assert!(cache.get_preview(bad.to_str().unwrap(), 320).is_none());
    // 换成好图后同一路径仍按失败处理，说明没有再读盘
    std::fs::write(&bad, GIF).unwrap();
    assert!(cache.get_preview(bad.to_str().unwrap(), 320).is_none());
    std::fs::remove_dir_all(&dir).unwrap();
}

/// 灯流动时每帧整张重画的耗时。`cargo test --release -p qingjian-mobile neon_frame_cost -- --ignored --nocapture`
#[test]
#[ignore = "手动量耗时"]
fn neon_frame_cost() {
    for panel in [false, true] {
        let mut kb = sample_keyboard(SurfaceMetrics {
            width_pt: 412.0,
            height_pt: 280.0,
            scale: 3.5,
            ..SurfaceMetrics::default()
        });
        if panel {
            kb.set_panel(crate::ActivePanel::catalog(
                crate::panel::CatalogKind::Emoji,
            ));
        }
        let _ = kb.render().unwrap();
        let _ = kb.trigger_sync_neon("started", 0, true, 1000);
        let start = std::time::Instant::now();
        for i in 1..=100 {
            let _ = kb.on_tick(1000 + i * 33);
            let _ = kb.render().unwrap();
        }
        println!("panel={panel} {:?}/frame", start.elapsed() / 100);
    }
}
