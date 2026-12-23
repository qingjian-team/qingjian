//! 落点靠近邻键时的纠错：压边敲错的能纠回来，点在键中间的不动。

use qingjian_core::Engine;
use qingjian_dictionary::Dictionary;

use super::{find_key_center, tap_at};
use crate::{KeyAction, KeyboardMode, MobileKeyboard, ShellCommand, SurfaceMetrics};

fn find_key_slot(kb: &MobileKeyboard, pred: impl Fn(&KeyAction) -> bool) -> crate::KeySlot {
    kb.layout()
        .keys
        .iter()
        .find(|slot| pred(&slot.action))
        .cloned()
        .expect("expected key slot")
}

/// 在 `from_slot` 键帽内部靠近 `toward_slot` 的边缘位置取落点（仍落在 `from_slot` 矩形内，但明显压边）。
fn edge_point_toward(from_slot: &crate::KeySlot, toward_slot: &crate::KeySlot) -> (f32, f32) {
    let fx = from_slot.x + from_slot.width * 0.5;
    let fy = from_slot.y + from_slot.height * 0.5;
    let tx = toward_slot.x + toward_slot.width * 0.5;
    let ty = toward_slot.y + toward_slot.height * 0.5;
    let dx = tx - fx;
    let dy = ty - fy;
    let max_x = from_slot.width * 0.44;
    let max_y = from_slot.height * 0.44;
    let scale_x = if dx.abs() > 1e-3 {
        max_x / dx.abs()
    } else {
        f32::INFINITY
    };
    let scale_y = if dy.abs() > 1e-3 {
        max_y / dy.abs()
    } else {
        f32::INFINITY
    };
    let t = scale_x.min(scale_y).min(1.0);
    (fx + dx * t, fy + dy * t)
}

#[test]
fn qwerty_edge_tap_rescues_typo_while_center_tap_has_zero_hijack() {
    const DICT: &str = "\
你好\tni hao\t50000
你\tni\t40000
好\thao\t35000
米\tmi\t12000
密\tmi\t10000
";
    let make_kb = || {
        MobileKeyboard::from_engine(
            Engine::new(Dictionary::parse(DICT).unwrap()),
            SurfaceMetrics::default(),
            false,
        )
        .unwrap()
    };

    // 1. 中心点击 `m` + `i`：无压边提示，应稳稳出「米」，绝不被「你」劫持
    let mut kb_center = make_kb();
    for ch in ['m', 'i'] {
        let (x, y) = find_key_center(
            &kb_center,
            |a| matches!(a, KeyAction::Letter { ch: c, .. } if *c == ch),
        );
        let _ = tap_at(&mut kb_center, 1, x, y, 100);
    }
    assert_eq!(
        kb_center
            .session()
            .candidates()
            .first()
            .map(|c| c.word.as_str()),
        Some("米"),
        "中心点按 `mi` 应保持「米」，不得误劫持"
    );

    // 2. 压边点击 `m`（贴近 `n` 左侧边缘）+ 中心点击 `i`：短输入带上空间提示，候选应救回「你」
    let mut kb_edge = make_kb();
    let m_slot = find_key_slot(&kb_edge, |a| matches!(a, KeyAction::Letter { ch: 'm', .. }));
    let n_slot = find_key_slot(&kb_edge, |a| matches!(a, KeyAction::Letter { ch: 'n', .. }));
    let (mx, my) = edge_point_toward(&m_slot, &n_slot);
    let _ = tap_at(&mut kb_edge, 2, mx, my, 100);
    let (ix, iy) = find_key_center(&kb_edge, |a| matches!(a, KeyAction::Letter { ch: 'i', .. }));
    let _ = tap_at(&mut kb_edge, 2, ix, iy, 160);
    let words: Vec<&str> = kb_edge
        .session()
        .candidates()
        .iter()
        .map(|c| c.word.as_str())
        .collect();
    assert!(
        words.contains(&"你"),
        "压边点按 `m`(偏 `n`) + `i` 应把「你」救回候选列表，实际={words:?}"
    );

    // 3. 整句压边断尾：`nihao` 把 `i` 压边点成 `j`(靠 `i`) -> `njhao`，空间代价救回「你好」
    let mut kb_sent = make_kb();
    let i_slot = find_key_slot(&kb_sent, |a| matches!(a, KeyAction::Letter { ch: 'i', .. }));
    let j_slot = find_key_slot(&kb_sent, |a| matches!(a, KeyAction::Letter { ch: 'j', .. }));
    let (jx, jy) = edge_point_toward(&j_slot, &i_slot);
    let (nx, ny) = find_key_center(&kb_sent, |a| matches!(a, KeyAction::Letter { ch: 'n', .. }));
    let _ = tap_at(&mut kb_sent, 3, nx, ny, 100);
    let _ = tap_at(&mut kb_sent, 3, jx, jy, 150);
    for ch in ['h', 'a', 'o'] {
        let (x, y) = find_key_center(
            &kb_sent,
            |a| matches!(a, KeyAction::Letter { ch: c, .. } if *c == ch),
        );
        let _ = tap_at(&mut kb_sent, 3, x, y, 200);
    }
    assert_eq!(
        kb_sent
            .session()
            .candidates()
            .first()
            .map(|c| c.word.as_str()),
        Some("你好"),
        "压边误触 `njhao` 应救回首选「你好」"
    );
}

