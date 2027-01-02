//! C 出口：句柄生命周期、零拷贝视图、iOS 专用接口与验证码识别。

use std::ffi::CString;

use crate::ffi::{
    QjCommandKind, QjMetrics, QjTouchPhase, qj_mobile_accessibility_json,
    qj_mobile_copy_dirty_strided, qj_mobile_create, qj_mobile_destroy, qj_mobile_frame_view,
    qj_mobile_memory_warning, qj_mobile_next_command, qj_mobile_render, qj_mobile_set_split_config,
    qj_mobile_touch,
};

use super::SAMPLE_DICT;

#[test]
fn c_ffi_lifecycle_and_zero_copy_view() {
    let temp_dir =
        std::env::temp_dir().join(format!("qingjian-mobile-ffi-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&temp_dir);
    std::fs::create_dir_all(&temp_dir).expect("create temp dir");
    std::fs::write(temp_dir.join("dict.tsv"), SAMPLE_DICT).expect("write dict.tsv");

    let c_dir = CString::new(temp_dir.to_str().expect("utf8 path")).expect("cstring");
    let metrics = QjMetrics {
        width_pt: 390.0,
        height_pt: 268.0,
        scale: 2.0,
        safe_bottom_pt: 0.0,
        needs_globe_key: 1,
        full_width_punct: 1,
        height_percent: 100,
    };

    unsafe {
        let handle = qj_mobile_create(c_dir.as_ptr(), std::ptr::null(), metrics, 0);
        assert!(!handle.is_null());

        let dirty = qj_mobile_render(handle);
        assert_eq!(dirty.width, 780);
        assert_eq!(dirty.height, 536);

        let view = qj_mobile_frame_view(handle);
        assert!(!view.pixels.is_null());
        assert_eq!(view.width, 780);
        assert_eq!(view.height, 536);
        assert_eq!(view.byte_len, 780 * 536 * 4);

        // 用 strided 接口写回外部缓冲
        let stride = view.stride_bytes + 32;
        let mut dst = vec![0u8; stride * view.height as usize];
        assert_eq!(
            qj_mobile_copy_dirty_strided(handle, dirty, dst.as_mut_ptr(), dst.len(), stride),
            1
        );

        // 点击地球键验证命令出队
        let globe_x = view.width as f32 * 0.27;
        let globe_y = view.height as f32 * 0.88;
        let _ = qj_mobile_touch(handle, 1, QjTouchPhase::Down as u8, globe_x, globe_y, 10);
        let cmd = qj_mobile_next_command(handle);
        assert_eq!(cmd.kind, QjCommandKind::AdvanceInputMode);

        // 队列空时返回 None
        let empty = qj_mobile_next_command(handle);
        assert_eq!(empty.kind, QjCommandKind::None);

        qj_mobile_memory_warning(handle);
        qj_mobile_destroy(handle);
    }

    let _ = std::fs::remove_dir_all(&temp_dir);
}

#[test]
fn ffi_ios_apis_and_haptic_flags() {
    use crate::ffi::{
        QJ_HAPTIC_HOLD, QJ_HAPTIC_TAP, QjCommandKind, QjMetrics, QjTouchPhase,
        qj_mobile_close_panel, qj_mobile_complete, qj_mobile_create, qj_mobile_destroy,
        qj_mobile_has_open_panel, qj_mobile_next_command, qj_mobile_offer_undo_clear,
        qj_mobile_open_clipboard_panel, qj_mobile_open_functions_panel,
        qj_mobile_phrase_editor_json, qj_mobile_preedit, qj_mobile_record_clipboard,
        qj_mobile_record_clipboard_image, qj_mobile_render, qj_mobile_save_phrase,
        qj_mobile_set_clipboard_limit, qj_mobile_set_code_highlight, qj_mobile_set_code_input_mode,
        qj_mobile_set_has_selection, qj_mobile_set_input_context, qj_mobile_set_text_scales,
        qj_mobile_settle, qj_mobile_tick, qj_mobile_touch, qj_mobile_update_clip,
        qj_mobile_visible_clipboard_images_json,
    };
    use std::ffi::CString;

    let base_dir = std::env::temp_dir().join(format!("qj-ffi-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base_dir);
    let data_dir = base_dir.join("data");
    let user_dir = base_dir.join("user");
    std::fs::create_dir_all(&data_dir).expect("create data dir");
    std::fs::create_dir_all(&user_dir).expect("create user dir");
    std::fs::write(data_dir.join("dict.tsv"), SAMPLE_DICT).expect("write sample dict");

    let c_data = CString::new(data_dir.to_str().unwrap()).unwrap();
    let c_user = CString::new(user_dir.to_str().unwrap()).unwrap();
    let metrics = QjMetrics {
        width_pt: 390.0,
        height_pt: 286.0,
        scale: 3.0,
        safe_bottom_pt: 0.0,
        needs_globe_key: 1,
        full_width_punct: 1,
        height_percent: 100,
    };

    unsafe {
        let handle = qj_mobile_create(c_data.as_ptr(), c_user.as_ptr(), metrics, 0);
        assert!(!handle.is_null(), "qj_mobile_create should succeed");

        // 1) 上下文、字号缩放、剪贴板上限、代码高亮与选区态
        qj_mobile_set_text_scales(handle, 1.15, 1.1);
        qj_mobile_set_clipboard_limit(handle, 30);
        qj_mobile_set_code_highlight(handle, 1);
        qj_mobile_set_input_context(handle, 0, 1, 1, 0);
        qj_mobile_set_input_context(handle, 0, 0, 0, 0);
        assert_eq!(qj_mobile_set_has_selection(handle, 1), 0);

        // 2) 敲 'n' 后通过 qj_mobile_preedit 读到非空拼音，且 qj_mobile_settle 收尾出 CommitText
        let _ = qj_mobile_render(handle);
        let n_x = 390.0 * 0.62 * 3.0;
        let n_y = (62.0 * 1.15 + 54.0 * 2.5) * 3.0;
        let down = qj_mobile_touch(handle, 1, QjTouchPhase::Down as u8, n_x, n_y, 100);
        assert_ne!(
            down.haptic & QJ_HAPTIC_TAP,
            0,
            "普通按键按下应带 QJ_HAPTIC_TAP 位"
        );
        assert_eq!(down.haptic & QJ_HAPTIC_HOLD, 0);
        let _ = qj_mobile_touch(handle, 1, QjTouchPhase::Up as u8, n_x, n_y, 120);
        let mut pre_len: usize = 0;
        let pre_ptr = qj_mobile_preedit(handle, &mut pre_len);
        assert!(!pre_ptr.is_null() && pre_len > 0, "组句时 preedit 应非空");
        let settled = qj_mobile_settle(handle);
        assert!(settled > 0, "qj_mobile_settle 应产生上屏命令");
        let cmd = qj_mobile_next_command(handle);
        assert_eq!(cmd.kind, QjCommandKind::CommitText);

        // 3) 空格长按进入光标模式应带 QJ_HAPTIC_HOLD 位
        let sp_x = 390.0 * 0.50 * 3.0;
        let sp_y = (62.0 * 1.15 + 54.0 * 3.5) * 3.0;
        let _ = qj_mobile_touch(handle, 2, QjTouchPhase::Down as u8, sp_x, sp_y, 200);
        let hold = qj_mobile_tick(handle, 650);
        assert_ne!(
            hold.haptic & QJ_HAPTIC_HOLD,
            0,
            "空格长按进光标应带 QJ_HAPTIC_HOLD 位"
        );
        let _ = qj_mobile_touch(handle, 2, QjTouchPhase::Cancel as u8, sp_x, sp_y, 680);

        // 4) 光标前自动补全（算式）与撤销清空
        let expr = CString::new("12+34=").unwrap();
        assert_eq!(qj_mobile_complete(handle, expr.as_ptr()), 1);
        let cleared = CString::new("被清空的句子").unwrap();
        qj_mobile_offer_undo_clear(handle, cleared.as_ptr());

        // 5) 剪贴板文本/图片写入、编辑、缩略图槽位与常用语增改查询
        let clip_a = CString::new("旧剪贴板文本").unwrap();
        let _ = qj_mobile_record_clipboard(handle, clip_a.as_ptr());
        let clip_b = CString::new("新剪贴板文本").unwrap();
        assert_eq!(qj_mobile_update_clip(handle, 0, clip_b.as_ptr()), 1);

        let png_bytes: [u8; 8] = [0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A];
        let ext = CString::new("png").unwrap();
        let _ = qj_mobile_record_clipboard_image(
            handle,
            png_bytes.as_ptr(),
            png_bytes.len(),
            ext.as_ptr(),
        );
        qj_mobile_open_clipboard_panel(handle, 0);
        assert_eq!(qj_mobile_has_open_panel(handle), 1);
        let mut img_len: usize = 0;
        let img_ptr = qj_mobile_visible_clipboard_images_json(handle, &mut img_len);
        assert!(
            !img_ptr.is_null() && img_len > 2,
            "打开剪贴板面板后应返回可见图片槽位 JSON"
        );

        let p_text = CString::new("马上就到").unwrap();
        let p_group = CString::new("常用").unwrap();
        let p_code = CString::new("msjd").unwrap();
        assert_eq!(
            qj_mobile_save_phrase(
                handle,
                0,
                p_text.as_ptr(),
                p_group.as_ptr(),
                p_code.as_ptr()
            ),
            1
        );
        let mut pe_len: usize = 0;
        let pe_ptr = qj_mobile_phrase_editor_json(handle, 1, &mut pe_len);
        assert!(!pe_ptr.is_null() && pe_len > 2);
        let pe_json = std::str::from_utf8(std::slice::from_raw_parts(pe_ptr, pe_len)).unwrap();
        assert!(pe_json.contains("马上就到") && pe_json.contains("msjd"));

        qj_mobile_set_code_input_mode(handle, 1);
        qj_mobile_set_code_input_mode(handle, 0);
        qj_mobile_open_functions_panel(handle, 1);
        assert_eq!(qj_mobile_close_panel(handle), 1);
        assert_eq!(qj_mobile_has_open_panel(handle), 0);

        // 分体键盘 C FFI：空指针保护与 Always（含去重）/ Off 往返
        qj_mobile_set_split_config(std::ptr::null_mut(), 2, 1, 100);
        let count_g = |h: *mut crate::ffi::QjMobileHandle| -> usize {
            let mut n = 0usize;
            let p = qj_mobile_accessibility_json(h, &mut n);
            let nodes: Vec<serde_json::Value> =
                serde_json::from_slice(std::slice::from_raw_parts(p, n)).unwrap();
            nodes
                .iter()
                .filter(|v| v["label"].as_str() == Some("G"))
                .count()
        };
        qj_mobile_set_split_config(handle, 2, 1, 100);
        let _ = qj_mobile_render(handle);
        assert_eq!(count_g(handle), 2);
        qj_mobile_set_split_config(handle, 2, 0, 140);
        let _ = qj_mobile_render(handle);
        assert_eq!(count_g(handle), 1);
        qj_mobile_set_split_config(handle, 0, 1, 50);
        let _ = qj_mobile_render(handle);
        assert_eq!(count_g(handle), 1);

        // 800pt 宽屏初始创建（未下发分体配置，如 iPad / iPhone 横屏）默认保持标准布局，显式开启 Auto 后再分体
        let wide_handle = qj_mobile_create(
            c_data.as_ptr(),
            c_user.as_ptr(),
            QjMetrics {
                width_pt: 800.0,
                height_pt: 300.0,
                scale: 2.0,
                ..metrics
            },
            0,
        );
        assert!(!wide_handle.is_null());
        let _ = qj_mobile_render(wide_handle);
        assert_eq!(count_g(wide_handle), 1);
        qj_mobile_set_split_config(wide_handle, 1, 1, 100);
        let _ = qj_mobile_render(wide_handle);
        assert_eq!(count_g(wide_handle), 2);
        qj_mobile_destroy(wide_handle);

        qj_mobile_destroy(handle);
    }

    let _ = std::fs::remove_dir_all(&base_dir);
}

#[test]
fn ffi_detect_otp_extracts_contextual_and_standalone_codes() {
    use std::ffi::{CStr, CString, c_char};

    let sms = CString::new("【青简】您的验证码是 482916，5分钟内有效").unwrap();
    let mut buf = [0 as c_char; 32];
    let mut contextual = 0u8;
    let hit = unsafe {
        crate::ffi::qj_mobile_detect_otp(sms.as_ptr(), buf.as_mut_ptr(), buf.len(), &mut contextual)
    };
    assert_eq!(hit, 1);
    assert_eq!(contextual, 1);
    assert_eq!(
        unsafe { CStr::from_ptr(buf.as_ptr()) }.to_str().unwrap(),
        "482916"
    );

    let bare = CString::new("019 428").unwrap();
    let mut bare_ctx = 1u8;
    let hit_bare = unsafe {
        crate::ffi::qj_mobile_detect_otp(bare.as_ptr(), buf.as_mut_ptr(), buf.len(), &mut bare_ctx)
    };
    assert_eq!(hit_bare, 1);
    assert_eq!(bare_ctx, 0);
    assert_eq!(
        unsafe { CStr::from_ptr(buf.as_ptr()) }.to_str().unwrap(),
        "019428"
    );

    let plain = CString::new("今天天气不错").unwrap();
    assert_eq!(
        unsafe {
            crate::ffi::qj_mobile_detect_otp(
                plain.as_ptr(),
                buf.as_mut_ptr(),
                buf.len(),
                &mut bare_ctx,
            )
        },
        0
    );
}
