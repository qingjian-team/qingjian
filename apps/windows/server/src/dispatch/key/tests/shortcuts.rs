//! 自动空格、自定义上屏键与发音快捷键测试。

use super::{compose, key, router};
use qingjian_platform::protocol::{KeyModifiers, KeyOutcome};
use qingjian_platform::{CommitKey, CommitKeys};

/// 自动空格：上屏汉字后接着打数字补空格；退格删掉那个字后不知道上文，不补。
#[test]
fn auto_space_follows_commits_and_backspace() {
    let mut router = router(5);
    router.engine.set_auto_space(true);
    let normal = KeyModifiers::default();
    compose(&mut router, "ni", normal);
    assert_eq!(
        key(&mut router, 0x20, Some(' '), normal).1.as_deref(),
        Some("你")
    );
    let (outcome, commit, _) = key(&mut router, 0x33, Some('3'), normal);
    assert_eq!(
        (outcome, commit.as_deref()),
        (KeyOutcome::Consumed, Some(" 3"))
    );
    // 数字后面再打数字不补
    assert_eq!(
        key(&mut router, 0x34, Some('4'), normal).0,
        KeyOutcome::Passthrough
    );

    let mut router = super::router(5);
    router.engine.set_auto_space(true);
    compose(&mut router, "ni", normal);
    key(&mut router, 0x20, Some(' '), normal);
    assert_eq!(
        key(&mut router, 0x08, None, normal).0,
        KeyOutcome::Passthrough
    );
    assert_eq!(
        key(&mut router, 0x33, Some('3'), normal).0,
        KeyOutcome::Passthrough
    );
}

/// 上屏键换过（`[shortcut] commit_candidate = "enter"`、`commit_raw = "shift+enter"`）：回车上屏高亮候选、
/// Shift + 回车原样上屏字母，让出去的空格组句中吃掉不做事；支持数组绑定多键与符号键。
#[test]
fn rebound_commit_keys_commit_and_free_space_does_nothing() {
    let normal = KeyModifiers::default();
    let shift = KeyModifiers {
        shift: true,
        ..normal
    };
    let mut r = router(4);
    r.config.commit_keys = CommitKeys {
        candidate: CommitKey::ENTER.into(),
        raw: CommitKey::Enter { shift: true }.into(),
    };
    compose(&mut r, "qq", normal);
    assert_eq!(key(&mut r, 0x0D, None, normal).1.as_deref(), Some("第1项"));
    compose(&mut r, "qq", normal);
    assert_eq!(key(&mut r, 0x0D, None, shift).1.as_deref(), Some("qq"));
    compose(&mut r, "qq", normal);
    let (outcome, commit, _) = key(&mut r, 0x20, Some(' '), normal);
    assert_eq!((outcome, commit), (KeyOutcome::Consumed, None));
    assert_eq!(r.engine.composition().text(), "qq");
    r.config.commit_keys.candidate = CommitKey::Symbol(';').into();
    assert_eq!(
        key(&mut r, 0xBA, Some(';'), normal).1.as_deref(),
        Some("第1项")
    );

    // 多个候选上屏键（空格 + 回车）同时生效，Shift + 回车原样上屏
    r.config.commit_keys = CommitKeys {
        candidate: qingjian_platform::CommitKeySet::from_keys([CommitKey::SPACE, CommitKey::ENTER]),
        raw: CommitKey::Enter { shift: true }.into(),
    };
    compose(&mut r, "qq", normal);
    assert_eq!(
        key(&mut r, 0x20, Some(' '), normal).1.as_deref(),
        Some("第1项")
    );
    compose(&mut r, "qq", normal);
    assert_eq!(key(&mut r, 0x0D, None, normal).1.as_deref(), Some("第1项"));
    compose(&mut r, "qq", normal);
    assert_eq!(key(&mut r, 0x0D, None, shift).1.as_deref(), Some("qq"));
}

