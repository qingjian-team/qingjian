//! `surrounding.before` 透传给知意重排、鼠标与键盘部分选词保留 / 追加、
//! 删空 / 重置 / 切会话 / 失焦 / 隐私与密码框清零，以及缺省或空前文回退到 `context_memory_seconds`。

use std::sync::Arc;
use std::time::Duration;

use super::support::{
    RecordingChoice, SESSION, candidate_index, choice_engine, first, linux_caps, linux_click_text,
    linux_focus, linux_key, linux_reset, linux_router, linux_type, open_linux_session,
    tick_until_first, tick_until_scored,
};

#[test]
fn surrounding_before_forwards_to_choice_model_and_survives_partial_commits() {
    let (model, calls) = RecordingChoice::by_context(vec![
        ("维护合法", "权利"),
        ("集中精力", "全力"),
        ("前文你", "她"),
        ("键前文你", "她"),
        ("固定前文", "它"),
    ]);

    // 1. 真实 surrounding.before 决定知意重排结果，并在 hold_selections=true 的部分点选下保留
    let mut router = linux_router(choice_engine());
    router.attach_choice_model(Arc::clone(&model));

    linux_type(&mut router, SESSION.0, "quanli", Some(("维护合法", "后文")));
    assert_eq!(
        first(&tick_until_first(
            &mut router,
            "权利",
            Duration::from_secs(3)
        )),
        Some("权利")
    );
    assert_eq!(calls.lock().unwrap().last().unwrap().0, "维护合法");

    linux_reset(&mut router, SESSION.0);
    linux_type(&mut router, SESSION.0, "quanli", Some(("集中精力", "")));
    assert_eq!(
        first(&tick_until_first(
            &mut router,
            "全力",
            Duration::from_secs(3)
        )),
        Some("全力")
    );
    assert_eq!(calls.lock().unwrap().last().unwrap().0, "集中精力");

    linux_reset(&mut router, SESSION.0);
    let result = linux_type(&mut router, SESSION.0, "nita", Some(("固定前文", "")));
    let before_click = calls.lock().unwrap().len();
    let click = linux_click_text(&mut router, SESSION.0, &result, "你");
    assert!(click["KeyResult"]["commit"].is_null());
    assert_eq!(
        tick_until_scored(&mut router, &calls, before_click).0,
        "固定前文"
    );
    assert_eq!(
        first(&tick_until_first(&mut router, "它", Duration::from_secs(3))),
        Some("它")
    );

    // 2. hold_selections = false：鼠标部分选词立刻上屏「你」，剩余 ta 拿到拼接后的「前文你」
    let mut engine = choice_engine();
    engine.set_hold_selections(false);
    let mut router = linux_router(engine);
    router.attach_choice_model(Arc::clone(&model));
    let result = linux_type(&mut router, SESSION.0, "nita", Some(("前文", "")));
    let before_click = calls.lock().unwrap().len();
    let click = linux_click_text(&mut router, SESSION.0, &result, "你");
    assert_eq!(click["KeyResult"]["commit"], "你");
    assert_eq!(
        tick_until_scored(&mut router, &calls, before_click).0,
        "前文你"
    );
    assert_eq!(
        first(&tick_until_first(&mut router, "她", Duration::from_secs(3))),
        Some("她")
    );

    // 3. hold_selections = false：键盘数字键部分上屏「你」，插件送来的是上屏前前文，Server 应补拼「键前文你」
    let mut engine = choice_engine();
    engine.set_hold_selections(false);
    let mut router = linux_router(engine);
    router.attach_choice_model(model);
    let result = linux_type(&mut router, SESSION.0, "nita", Some(("键前文", "")));
    let digit = char::from_digit((candidate_index(&result, "你") + 1) as u32, 10)
        .expect("single-digit candidate index");
    let before_pick = calls.lock().unwrap().len();
    let picked = linux_key(
        &mut router,
        SESSION.0,
        digit as u32,
        Some(digit),
        Some(("键前文", "")),
    );
    assert_eq!(picked["KeyResult"]["commit"], "你");
    assert_eq!(
        tick_until_scored(&mut router, &calls, before_pick).0,
        "键前文你"
    );
    assert_eq!(
        first(&tick_until_first(&mut router, "她", Duration::from_secs(3))),
        Some("她")
    );

    // 4. Qt6 / Wayland 等应用行内拼音落入文本缓冲后，第 2 键起的 surrounding.before 会带上当前 preedit：
    //    Server 只在起组句那一键采光标前文，后续键带上的 preedit 不得覆盖已采到的干净前文。
    let (model, calls) = RecordingChoice::by_context(vec![("维护合法", "权利")]);
    let mut router = linux_router(choice_engine());
    router.attach_choice_model(model);
    let mut preedit = String::new();
    for ch in "quanli".chars() {
        let reported = format!("维护合法{preedit}");
        linux_key(
            &mut router,
            SESSION.0,
            ch.to_ascii_uppercase() as u32,
            Some(ch),
            Some((reported.as_str(), "")),
        );
        preedit.push(ch);
    }
    assert_eq!(
        first(&tick_until_first(
            &mut router,
            "权利",
            Duration::from_secs(3)
        )),
        Some("权利")
    );
    assert_eq!(calls.lock().unwrap().last().unwrap().0, "维护合法");
}