#[test]
fn nine_key_dead_end_and_edge_tap_rescue_with_clean_commit() {
    let dict = Dictionary::parse(
        "\
你好\tni hao\t50000
世界\tshi jie\t45000
我们\two men\t48000
我\two\t40000
们\tmen\t30000
你\tni\t35000
好\thao\t35000
看\tkan\t8000
机\tji\t8000
",
    )
    .unwrap();
    let mut kb =
        MobileKeyboard::from_engine(Engine::new(dict), SurfaceMetrics::default(), false).unwrap();
    let _ = kb.set_mode(KeyboardMode::NineKey);

    // 1. 断尾兜底（物理邻键替换）：`wo men` = `96 636`，末位 `6` 误按成邻键 `9` -> `96639`（断尾无完整路径），救回「我们」
    for d in ['9', '6', '6', '3', '9'] {
        let (x, y) = find_key_center(&kb, |a| matches!(a, KeyAction::NineKeyDigit(c) if *c == d));
        let _ = tap_at(&mut kb, 1, x, y, 100);
    }
    let first_word = kb.session().candidates().first().map(|c| c.word.as_str());
    assert_eq!(
        first_word,
        Some("我们"),
        "九宫格断尾邻键替换 `96639` 应救回首选「我们」"
    );
    // 选上屏后缓冲区应彻底清空，不留残余数字
    let committed = kb.session_mut().select_candidate(0);
    assert_eq!(committed, vec![ShellCommand::CommitText("我们".to_owned())]);
    assert!(!kb.session().is_composing());

    // 2. 断尾兜底（相邻换位）：`ni hao` = `64 426`，把 `26` 按反成 `62` -> `64462`（中间 `46` 无法完整切分），换位救回「你好」
    for d in ['6', '4', '4', '6', '2'] {
        let (x, y) = find_key_center(&kb, |a| matches!(a, KeyAction::NineKeyDigit(c) if *c == d));
        let _ = tap_at(&mut kb, 2, x, y, 200);
    }
    assert_eq!(
        kb.session().candidates().first().map(|c| c.word.as_str()),
        Some("你好"),
        "九宫格断尾换位 `64462` 应救回首选「你好」"
    );
    let _ = kb.session_mut().select_candidate(0);
    assert!(!kb.session().is_composing());

    // 3. 九宫格压边触控备选：`ni hao` = `64 426`，把首位 `6` 压边误按到 `5`(紧贴 `6` 右边缘) -> `54426`
    let slot5 = find_key_slot(&kb, |a| matches!(a, KeyAction::NineKeyDigit('5')));
    let slot6 = find_key_slot(&kb, |a| matches!(a, KeyAction::NineKeyDigit('6')));
    let (e5x, e5y) = edge_point_toward(&slot5, &slot6);
    let _ = tap_at(&mut kb, 3, e5x, e5y, 300);
    for d in ['4', '4', '2', '6'] {
        let (x, y) = find_key_center(&kb, |a| matches!(a, KeyAction::NineKeyDigit(c) if *c == d));
        let _ = tap_at(&mut kb, 3, x, y, 360);
    }
    assert_eq!(
        kb.session().candidates().first().map(|c| c.word.as_str()),
        Some("你好"),
        "九宫格压边 `5(靠6)4426` 应救回首选「你好」"
    );
}
