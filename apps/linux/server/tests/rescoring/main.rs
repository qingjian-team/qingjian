//! 本地模型（含章·通变与知意选词）重排：停顿后重排换首选、动过高亮不换、组句中途接上补排；
//! 插件定时 Poll 回的帧内容没变时展示身份不变，重排换了顺序才推进。

mod reload;
mod support;
mod surrounding;

use std::time::Duration;

use qingjian_platform::protocol::{ClientMessage, KeyEvent, KeyModifiers};
use serde_json::{Value, json};

use self::support::{
    Prefers, RecordingChoice, SESSION, choice_engine, engine, first, json_first, linux_key,
    linux_reset, linux_router, linux_type, poll_json, poll_until_json_first, press, router_with,
    router_with_scorer, tick_until_first, type_letters,
};

#[test]
fn local_model_rescoring_reorders_sentence_after_pause() {
    let mut router = router_with_scorer("你它");
    let frame = type_letters(&mut router, "nita");
    // 按键时只按词级模型：他 的词频高，首选是「你他」
    assert_eq!(first(&frame), Some("你他"));
    // 在等防抖，主循环该在 80 ms 内醒来
    assert!(router.next_tick() <= Duration::from_millis(80));

    let frame = tick_until_first(&mut router, "你它", Duration::from_secs(3));
    assert_eq!(
        first(&frame),
        Some("你它"),
        "停顿后模型偏爱的整句应换到首位，实际：{:?}",
        frame.candidates.items
    );
    // 换完不再等；空闲节拍回到落盘学习的一秒
    assert_eq!(router.next_tick(), Duration::from_secs(1));
}

#[test]
fn local_model_does_not_touch_a_navigated_page() {
    let mut router = router_with_scorer("你它");
    type_letters(&mut router, "nita");
    // 用户动过高亮（下方向键）：模型的结果只留在缓存里，不换正在看的这页
    let frame = press(
        &mut router,
        KeyEvent::new(0x28, None, KeyModifiers::default()),
    );
    assert_eq!(first(&frame), Some("你他"));
    // 防抖 80 ms + 假模型立即回分，300 ms 足够等到结果；首选仍是原来的
    let frame = tick_until_first(&mut router, "你它", Duration::from_millis(300));
    assert_eq!(first(&frame), Some("你他"));
}

#[test]
fn model_attached_during_composition_rescores_the_current_round() {
    // 模型还在后台加载时用户已经在组句：这一轮的查询从没见过打分器
    let mut router = router_with(engine());
    let frame = type_letters(&mut router, "nita");
    assert_eq!(first(&frame), Some("你他"));
    assert_eq!(router.next_tick(), Duration::from_secs(1));

    // 加载完成接上：不用再敲键，这一轮也补一次重排
    router.attach_sentence_scorer(Box::new(Prefers("你它")));
    assert!(router.next_tick() <= Duration::from_millis(80));
    let frame = tick_until_first(&mut router, "你它", Duration::from_secs(3));
    assert_eq!(first(&frame), Some("你它"));
}

#[test]
fn poll_keeps_the_display_identity_until_the_frame_changes() {
    let mut router = router_with(engine());
    router.handle_linux(json!({"DisplayReporting": {"session": 1, "identity": {"generation": 2, "context": "first", "revision": 0}}}));
    let mut shown = Value::Null;
    for c in "nita".chars() {
        let key = ClientMessage::Key {
            session: SESSION,
            event: KeyEvent::new(
                c.to_ascii_uppercase() as u32,
                Some(c),
                KeyModifiers::default(),
            ),
        };
        shown = router
            .handle_linux(serde_json::to_value(key).unwrap())
            .unwrap()["KeyResult"]["identity"]
            .take();
    }
    // 组句期间插件每 80 ms 问一次：内容没变就沿用身份，插件不重画、不重复回报曝光
    for _ in 0..3 {
        let update = poll_json(&mut router);
        assert_eq!(update["Update"]["identity"], shown);
        assert_eq!(json_first(&update, "Update"), Some("你他"));
    }

    // 模型接上、重排换了顺序：这一帧才是新的展示，版本号推进
    router.attach_sentence_scorer(Box::new(Prefers("你它")));
    let changed = poll_until_json_first(&mut router, "你它", Duration::from_secs(3));
    assert_eq!(json_first(&changed, "Update"), Some("你它"));
    assert!(changed["Update"]["identity"]["revision"].as_u64() > shown["revision"].as_u64());
    // 换完之后再问：又是沿用
    assert_eq!(
        poll_json(&mut router)["Update"]["identity"],
        changed["Update"]["identity"]
    );
}

#[test]
fn choice_model_reranks_after_pause_and_respects_navigation() {
    let mut router = linux_router(choice_engine());
    let (model, _) = RecordingChoice::prefers("权利");
    router.attach_choice_model(model);
    assert!(router.has_choice_model());

    // 停顿前按静态词频：权力 > 权利 > 全力
    let result = linux_type(&mut router, SESSION.0, "quanli", None);
    let shown_identity = result["KeyResult"]["identity"].clone();
    assert_eq!(json_first(&result, "KeyResult"), Some("权力"));
    assert!(router.next_tick() <= Duration::from_millis(80));

    let reranked = poll_until_json_first(&mut router, "权利", Duration::from_secs(3));
    assert_eq!(json_first(&reranked, "Update"), Some("权利"));
    assert!(
        reranked["Update"]["identity"]["revision"].as_u64() > shown_identity["revision"].as_u64()
    );
    assert_eq!(router.next_tick(), Duration::from_secs(1));

    // 清空后再打并立刻动高亮：模型结果不得改写正在浏览的这一页
    linux_reset(&mut router, SESSION.0);
    let (model, _) = RecordingChoice::prefers("全力");
    router.attach_choice_model(model);
    linux_type(&mut router, SESSION.0, "quanli", None);
    let navigated = linux_key(&mut router, SESSION.0, 0x28, None, None);
    assert_eq!(json_first(&navigated, "KeyResult"), Some("权力"));
    let frame = tick_until_first(&mut router, "全力", Duration::from_millis(300));
    assert_eq!(first(&frame), Some("权力"));
}

#[test]
fn choice_model_attached_during_composition_rescores_current_round() {
    let mut router = linux_router(choice_engine());
    let initial = linux_type(&mut router, SESSION.0, "quanli", None);
    assert_eq!(json_first(&initial, "KeyResult"), Some("权力"));
    assert_eq!(router.next_tick(), Duration::from_secs(1));

    // 模型加载完成接上：无需再敲键，这一轮补跑知意重排
    let (model, _) = RecordingChoice::prefers("全力");
    router.attach_choice_model(model);
    assert!(router.next_tick() <= Duration::from_millis(80));
    assert_eq!(
        first(&tick_until_first(
            &mut router,
            "全力",
            Duration::from_secs(3)
        )),
        Some("全力")
    );
}
