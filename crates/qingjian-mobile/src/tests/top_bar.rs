//! 顶部自绘浮条（常用语 / 剪贴板内联编辑条、快捷翻译条）端到端单测。

use bamboo_slip::{TouchEvent, TouchPhase};

use crate::panel::{ActivePanel, CatalogKind};
use crate::top_bar::phrase_editor::EditorField;
use crate::top_bar::translate::TranslateLanguage;
use crate::{
    CLIP_EDITOR_HEIGHT_PT, KeyAction, KeyboardMode, PHRASE_EDITOR_HEIGHT_PT, ShellCommand,
    SurfaceMetrics, TRANSLATE_BAR_HEIGHT_PT, ThumbSide, TopBar,
};

use super::{find_key_center, sample_keyboard, tap_at};

fn resize_with_top_bar(kb: &mut crate::MobileKeyboard, base: SurfaceMetrics) {
    let mut grown = base;
    grown.height_pt = base.height_pt + kb.extra_top_height_pt();
    kb.resize(grown);
}

fn tap_letter(kb: &mut crate::MobileKeyboard, ch: char, pid: u64, t0: u64) -> Vec<ShellCommand> {
    let (x, y) = find_key_center(
        kb,
        |a| matches!(a, KeyAction::Letter { ch: c, .. } if *c == ch),
    );
    tap_at(kb, pid, x, y, t0)
}

#[test]
fn phrase_editor_isolates_host_input_and_supports_code_mode_and_groups() {
    let base = SurfaceMetrics {
        width_pt: 390.0,
        height_pt: 286.0,
        scale: 3.0,
        ..SurfaceMetrics::default()
    };
    let mut kb = sample_keyboard(base);
    let _ = kb.set_mode(KeyboardMode::NineKey);

    let open_cmds = kb.open_phrase_editor(None, "工作");
    assert_eq!(kb.extra_top_height_pt(), PHRASE_EDITOR_HEIGHT_PT);
    assert!(open_cmds.contains(&ShellCommand::TopBarHeightChanged(
        PHRASE_EDITOR_HEIGHT_PT as u32
    )));
    resize_with_top_bar(&mut kb, base);

    // 切回 26 键打正文，并验证宿主 preedit 与上屏均被隔离
    let _ = kb.set_mode(KeyboardMode::Qwerty);
    let dirty = kb.render().expect("render phrase editor");
    assert!(!dirty.is_empty());

    let mut t = 100;
    for ch in ['n', 'i', 'h', 'a', 'o'] {
        let cmds = tap_letter(&mut kb, ch, 1, t);
        assert!(
            !cmds
                .iter()
                .any(|c| matches!(c, ShellCommand::CommitText(_))),
            "host must not receive text while phrase editor is open"
        );
        t += 60;
    }
    assert_eq!(
        kb.preedit(),
        "",
        "phrase editor must not leak preedit to host"
    );

    // 按空格选中首选「你好」进入常用语正文
    let (sx, sy) = find_key_center(&kb, |a| matches!(a, KeyAction::Space));
    let space_cmds = tap_at(&mut kb, 1, sx, sy, t);
    assert!(space_cmds.is_empty());
    t += 60;

    // 按回车插入换行
    let (rx, ry) = find_key_center(&kb, |a| matches!(a, KeyAction::Return));
    let ret_cmds = tap_at(&mut kb, 1, rx, ry, t);
    assert!(ret_cmds.is_empty());
    t += 60;

    if let TopBar::PhraseEditor(state) = kb.top_bar() {
        assert_eq!(state.text.as_str(), "你好\n");
        assert_eq!(state.field, EditorField::Text);
    } else {
        panic!("expected phrase editor open");
    }

    // 点左下「输入码」格：自动进入直通英文全键盘，只收小写字母
    let scale = kb.layout().scale;
    let fields_y = (PHRASE_EDITOR_HEIGHT_PT - 25.0) * scale;
    let _ = tap_at(&mut kb, 2, 80.0 * scale, fields_y, t);
    t += 60;
    if let TopBar::PhraseEditor(state) = kb.top_bar() {
        assert_eq!(state.field, EditorField::Code);
    }
    assert_eq!(kb.mode(), KeyboardMode::Qwerty);
    let _ = tap_letter(&mut kb, 'a', 2, t);
    t += 60;
    let _ = tap_letter(&mut kb, 'b', 2, t);
    t += 60;
    if let TopBar::PhraseEditor(state) = kb.top_bar() {
        assert_eq!(state.code.as_str(), "ab");
    }

    // 点右下「＋新建」进入新建分组，并检查再次渲染不崩溃
    let new_group_x = (390.0 - 30.0) * scale;
    let _ = tap_at(&mut kb, 3, new_group_x, fields_y, t);
    t += 60;
    if let TopBar::PhraseEditor(state) = kb.top_bar() {
        assert!(state.creating_group);
        assert_eq!(state.field, EditorField::Group);
    }
    let dirty2 = kb.render().expect("re-render phrase editor");
    assert!(!dirty2.is_empty());

    // 点右上「完成」关闭编辑条并重开常用语面板，发高度归零命令
    let done_cmds = tap_at(&mut kb, 4, (390.0 - 30.0) * scale, 24.0 * scale, t);
    assert!(!kb.has_top_bar());
    assert_eq!(kb.extra_top_height_pt(), 0.0);
    assert!(done_cmds.contains(&ShellCommand::TopBarHeightChanged(0)));
    assert!(kb.has_open_panel());
    // 宿主缩回基准高度后，刚打开的常用语面板必须保持打开不被 resize 关闭
    kb.resize(base);
    assert!(kb.has_open_panel());
}

