//! 自定义双拼与自定义形码方案在移动端的端到端测试（键帽渲染、输入解码、混输与宿主导入移除）。

use std::path::PathBuf;

use crate::{KeyAction, KeyboardMode, MobileKeyboard, SurfaceMetrics};

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "qj-mobile-custom-scheme-{name}-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn custom_shuangpin_updates_keycaps_and_decodes_typing() {
    let root = scratch("shuangpin");
    let data = root.join("data");
    let user = root.join("user");
    std::fs::create_dir_all(&data).unwrap();
    std::fs::create_dir_all(user.join("schemes/my-xiaohe")).unwrap();
    std::fs::write(data.join("dict.tsv"), "星\txing\t1000\n快\tkuai\t900\n").unwrap();
    std::fs::write(
        user.join("schemes/my-xiaohe/scheme.toml"),
        r#"
type = "shuangpin"
name = "我的小鹤"
base = "xiaohe"

[finals]
k = "uai"
";" = "ing"
"#,
    )
    .unwrap();

    let mut kb =
        MobileKeyboard::open(&data, Some(&user), SurfaceMetrics::default(), false).unwrap();
    let _ = kb.set_mode(KeyboardMode::Shuangpin);
    let _ = kb.set_shuangpin("my-xiaohe", false, true);

    // 用到了分号键：第二排末尾应当出现 `;` 键，且键帽底标为 `ing`
    let semi = kb
        .layout()
        .keys
        .iter()
        .find(|slot| matches!(slot.action, KeyAction::Letter { ch: ';', .. }))
        .expect("custom shuangpin using semicolon should expose ';' key");
    assert_eq!(semi.bottom_hint.as_deref(), Some("ing"));

    // 敲 `x;` 解出 `xing` → 首选「星」
    let _ = kb.session_mut().push_letter('x', false);
    let _ = kb.session_mut().push_letter(';', false);
    assert_eq!(
        kb.session().candidates().first().map(|c| c.word.as_str()),
        Some("星")
    );

    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn custom_code_scheme_loads_ranks_and_supports_mixed_mode() {
    let root = scratch("code");
    let data = root.join("data");
    let user = root.join("user");
    std::fs::create_dir_all(&data).unwrap();
    std::fs::create_dir_all(user.join("schemes/huma")).unwrap();
    std::fs::write(data.join("dict.tsv"), "你好\tni hao\t1000\n").unwrap();
    std::fs::write(data.join("wubi86.qj"), "五\tgg\t800\n").unwrap();
    std::fs::write(
        user.join("schemes/huma/scheme.toml"),
        "type = \"code\"\nname = \"虎码\"\ntable = \"huma.tsv\"\ncode_length = 4\n",
    )
    .unwrap();
    std::fs::write(user.join("schemes/huma/huma.tsv"), "虎\thu\t1000\n").unwrap();

    let mut kb =
        MobileKeyboard::open(&data, Some(&user), SurfaceMetrics::default(), false).unwrap();
    let _ = kb.set_code_scheme("huma", false, false);
    let _ = kb.set_mode(KeyboardMode::Wubi);

    let _ = kb.session_mut().push_letter('h', false);
    let _ = kb.session_mut().push_letter('u', false);
    assert_eq!(
        kb.session().candidates().first().map(|c| c.word.as_str()),
        Some("虎")
    );

    // 切到不存在的方案时安全回退随包五笔
    let _ = kb.set_code_scheme("removed-scheme", false, false);
    let _ = kb.session_mut().push_letter('g', false);
    let _ = kb.session_mut().push_letter('g', false);
    assert_eq!(
        kb.session().candidates().first().map(|c| c.word.as_str()),
        Some("五")
    );

    let _ = std::fs::remove_dir_all(&root);
}

#[cfg(feature = "host-services")]
#[test]
fn host_schemes_ffi_imports_lists_and_removes() {
    use std::ffi::{CStr, CString};

    let root = scratch("host-ffi");
    let data = root.join("data");
    let user = root.join("user");
    let src = root.join("src/my-sp.toml");
    std::fs::create_dir_all(&data).unwrap();
    std::fs::create_dir_all(&user).unwrap();
    std::fs::create_dir_all(src.parent().unwrap()).unwrap();
    std::fs::write(
        &src,
        "type = \"shuangpin\"\nname = \"自定义小鹤\"\nbase = \"xiaohe\"\n",
    )
    .unwrap();

    let data_c = CString::new(data.to_str().unwrap()).unwrap();
    let user_c = CString::new(user.to_str().unwrap()).unwrap();

    let import_req =
        CString::new(serde_json::json!({ "import": src.to_str().unwrap() }).to_string()).unwrap();
    let raw = unsafe {
        crate::host::qj_host_schemes_json(data_c.as_ptr(), user_c.as_ptr(), import_req.as_ptr())
    };
    assert!(!raw.is_null());
    let imported_json: serde_json::Value =
        serde_json::from_str(unsafe { CStr::from_ptr(raw) }.to_str().unwrap()).unwrap();
    unsafe { crate::host::qj_host_string_free(raw) };

    assert_eq!(imported_json["imported_id"], "my-sp");
    assert_eq!(imported_json["imported_kind"], "shuangpin");
    assert!(
        imported_json["shuangpin"]
            .as_array()
            .unwrap()
            .iter()
            .any(|item| item["id"] == "my-sp" && item["removable"] == true)
    );

    let remove_req = CString::new(r#"{"remove":"my-sp"}"#).unwrap();
    let raw = unsafe {
        crate::host::qj_host_schemes_json(data_c.as_ptr(), user_c.as_ptr(), remove_req.as_ptr())
    };
    assert!(!raw.is_null());
    let after_json: serde_json::Value =
        serde_json::from_str(unsafe { CStr::from_ptr(raw) }.to_str().unwrap()).unwrap();
    unsafe { crate::host::qj_host_string_free(raw) };

    assert!(
        !after_json["shuangpin"]
            .as_array()
            .unwrap()
            .iter()
            .any(|item| item["id"] == "my-sp")
    );
    let _ = std::fs::remove_dir_all(&root);
}