#[test]
fn surrounding_before_clears_on_empty_reset_switch_focus_out_and_private_fields() {
    let make_router = || {
        let (model, calls) = RecordingChoice::by_context(vec![
            ("旧前文", "权利"),
            ("敏感内容", "全力"),
            ("密码前文", "全力"),
        ]);
        let mut router = linux_router(choice_engine());
        router.attach_choice_model(model);
        (router, calls)
    };

    // 1. 退格删空组句后，下一段无 surrounding 时不得残留旧前文
    let (mut router, calls) = make_router();
    linux_type(&mut router, SESSION.0, "quanli", Some(("旧前文", "")));
    assert_eq!(tick_until_scored(&mut router, &calls, 0).0, "旧前文");
    for _ in 0..6 {
        linux_key(&mut router, SESSION.0, 0x08, None, Some(("旧前文", "")));
    }
    let count = calls.lock().unwrap().len();
    linux_type(&mut router, SESSION.0, "quanli", None);
    assert_eq!(tick_until_scored(&mut router, &calls, count).0, "");

    // 2. Reset（触发 stop_rescoring）清掉前文
    let (mut router, calls) = make_router();
    linux_type(&mut router, SESSION.0, "quanli", Some(("旧前文", "")));
    assert_eq!(tick_until_scored(&mut router, &calls, 0).0, "旧前文");
    linux_reset(&mut router, SESSION.0);
    let count = calls.lock().unwrap().len();
    linux_type(&mut router, SESSION.0, "quanli", None);
    assert_eq!(tick_until_scored(&mut router, &calls, count).0, "");

    // 3. 切到另一个会话（触发 stop_rescoring）不得继承会话 1 的前文
    let (mut router, calls) = make_router();
    open_linux_session(&mut router, 2, "second");
    linux_type(&mut router, SESSION.0, "quanli", Some(("旧前文", "")));
    assert_eq!(tick_until_scored(&mut router, &calls, 0).0, "旧前文");
    let count = calls.lock().unwrap().len();
    linux_type(&mut router, 2, "quanli", None);
    assert_eq!(tick_until_scored(&mut router, &calls, count).0, "");

    // 4. 同会话 Focus 失焦必须停掉重排计时并清掉 surrounding_before，焦点恢复后鼠标选词不得复用旧前文
    let (mut router, calls) = make_router();
    linux_type(&mut router, SESSION.0, "nita", Some(("旧前文", "")));
    linux_focus(&mut router, SESSION.0, false);
    assert_eq!(router.next_tick(), Duration::from_secs(1));
    std::thread::sleep(Duration::from_millis(80));
    router.tick();
    assert!(calls.lock().unwrap().is_empty());

    let restored = linux_focus(&mut router, SESSION.0, true);
    let click = linux_click_text(&mut router, SESSION.0, &restored, "你");
    assert!(click["KeyResult"]["commit"].is_null());
    // `surrounding_before` 已被失焦清空：不再复用「旧前文」，退回 Core 本会话刚选中的「你」
    let (context, _) = tick_until_scored(&mut router, &calls, 0);
    assert_eq!(context, "你");

    // 5. sensitive 隐私框：即使插件带了 surrounding，Server 也必须剥掉且不让模型看到
    let (mut router, calls) = make_router();
    linux_caps(&mut router, SESSION.0, true, false, false);
    linux_type(&mut router, SESSION.0, "quanli", Some(("敏感内容", "")));
    assert_eq!(tick_until_scored(&mut router, &calls, 0).0, "");

    // 6. password 密码框：整条输入直通不组句不重排；切回普通框后也不得残留密码前文
    let (mut router, calls) = make_router();
    linux_caps(&mut router, SESSION.0, false, true, false);
    let passthrough = linux_type(&mut router, SESSION.0, "quanli", Some(("密码前文", "")));
    assert_eq!(passthrough["KeyResult"]["outcome"], "Passthrough");
    std::thread::sleep(Duration::from_millis(80));
    router.tick();
    assert!(calls.lock().unwrap().is_empty());

    linux_caps(&mut router, SESSION.0, false, false, false);
    linux_type(&mut router, SESSION.0, "quanli", None);
    assert_eq!(tick_until_scored(&mut router, &calls, 0).0, "");
}