#[test]
fn clip_editor_uses_compact_height_and_emits_clipboard_changed_on_done() {
    let base = SurfaceMetrics {
        width_pt: 390.0,
        height_pt: 286.0,
        scale: 3.0,
        ..SurfaceMetrics::default()
    };
    let mut kb = sample_keyboard(base);
    let _ = kb.open_clip_editor(0, "原文");
    assert_eq!(kb.extra_top_height_pt(), CLIP_EDITOR_HEIGHT_PT);
    resize_with_top_bar(&mut kb, base);
    let _ = kb.render().expect("render clip editor");

    // 在正文里拖动光标与退格
    let scale = kb.layout().scale;
    let _ = kb.on_touch(TouchEvent {
        id: 1,
        phase: TouchPhase::Down,
        x: 30.0 * scale,
        y: 70.0 * scale,
        time_ms: 100,
    });
    let _ = kb.on_touch(TouchEvent {
        id: 1,
        phase: TouchPhase::Up,
        x: 30.0 * scale,
        y: 70.0 * scale,
        time_ms: 130,
    });

    // 点「完成」触发 ClipboardChanged 并回到剪贴板面板
    let done_cmds = tap_at(&mut kb, 2, (390.0 - 30.0) * scale, 24.0 * scale, 200);
    assert!(done_cmds.contains(&ShellCommand::ClipboardChanged));
    assert!(done_cmds.contains(&ShellCommand::TopBarHeightChanged(0)));
    assert!(kb.has_open_panel());
}

