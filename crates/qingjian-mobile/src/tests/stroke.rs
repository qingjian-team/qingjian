use bamboo_slip::{TouchEvent, TouchPhase};
use qingjian_core::Engine;
use qingjian_dictionary::Dictionary;

use crate::tests::{find_key_center, tap_at};
use crate::{KeyAction, KeyboardMode, MobileKeyboard, ShellCommand, SurfaceMetrics};

fn stroke_keyboard() -> MobileKeyboard {
    let dict = Dictionary::parse(
        "中国\tzhong guo\t20000\n中\tzhong\t12000\n国\tguo\t11000\n木\tmu\t5000\n一\tyi\t30000\n不\tbu\t25000\n",
    )
    .expect("valid dict");
    let words = qingjian_dictionary::WordList::parse("hello\thello\t1000\n").expect("valid words");
    let mut engine = Engine::new(dict).with_english(words);
    engine.set_char_tables(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../assets/sample/chars"
    ));
    let mut kb = MobileKeyboard::from_engine(engine, SurfaceMetrics::default(), false)
        .expect("mobile keyboard init");
    kb.set_mode(KeyboardMode::Stroke);
    kb
}

#[test]
fn stroke_layout_keys_side_radicals_and_typing_end_to_end() {
    let mut kb = stroke_keyboard();
    assert_eq!(kb.mode(), KeyboardMode::Stroke);
    assert_eq!(
        KeyboardMode::from_raw(KeyboardMode::Stroke.as_raw()),
        KeyboardMode::Stroke
    );
    assert_eq!(KeyboardMode::Stroke.setting_value(), Some("STROKE"));
    assert!(kb.layout().side_bounds.is_some());

    // 核对 9 键键位：一 丨 丿 丶 乛 通配 分隔 ： ；
    for (code, digit, label) in [
        ('h', '1', "一"),
        ('s', '2', "丨"),
        ('p', '3', "丿"),
        ('n', '4', "丶"),
        ('z', '5', "乛"),
        ('?', '6', "通配"),
        ('\'', '7', "分隔"),
        (':', '8', ":"),
        (';', '9', ";"),
    ] {
        assert!(
            kb.layout()
                .keys
                .iter()
                .any(|k| { k.action == KeyAction::StrokeKey { code, digit } && k.label == label }),
            "笔画键盘缺少键 {label} ({code}/{digit})"
        );
    }

    // 空闲态左列是标点
    let (idle_side, _) = kb
        .layout()
        .build_side_slots_scrolled(kb.session().pinyin_choices(), 0.0);
    assert!(!idle_side.is_empty());
    assert!(!idle_side[0].is_pinyin);
    assert_eq!(idle_side[0].label, "，");

    // 敲一横 `h`：preedit 为「一」、首选「一」、左列切换为高频部首（含「扌」「木」）
    let (hx, hy) = find_key_center(&kb, |a| {
        *a == KeyAction::StrokeKey {
            code: 'h',
            digit: '1',
        }
    });
    let cmds = tap_at(&mut kb, 1, hx, hy, 100);
    assert!(cmds.is_empty());
    assert_eq!(kb.session().preedit(), "一");
    assert_eq!(kb.session().candidates()[0].word, "一");

    let (rad_side, _) = kb
        .layout()
        .build_side_slots_scrolled(kb.session().pinyin_choices(), 0.0);
    assert!(rad_side.iter().all(|s| s.is_pinyin));
    let wood_slot = rad_side
        .iter()
        .find(|s| s.label == "木")
        .expect("横起手部首列应包含「木」");
    let rx = wood_slot.x + wood_slot.width * 0.5;
    let ry = wood_slot.y + wood_slot.height * 0.5;

    // 点左侧栏「木」：直接补全为 一丨丿丶，首选变成「木」
    let cmds = tap_at(&mut kb, 2, rx, ry, 200);
    assert!(cmds.is_empty());
    assert_eq!(kb.session().preedit(), "一丨丿丶");
    assert_eq!(kb.session().candidates()[0].word, "木");

    // 空格上屏首候选「木」
    let (sx, sy) = find_key_center(&kb, |a| matches!(a, KeyAction::Space));
    let cmds = tap_at(&mut kb, 3, sx, sy, 300);
    assert_eq!(cmds, vec![ShellCommand::CommitText("木".to_owned())]);
    assert!(kb.session().preedit().is_empty());

    // 渲染一帧确保不 panic 且产生有效缓冲
    let dirty = kb.render().expect("render stroke keyboard");
    assert!(!dirty.is_empty());
    assert!(dirty.width > 0);
}

