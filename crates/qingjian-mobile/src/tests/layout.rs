//! 布局与语言：地球键、十四键 / 双拼 / 注音 / 日语布局，用户切换与程序设置的区分。

use bamboo_slip::{TouchEvent, TouchPhase};

use crate::panel::{ActivePanel, CatalogKind};
use crate::{KeyAction, KeyboardMode, ShellCommand, SurfaceMetrics, ThumbSide};

use super::{find_key_center, sample_keyboard, tap_at};

#[test]
fn globe_key_respects_needs_globe_key_flag() {
    let with_globe = SurfaceMetrics {
        needs_globe_key: true,
        ..SurfaceMetrics::default()
    };
    let mut kb = sample_keyboard(with_globe);
    let (gx, gy) = find_key_center(&kb, |a| matches!(a, KeyAction::Globe));
    let down = kb.on_touch(TouchEvent {
        id: 1,
        phase: TouchPhase::Down,
        x: gx,
        y: gy,
        time_ms: 10,
    });
    assert_eq!(down.commands, vec![ShellCommand::AdvanceInputMode]);

    let without_globe = SurfaceMetrics {
        needs_globe_key: false,
        ..SurfaceMetrics::default()
    };
    kb.resize(without_globe);
    assert!(
        !kb.layout()
            .keys
            .iter()
            .any(|key| matches!(key.action, KeyAction::Globe))
    );
}

#[test]
fn fourteen_key_shuangpin_and_numeric_return_to_primary() {
    let mut kb = sample_keyboard(SurfaceMetrics::default());

    // 切十四键并渲染
    kb.set_mode(KeyboardMode::FourteenKey);
    assert_eq!(kb.mode(), KeyboardMode::FourteenKey);
    assert!(
        kb.layout()
            .keys
            .iter()
            .any(|k| matches!(k.action, KeyAction::PairKey { code: 'Q', .. }))
    );
    assert!(
        kb.layout()
            .keys
            .iter()
            .any(|k| matches!(k.action, KeyAction::Separator))
    );

    // 切进数字页，再点「返回」应回到十四键而非写死回全键盘
    kb.set_mode(KeyboardMode::Numeric);
    assert_eq!(kb.mode(), KeyboardMode::Numeric);
    let (rx, ry) = find_key_center(&kb, |a| matches!(a, KeyAction::ReturnToPrimary));
    tap_at(&mut kb, 1, rx, ry, 100);
    assert_eq!(kb.mode(), KeyboardMode::FourteenKey);

    // 切双拼（小鹤）验证键帽声韵母提示 + 正常拼出「你好」(ni hc)
    kb.set_shuangpin("xiaohe", false, true);
    kb.set_mode(KeyboardMode::Shuangpin);
    let u_slot = kb
        .layout()
        .keys
        .iter()
        .find(|k| matches!(k.action, KeyAction::Letter { ch: 'u', .. }))
        .expect("u key");
    assert_eq!(u_slot.top_hint.as_deref(), Some("sh"));
    assert_eq!(u_slot.bottom_hint.as_deref(), Some("u"));
    let dirty = kb.render().expect("shuangpin render");
    assert!(!dirty.is_empty());

    for (idx, ch) in "nihc".chars().enumerate() {
        let (x, y) = find_key_center(
            &kb,
            |a| matches!(a, KeyAction::Letter { ch: c, .. } if *c == ch),
        );
        tap_at(&mut kb, 1, x, y, 200 + idx as u64 * 40);
    }
    assert!(
        kb.session().candidates().iter().any(|c| c.word == "你好"),
        "小鹤双拼 nihc 应查出「你好」: {:?}",
        kb.session().candidates()
    );

    // 微软双拼应出现左下角 `;` / 上滑 Shift 复用键
    kb.set_shuangpin("microsoft", false, true);
    assert!(
        kb.layout()
            .keys
            .iter()
            .any(|k| matches!(k.action, KeyAction::SemicolonShift))
    );
}