#[test]
fn missing_or_empty_surrounding_falls_back_to_context_memory_history() {
    let (model, calls) = RecordingChoice::by_context(vec![("合法", "权利")]);
    let mut engine = choice_engine();
    engine.set_context_memory(300);
    let mut router = linux_router(engine);
    router.attach_choice_model(model);

    // 先正常上屏「合法」写入会话历史
    linux_type(&mut router, SESSION.0, "hefa", None);
    let committed = linux_key(&mut router, SESSION.0, 0x20, Some(' '), None);
    assert_eq!(committed["KeyResult"]["commit"], "合法");

    // 1. surrounding 缺省（如 IBus 或不支持 surrounding 的 Wayland 应用）：退回会话历史「合法」
    let count = calls.lock().unwrap().len();
    linux_type(&mut router, SESSION.0, "quanli", None);
    assert_eq!(tick_until_scored(&mut router, &calls, count).0, "合法");
    assert_eq!(
        first(&tick_until_first(
            &mut router,
            "权利",
            Duration::from_secs(3)
        )),
        Some("权利")
    );

    // 2. 用 Esc 结束组句（保留会话历史），再给空串 surrounding.before：同样退回会话历史「合法」
    linux_key(&mut router, SESSION.0, 0x1B, None, None);
    let count = calls.lock().unwrap().len();
    linux_type(&mut router, SESSION.0, "ta", Some(("", "")));
    assert_eq!(tick_until_scored(&mut router, &calls, count).0, "合法");

    // 3. 应用给出非空 surrounding.before 时优先于会话历史
    linux_key(&mut router, SESSION.0, 0x1B, None, None);
    let count = calls.lock().unwrap().len();
    linux_type(&mut router, SESSION.0, "ta", Some(("应用前文", "")));
    assert_eq!(tick_until_scored(&mut router, &calls, count).0, "应用前文");

    // 4. context_memory_seconds 过期后，无 surrounding 时前文回空
    let (model, calls) = RecordingChoice::by_context(vec![("合法", "权利")]);
    let mut engine = choice_engine();
    engine.set_context_memory(1);
    let mut router = linux_router(engine);
    router.attach_choice_model(model);
    linux_type(&mut router, SESSION.0, "hefa", None);
    linux_key(&mut router, SESSION.0, 0x20, Some(' '), None);
    std::thread::sleep(Duration::from_millis(1100));
    linux_type(&mut router, SESSION.0, "quanli", None);
    assert_eq!(tick_until_scored(&mut router, &calls, 0).0, "");
}