#[test]
fn stroke_wildcard_separator_punct_and_flick_digit() {
    let mut kb = stroke_keyboard();

    // 空闲态上滑「1 一」输出数字 "1"
    let (hx, hy) = find_key_center(&kb, |a| {
        *a == KeyAction::StrokeKey {
            code: 'h',
            digit: '1',
        }
    });
    let scale = kb.layout().scale;
    let _ = kb.on_touch(TouchEvent {
        id: 1,
        phase: TouchPhase::Down,
        x: hx,
        y: hy,
        time_ms: 10,
    });
    let _ = kb.on_touch(TouchEvent {
        id: 1,
        phase: TouchPhase::Move,
        x: hx,
        y: hy - 44.0 * scale,
        time_ms: 40,
    });
    let up = kb.on_touch(TouchEvent {
        id: 1,
        phase: TouchPhase::Up,
        x: hx,
        y: hy - 44.0 * scale,
        time_ms: 70,
    });
    assert_eq!(up.commands, vec![ShellCommand::CommitText("1".to_owned())]);

    // 点按「8 ：」与「9 ；」直接输出中文全角标点
    let (cx, cy) = find_key_center(&kb, |a| {
        *a == KeyAction::StrokeKey {
            code: ':',
            digit: '8',
        }
    });
    let cmds = tap_at(&mut kb, 2, cx, cy, 100);
    assert_eq!(cmds, vec![ShellCommand::CommitText("：".to_owned())]);

    let (semix, semiy) = find_key_center(&kb, |a| {
        *a == KeyAction::StrokeKey {
            code: ';',
            digit: '9',
        }
    });
    let cmds = tap_at(&mut kb, 3, semix, semiy, 200);
    assert_eq!(cmds, vec![ShellCommand::CommitText("；".to_owned())]);

    // 多字分隔连打：`丨乛一丨'丨乛一` → 命中「中国」
    let seq = [
        ('s', '2'),
        ('z', '5'),
        ('h', '1'),
        ('s', '2'),
        ('\'', '7'),
        ('s', '2'),
        ('z', '5'),
        ('h', '1'),
    ];
    for (idx, (code, digit)) in seq.into_iter().enumerate() {
        let (x, y) = find_key_center(&kb, |a| *a == KeyAction::StrokeKey { code, digit });
        let _ = tap_at(&mut kb, 10 + idx as u64, x, y, 300 + idx as u64 * 50);
    }
    assert_eq!(kb.session().preedit(), "丨乛一丨'丨乛一");
    assert!(
        kb.session().candidates().iter().any(|c| c.word == "中国"),
        "多字分隔笔画应命中「中国」"
    );

    // 切到英文态自动切回 QWERTY，切回中文恢复笔画九宫格
    let (lx, ly) = find_key_center(&kb, |a| matches!(a, KeyAction::ToggleLanguage));
    let _ = tap_at(&mut kb, 30, lx, ly, 900);
    assert!(!kb.session().chinese_mode());
    assert!(kb.layout().side_bounds.is_none());
    let (lx2, ly2) = find_key_center(&kb, |a| matches!(a, KeyAction::ToggleLanguage));
    let _ = tap_at(&mut kb, 31, lx2, ly2, 1000);
    assert!(kb.session().chinese_mode());
    assert!(kb.layout().side_bounds.is_some());
}

/// 点一串笔画键：`hspnz` 五种笔画与 `'` 分隔。
fn tap_strokes(kb: &mut MobileKeyboard, codes: &str, start_ms: u64) {
    for (idx, code) in codes.chars().enumerate() {
        let (x, y) = find_key_center(
            kb,
            |a| matches!(a, KeyAction::StrokeKey { code: key, .. } if *key == code),
        );
        let time = start_ms + idx as u64 * 50;
        assert!(tap_at(kb, 100 + idx as u64, x, y, time).is_empty());
    }
}

fn tap_action(
    kb: &mut MobileKeyboard,
    wanted: impl Fn(&KeyAction) -> bool,
    time: u64,
) -> Vec<ShellCommand> {
    let (x, y) = find_key_center(kb, wanted);
    tap_at(kb, 90, x, y, time)
}

fn committed(commands: &[ShellCommand]) -> String {
    commands
        .iter()
        .filter_map(|command| match command {
            ShellCommand::CommitText(text) => Some(text.as_str()),
            _ => None,
        })
        .collect()
}

/// 分隔连打没有整词时，标点、回车、切英文都先把每一段上完，标点落在最后；分次选词暂存开着关着一样。
#[test]
fn finishing_separated_strokes_commits_every_segment_first() {
    for hold in [true, false] {
        let endings = [
            (
                "木木：",
                KeyAction::StrokeKey {
                    code: ':',
                    digit: '8',
                },
            ),
            ("木木", KeyAction::Return),
            ("木木", KeyAction::ToggleLanguage),
        ];
        for (expected, ending) in endings {
            let mut kb = stroke_keyboard();
            kb.set_options_json(&format!(r#"{{"hold_selections":{hold}}}"#))
                .expect("valid options");
            kb.set_mode(KeyboardMode::Stroke);
            tap_strokes(&mut kb, "hspn'hspn", 100);
            assert_eq!(kb.session().preedit(), "一丨丿丶'一丨丿丶");
            let commands = tap_action(&mut kb, |a| *a == ending, 2000);
            assert_eq!(committed(&commands), expected, "hold = {hold}");
            assert!(kb.session().preedit().is_empty());
        }
    }
}

/// 哪一段没有候选就从那里原样收尾，前面选好的字不丢。
#[test]
fn a_segment_without_candidates_is_committed_as_typed() {
    let mut kb = stroke_keyboard();
    tap_strokes(&mut kb, "hspn'zzzzzzzzzzzz", 100);
    let commands = tap_action(&mut kb, |a| matches!(a, KeyAction::Return), 2000);
    assert_eq!(committed(&commands), "木乛乛乛乛乛乛乛乛乛乛乛乛");
}

/// 切到英文后回车上屏的是敲的字母，不是补全。
#[test]
fn return_in_english_keeps_the_typed_letters() {
    for mode in [KeyboardMode::Stroke, KeyboardMode::Zhuyin] {
        let mut kb = stroke_keyboard();
        kb.set_mode(mode);
        kb.set_english_candidates(true);
        let _ = tap_action(&mut kb, |a| matches!(a, KeyAction::ToggleLanguage), 100);
        for ch in "hel".chars() {
            let _ = kb.session_mut().push_letter(ch, false);
        }
        assert_eq!(kb.session().candidates()[0].word, "hello");
        let commands = tap_action(&mut kb, |a| matches!(a, KeyAction::Return), 2000);
        assert_eq!(committed(&commands), "hel");
    }
}