#[test]
fn translate_bar_debounces_swaps_languages_streams_preedit_and_confirms() {
    let base = SurfaceMetrics {
        width_pt: 390.0,
        height_pt: 286.0,
        scale: 3.0,
        ..SurfaceMetrics::default()
    };
    let mut kb = sample_keyboard(base);
    let open_cmds = kb.open_translate_bar("zh", "en");
    assert_eq!(kb.extra_top_height_pt(), TRANSLATE_BAR_HEIGHT_PT);
    assert!(open_cmds.contains(&ShellCommand::TopBarHeightChanged(
        TRANSLATE_BAR_HEIGHT_PT as u32
    )));
    resize_with_top_bar(&mut kb, base);
    let _ = kb.render().expect("render translate bar");

    // 确认回车键文案已覆写为「确定」
    let ret_slot = kb
        .layout()
        .keys
        .iter()
        .find(|k| matches!(k.action, KeyAction::Return))
        .expect("return key");
    assert_eq!(ret_slot.label, "确定");

    // 打「你好」上屏进翻译条
    let mut t = 1_000;
    for ch in ['n', 'i', 'h', 'a', 'o'] {
        let _ = tap_letter(&mut kb, ch, 1, t);
        t += 50;
    }
    let (sx, sy) = find_key_center(&kb, |a| matches!(a, KeyAction::Space));
    let outcome_down = kb.on_touch(TouchEvent {
        id: 1,
        phase: TouchPhase::Down,
        x: sx,
        y: sy,
        time_ms: t,
    });
    let _ = outcome_down;
    let outcome_up = kb.on_touch(TouchEvent {
        id: 1,
        phase: TouchPhase::Up,
        x: sx,
        y: sy,
        time_ms: t + 20,
    });
    assert!(
        outcome_up.next_tick_ms.is_some(),
        "typing in translate bar must schedule 450ms debounce tick"
    );
    t += 20;

    // 450ms 到期触发 TranslateRequest
    let tick_out = kb.on_tick(t + 460);
    let req_seq = tick_out
        .commands
        .iter()
        .find_map(|c| match c {
            ShellCommand::TranslateRequest {
                seq,
                text,
                source,
                target,
            } => {
                assert_eq!(text, "你好");
                assert_eq!(source, "zh");
                assert_eq!(target, "en");
                Some(*seq)
            }
            _ => None,
        })
        .expect("expected TranslateRequest after debounce");

    // 宿主回传译文：preedit() 立刻暴露给宿主输入框做实时预览
    assert!(kb.set_translate_result(req_seq, "Hello"));
    assert_eq!(kb.preedit(), "Hello");
    // 过期 seq 被忽略
    assert!(!kb.set_translate_result(req_seq - 1, "Stale"));
    assert_eq!(kb.preedit(), "Hello");

    // 点 `⇄` 互换语种：发 SetSetting 并立刻按新语种重译
    let scale = kb.layout().scale;
    let swap_x = (10.0 + 5.0 + 30.0 + 12.0) * scale;
    let swap_cmds = tap_at(&mut kb, 2, swap_x, 27.0 * scale, t + 500);
    assert!(swap_cmds.contains(&ShellCommand::SetSetting {
        key: "translate_source".to_owned(),
        value: "en".to_owned(),
    }));
    assert!(swap_cmds.contains(&ShellCommand::SetSetting {
        key: "translate_target".to_owned(),
        value: "zh".to_owned(),
    }));
    if let TopBar::Translate(bar) = kb.top_bar() {
        assert_eq!(bar.source_lang, TranslateLanguage::English);
        assert_eq!(bar.target_lang, TranslateLanguage::Chinese);
    }

    // 点右侧「确定」：提交译文、取消在途请求、高度归零
    let confirm_cmds = tap_at(&mut kb, 3, (390.0 - 30.0) * scale, 27.0 * scale, t + 600);
    assert!(!kb.has_top_bar());
    assert!(confirm_cmds.contains(&ShellCommand::CommitText("Hello".to_owned())));
    assert!(confirm_cmds.contains(&ShellCommand::TranslateCancel));
    assert!(confirm_cmds.contains(&ShellCommand::TopBarHeightChanged(0)));
}

#[test]
fn hand_layout_mirrors_panels_below_open_top_bar() {
    let base = SurfaceMetrics {
        width_pt: 390.0,
        height_pt: 286.0,
        scale: 3.0,
        ..SurfaceMetrics::default()
    };
    let mut kb = sample_keyboard(base);
    let _ = kb.open_translate_bar("zh", "en");
    resize_with_top_bar(&mut kb, base);
    let top = kb.layout().strip_top_px();
    let half_w = kb.layout().width_px as f32 * 0.5;
    assert!(top > 0.0);

    // 右手便捷：符号面板分类列与返回在右，整块面板仍在浮条下面
    kb.set_thumb_side(ThumbSide::Right);
    kb.set_panel(ActivePanel::catalog(CatalogKind::Symbols));
    let nodes = kb.accessibility_nodes();
    let first_cat = nodes
        .iter()
        .find(|n| n.role == crate::AccessibilityRole::SideItem)
        .expect("right-thumb side item");
    assert!(first_cat.x > half_w && first_cat.y >= top);
    let back = nodes
        .iter()
        .find(|n| n.label == "返回")
        .expect("symbols back");
    assert!(back.x > half_w && back.y >= top);

    // 左手便捷：分类列挪到左边，同样不压到浮条
    kb.set_thumb_side(ThumbSide::Left);
    kb.set_panel(ActivePanel::catalog(CatalogKind::Symbols));
    let nodes = kb.accessibility_nodes();
    let first_cat = nodes
        .iter()
        .find(|n| n.role == crate::AccessibilityRole::SideItem)
        .expect("left-thumb side item");
    assert!(first_cat.x < half_w && first_cat.y >= top);
}