#[test]
fn zhuyin_layout_and_options_json() {
    let mut kb = sample_keyboard(SurfaceMetrics::default());

    // 注音大千应有 5 排键位（含 ㄅ 键）且可正常渲染
    kb.set_mode(KeyboardMode::Zhuyin);
    assert!(
        kb.layout()
            .keys
            .iter()
            .any(|k| matches!(k.action, KeyAction::ZhuyinKey('1')) && k.label == "ㄅ")
    );
    let dirty = kb.render().expect("zhuyin render");
    assert!(!dirty.is_empty());

    // 从 JSON 同步输入选项：关掉全角标点应更新布局标点键
    kb.set_mode(KeyboardMode::Qwerty);
    kb.set_options_json(
        r#"{"full_width_punctuation":false,"english_in_chinese":true,"chinese_first":true,"learning_language":"off"}"#,
    )
    .expect("valid MobileOptions json");
    let comma = kb
        .layout()
        .keys
        .iter()
        .find(|k| matches!(k.action, KeyAction::Punct { half: ',', .. }))
        .expect("comma key");
    assert_eq!(comma.label, ",");
}

#[test]
fn japanese_romaji_symbols_subpage_and_left_thumb_catalog() {
    let mut kb = sample_keyboard(SurfaceMetrics::default());

    // 1) 切到日语罗马音布局并打 "nihon" + 长音 "-"
    kb.choose_language(crate::InputLanguage::Japanese);
    assert_eq!(kb.language(), crate::InputLanguage::Japanese);
    assert_eq!(kb.partner(), crate::InputLanguage::Chinese);
    assert!(
        kb.layout()
            .keys
            .iter()
            .any(|k| k.label == "ー" && matches!(k.action, KeyAction::Letter { ch: '-', .. })),
        "日语布局应包含长音键 ー"
    );

    for (i, ch) in "nihon".chars().enumerate() {
        let (x, y) = find_key_center(
            &kb,
            |a| matches!(a, KeyAction::Letter { ch: c, .. } if *c == ch),
        );
        tap_at(&mut kb, 1, x, y, 10 + i as u64 * 30);
    }
    assert!(
        kb.session()
            .candidates()
            .iter()
            .any(|c| c.word.contains("にほ")),
        "日语罗马音应产出平假名候选: {:?}",
        kb.session().candidates()
    );
    let (rx, ry) = find_key_center(&kb, |a| matches!(a, KeyAction::Return));
    let commit = tap_at(&mut kb, 1, rx, ry, 200);
    assert!(
        commit
            .iter()
            .any(|c| matches!(c, ShellCommand::CommitText(s) if s.contains("にほ"))),
        "日语回车应上屏平假名: {commit:?}"
    );

    // 2) 切到常用符号子页再返回主布局
    kb.choose_language(crate::InputLanguage::Chinese);
    kb.set_mode(KeyboardMode::Symbols);
    assert_eq!(kb.mode(), KeyboardMode::Symbols);
    assert!(kb.layout().keys.iter().any(|k| k.label == "《"));
    let (bx, by) = find_key_center(&kb, |a| matches!(a, KeyAction::ReturnToPrimary));
    tap_at(&mut kb, 1, bx, by, 260);
    assert_eq!(kb.mode(), KeyboardMode::Qwerty);

    // 3) 左手排布切换符号面板分类栏位置（默认在底排横排，开启左手后竖排在左侧）
    kb.set_panel(ActivePanel::catalog(CatalogKind::Symbols));
    let default_nodes = kb.accessibility_nodes();
    let default_first_cat = default_nodes
        .iter()
        .find(|n| n.role == crate::AccessibilityRole::SideItem)
        .expect("default side item");
    assert!(
        default_first_cat.y > kb.layout().height_px as f32 * 0.7,
        "默认排布符号分类栏应在底部横排: y={}",
        default_first_cat.y
    );
    kb.set_thumb_side(ThumbSide::Left);
    kb.set_panel(ActivePanel::catalog(CatalogKind::Symbols));
    let left_rail_nodes = kb.accessibility_nodes();
    let left_first_cat = left_rail_nodes
        .iter()
        .find(|n| n.role == crate::AccessibilityRole::SideItem)
        .expect("left-thumb side item");
    assert!(
        left_first_cat.x < 1.0 && left_first_cat.y < kb.layout().height_px as f32 * 0.5,
        "左手排布符号分类栏应在左侧竖排: x={}, y={}",
        left_first_cat.x,
        left_first_cat.y
    );
}