#[test]
fn configured_pronounce_shortcut_reads_the_highlighted_candidate_without_touching_the_composition()
{
    let english = KeyModifiers {
        english_mode: true,
        ..KeyModifiers::default()
    };
    let more = KeyModifiers {
        ctrl: true,
        alt: true,
        win: true,
        ..KeyModifiers::default()
    };
    let ctrl_alt = KeyModifiers {
        ctrl: true,
        alt: true,
        ..KeyModifiers::default()
    };
    let mut r = router(4);
    // 缺省不绑定，测试里显式绑上 Ctrl + Alt + P
    r.config.pronounce = Some("ctrl+alt+p".parse().unwrap());
    compose(&mut r, "hello", english);
    let candidate = r.current_frame().candidates.items[0].text.clone();
    assert_eq!(candidate, "hello");
    let (outcome, commit, frame) = key(&mut r, 0x50, Some('p'), ctrl_alt);
    assert_eq!((outcome, commit), (KeyOutcome::Consumed, None));
    assert_eq!(r.engine.composition().text(), "hello");
    // 候选窗口不受影响，高亮仍在第一个
    assert_eq!(r.highlight, 0);
    assert_eq!(frame.candidates.items[0].text, "hello");
    // 多按了 Win 不算这个快捷键，仍归应用
    assert_eq!(
        key(&mut r, 0x50, Some('p'), more).0,
        KeyOutcome::Passthrough
    );
}

#[test]
fn pronounce_shortcut_passes_through_without_a_composition_or_candidates() {
    let ctrl_alt = KeyModifiers {
        ctrl: true,
        alt: true,
        ..KeyModifiers::default()
    };
    let mut r = router(4);
    r.config.pronounce = Some("ctrl+alt+p".parse().unwrap());
    // 没在组句：不接管，按键照常归应用
    assert_eq!(
        key(&mut r, 0x50, Some('p'), ctrl_alt).0,
        KeyOutcome::Passthrough
    );
    // 组句里还没有候选：也不接管
    compose(&mut r, "z", KeyModifiers::default());
    assert_eq!(r.engine.composition().text(), "z");
    assert!(r.current_frame().candidates.items.is_empty());
    assert_eq!(
        key(&mut r, 0x50, Some('p'), ctrl_alt).0,
        KeyOutcome::Passthrough
    );
}

/// 二三候选直选键只在普通拼音组句里生效：辅码态里按它不选第 2 个候选。
#[test]
fn quick_select_keys_skip_aux_state() {
    let mut router = router(5);
    router.config.quick_select = qingjian_platform::QuickSelectKeys {
        second: Some(','),
        third: Some('\''),
    };
    let normal = KeyModifiers::default();
    compose(&mut router, "qq", normal);
    assert_eq!(
        key(&mut router, 0xBC, Some(','), normal).1.as_deref(),
        Some("第2项")
    );
    compose(&mut router, "qq", normal);
    router.engine.enter_aux();
    assert_ne!(
        key(&mut router, 0xBC, Some(','), normal).1.as_deref(),
        Some("第2项")
    );
}

#[test]
fn configurable_separator_key_maps_to_core_separator_and_can_be_disabled() {
    let mut router = router(5);
    let normal = KeyModifiers::default();

    // 分词键改成 `\`：按 `\` 推入 Core 隔音符 `'`；`'` 不再分词，当标点先上屏候选
    router.config.separator_key = Some('\\');
    compose(&mut router, "ni", normal);
    let (outcome, commit, _) = key(&mut router, 0xDC, Some('\\'), normal);
    assert_eq!((outcome, commit), (KeyOutcome::Consumed, None));
    assert_eq!(router.engine.composition().text(), "ni'");
    key(&mut router, 0x1B, None, normal);
    compose(&mut router, "ni", normal);
    let (outcome, commit, _) = key(&mut router, 0xDE, Some('\''), normal);
    assert_eq!(outcome, KeyOutcome::Consumed);
    assert!(commit.is_some());
    assert!(router.engine.composition().is_empty());

    // 关掉分词键（标点上屏保持缺省）：`'` 同样不进缓冲区
    router.config.separator_key = None;
    compose(&mut router, "ni", normal);
    let (outcome, commit, _) = key(&mut router, 0xDE, Some('\''), normal);
    assert_eq!(outcome, KeyOutcome::Consumed);
    assert!(commit.is_some());
    assert!(router.engine.composition().is_empty());

    // 问字模式里的 `'` 是问题的一部分，不管分词键怎么配都进缓冲区
    compose(&mut router, "umu", normal);
    assert!(router.engine.question_mode());
    let (outcome, commit, _) = key(&mut router, 0xDE, Some('\''), normal);
    assert_eq!((outcome, commit), (KeyOutcome::Consumed, None));
    assert_eq!(router.engine.composition().text(), "umu'");
}
