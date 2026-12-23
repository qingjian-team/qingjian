//! 自定义符号：九宫格左侧标点与符号面板「常用」。

use super::{sample_keyboard, tap_at};
use crate::panel::{ActivePanel, CatalogKind};
use crate::session::{MobileOptions, ShellCommand};
use crate::{KeyboardMode, SurfaceMetrics};

/// 依次点左侧栏的前几个标点，返回（键面, 上屏的文字）。
fn tap_side(labels: &[&str], full_width: bool) -> Vec<(String, String)> {
    let mut kb = sample_keyboard(SurfaceMetrics::default());
    let _ = kb.set_mode(KeyboardMode::NineKey);
    kb.set_options(&MobileOptions {
        full_width_punctuation: full_width,
        pair_punctuation: false,
        ..MobileOptions::default()
    });
    kb.set_symbol_prefs(
        labels.iter().map(|s| (*s).to_owned()).collect(),
        Vec::new(),
        false,
    );
    let slots = kb.layout().build_side_slots(&[]);
    slots
        .into_iter()
        .take(4)
        .enumerate()
        .map(|(i, slot)| {
            let (x, y) = (slot.x + slot.width * 0.5, slot.y + slot.height * 0.5);
            let out = tap_at(&mut kb, 10 + i as u64, x, y, 100 + i as u64 * 400);
            let text = out
                .iter()
                .filter_map(|c| match c {
                    ShellCommand::CommitText(text) => Some(text.as_str()),
                    _ => None,
                })
                .collect();
            (slot.label, text)
        })
        .collect()
}

/// 键面显示什么，点下去就上屏什么：用户放的半角标点不会变回全角，全角标点跟着「全角标点」开关走。
#[test]
fn side_symbols_commit_what_the_key_shows() {
    let pair = |s: &str| (s.to_owned(), s.to_owned());
    assert_eq!(
        tap_side(&[",", "，", "；", "~"], true),
        [pair(","), pair("，"), pair("；"), pair("~")]
    );
    assert_eq!(
        tap_side(&["，", "；", "（", "、"], false),
        [pair(","), pair(";"), pair("("), pair("、")]
    );
}

#[test]
fn custom_nine_key_punct_and_pinned_common_symbols() {
    let dir = std::env::temp_dir().join(format!("qj-mobile-sym-prefs-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let data_dir = dir.join("data");
    let user_dir = dir.join("user");
    std::fs::create_dir_all(&data_dir).unwrap();
    std::fs::create_dir_all(&user_dir).unwrap();
    std::fs::write(data_dir.join("dict.tsv"), super::SAMPLE_DICT).unwrap();

    let mut kb =
        crate::MobileKeyboard::open(&data_dir, Some(&user_dir), SurfaceMetrics::default(), false)
            .expect("open keyboard");

    // 1) 九宫格左侧自定义标点顺序与新增符号（#1017）
    let _ = kb.set_mode(KeyboardMode::NineKey);
    kb.set_symbol_prefs(
        vec!["！".into(), "？".into(), "~".into(), "。".into()],
        Vec::new(),
        false,
    );
    let side_labels: Vec<String> = kb
        .layout()
        .build_side_slots(&[])
        .into_iter()
        .map(|s| s.label)
        .collect();
    assert_eq!(side_labels, vec!["！", "？", "~", "。"]);

    // 切半角标点时标准中文标点自动转半角，自定义符号原样保留
    let half_metrics = SurfaceMetrics {
        full_width_punct: false,
        ..Default::default()
    };
    kb.resize(half_metrics);
    let half_labels: Vec<String> = kb
        .layout()
        .build_side_slots(&[])
        .into_iter()
        .map(|s| s.label)
        .collect();
    assert_eq!(half_labels, vec!["!", "?", "~", "."]);

    // 2) 符号面板「常用」自定义列表：固定顺序、点击后不再重排（#1198）
    kb.set_symbol_prefs(
        Vec::new(),
        vec!["★".into(), "→".into(), "【】".into(), "·".into()],
        false,
    );
    kb.set_panel(ActivePanel::catalog(CatalogKind::Symbols));
    let _ = kb.render();
    let before = kb.catalog_items().to_vec();
    assert_eq!(before, vec!["★", "→", "【】", "·"]);
    // 点网格第 1 行第 4 列（「·」），再重开「常用」顺序必须保持不变
    let grid_y = kb.layout().strip_height_px + 28.0 * kb.layout().scale;
    let cell4_x = kb.layout().width_px as f32 * 0.72;
    let _ = tap_at(&mut kb, 20, cell4_x, grid_y, 200);
    kb.set_panel(ActivePanel::catalog(CatalogKind::Symbols));
    let _ = kb.render();
    assert_eq!(
        kb.catalog_items(),
        before.as_slice(),
        "自定义常用符号点击后顺序不得跳动 (#1198)"
    );

    // 3) 未自定义但开启「固定常用符号顺序」时：使用内置固定顺序且点击不重排
    kb.set_symbol_prefs(Vec::new(), Vec::new(), true);
    let _ = kb.render();
    let pinned_before = kb.catalog_items().to_vec();
    assert!(!pinned_before.is_empty());
    let _ = tap_at(&mut kb, 21, cell4_x, grid_y, 260);
    kb.set_panel(ActivePanel::catalog(CatalogKind::Symbols));
    let _ = kb.render();
    assert_eq!(
        kb.catalog_items(),
        pinned_before.as_slice(),
        "开启固定常用符号顺序后点击不得重排 (#1198)"
    );

    let _ = std::fs::remove_dir_all(&dir);
}

/// 设置页从缺省内容改起，缺省要装得进上限，不然动一下顺序就会丢掉后面的。
#[test]
fn preset_defaults_fit_the_limit() {
    let presets: serde_json::Value =
        serde_json::from_str(&crate::symbol_presets_json()).expect("presets json");
    for kind in ["nine_key", "common"] {
        let defaults = presets[kind]["defaults"].to_string();
        let count = presets[kind]["defaults"]
            .as_array()
            .expect("defaults")
            .len();
        let max = presets[kind]["max"].as_u64().expect("max") as usize;
        assert!(count > 0 && count < max, "{kind}: {count}/{max}");
        assert_eq!(crate::parse_symbol_list(Some(&defaults), max).len(), count);
    }
}