#[test]
fn user_layout_and_language_switches_emit_settings_without_polluting_programmatic_calls() {
    let mut kb = sample_keyboard(SurfaceMetrics::default());

    // 1) 程序化切临时数字/语言（如宿主按输入框类型临时切换）不得污染用户持久化设置
    let auto_num = kb.set_mode(KeyboardMode::Numeric);
    assert!(
        !auto_num
            .iter()
            .any(|cmd| matches!(cmd, ShellCommand::SetSetting { .. })),
        "程序化切数字键盘不应发出 SetSetting: {auto_num:?}"
    );
    let auto_lang = kb.choose_language(crate::InputLanguage::English);
    assert!(
        !auto_lang
            .iter()
            .any(|cmd| matches!(cmd, ShellCommand::SetSetting { .. })),
        "程序化切语言不应发出 SetSetting: {auto_lang:?}"
    );
    kb.set_mode(KeyboardMode::Qwerty);
    kb.choose_language(crate::InputLanguage::Chinese);

    // 2) 用户点击中英切换键：发出 language + language_partner 持久化命令
    let (lx, ly) = find_key_center(&kb, |a| matches!(a, KeyAction::ToggleLanguage));
    let toggle_cmds = tap_at(&mut kb, 1, lx, ly, 100);
    assert!(
        toggle_cmds.contains(&ShellCommand::SetSetting {
            key: "language".to_owned(),
            value: "ENGLISH".to_owned(),
        }) && toggle_cmds.contains(&ShellCommand::SetSetting {
            key: "language_partner".to_owned(),
            value: "CHINESE".to_owned(),
        }),
        "点击语言键应同步语言持久化设置: {toggle_cmds:?}"
    );

    // 3) 用户在布局面板选择九宫格：切回中文并发出 layout=NINE_KEY + language=CHINESE
    kb.set_panel(ActivePanel::LayoutPicker);
    let _ = kb.render();
    let nine_node = kb
        .accessibility_nodes()
        .into_iter()
        .find(|n| n.label.contains("拼音 9 键"))
        .expect("布局面板应包含拼音 9 键入口");
    let pick_cmds = tap_at(
        &mut kb,
        2,
        nine_node.x + nine_node.width * 0.5,
        nine_node.y + nine_node.height * 0.5,
        200,
    );
    assert!(
        pick_cmds.contains(&ShellCommand::SetSetting {
            key: "layout".to_owned(),
            value: "NINE_KEY".to_owned(),
        }),
        "点选九宫格应同步 layout 设置: {pick_cmds:?}"
    );
    assert!(
        pick_cmds.contains(&ShellCommand::SetSetting {
            key: "language".to_owned(),
            value: "CHINESE".to_owned(),
        }),
        "从英文切中文布局应同步 language 设置: {pick_cmds:?}"
    );
}

#[test]
fn show_period_key_toggle_hides_period_and_expands_space() {
    let mut kb = sample_keyboard(SurfaceMetrics::default());

    for mode in [
        KeyboardMode::Qwerty,
        KeyboardMode::Shuangpin,
        KeyboardMode::Wubi,
    ] {
        let _ = kb.set_mode(mode);
        kb.set_show_period_key(true);
        let period_shown = kb
            .layout()
            .keys
            .iter()
            .find(|k| matches!(k.action, KeyAction::Punct { half: '.', .. }))
            .expect("默认应显示句号键")
            .width;
        let space_before = kb
            .layout()
            .keys
            .iter()
            .find(|k| matches!(k.action, KeyAction::Space))
            .expect("应存在空格键")
            .width;

        kb.set_show_period_key(false);
        assert!(
            !kb.layout()
                .keys
                .iter()
                .any(|k| matches!(k.action, KeyAction::Punct { half: '.', .. })),
            "{mode:?} 关闭空格旁句号键后不应再出现句号键"
        );
        assert!(
            kb.layout()
                .keys
                .iter()
                .any(|k| matches!(k.action, KeyAction::Punct { half: ',', .. })),
            "{mode:?} 关闭句号键应保留逗号键"
        );
        let space_after = kb
            .layout()
            .keys
            .iter()
            .find(|k| matches!(k.action, KeyAction::Space))
            .expect("应存在空格键")
            .width;
        assert!(
            space_after > space_before + period_shown * 0.8,
            "{mode:?} 关闭句号键后空格应明显加宽: before={space_before}, after={space_after}, period={period_shown}"
        );

        kb.set_show_period_key(true);
        assert!(
            kb.layout()
                .keys
                .iter()
                .any(|k| matches!(k.action, KeyAction::Punct { half: '.', .. })),
            "{mode:?} 重新开启后应恢复句号键"
        );
    }
}
