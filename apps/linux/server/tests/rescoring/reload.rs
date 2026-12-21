//! 本地模型热加载集成测试：知意仅换档不卸载权重，切知意版本与 `tongbian` ↔ `zhiyi` 干净卸载旧模型。

use qingjian_core::{ChoiceTier, Engine};
use qingjian_dictionary::Dictionary;

use super::support::{
    Prefers, RecordingChoice, SESSION, choice_engine, linux_reset, linux_type, open_linux_session,
    temp_dir, tick_until_scored, wait_for_reload, watched_router, write_config,
};

#[test]
fn hot_reload_updates_zhiyi_tier_live_without_reloading_weights() {
    // 12 个同音候选，区分 saver(5) / balanced(9) / accurate(18) 三个窗口宽度与前文截断上限
    let dict = Dictionary::parse(
        "词零\tyi\t1200\n词一\tyi\t1100\n词二\tyi\t1000\n词三\tyi\t900\n\
         词四\tyi\t800\n词五\tyi\t700\n词六\tyi\t600\n词七\tyi\t500\n\
         词八\tyi\t400\n词九\tyi\t300\n词十\tyi\t200\n词十一\tyi\t100\n",
    )
    .unwrap();
    let dir = temp_dir("zhiyi-tier-live");
    let (mut router, config_path) = watched_router(
        &dir,
        Engine::new(dict),
        "[model]\nenabled = true\nname = \"zhiyi\"\nzhiyi_model = \"zhiyi-flash\"\nzhiyi_tier = \"saver\"\n",
    );
    open_linux_session(&mut router, SESSION.0, "tier-live");

    let (model, calls) = RecordingChoice::prefers("词十一");
    router.attach_choice_model(model);
    let long_before = "前".repeat(70);

    // saver：窗口 5 条、中文上文最多 32 字
    assert_eq!(router.choice_tier(), ChoiceTier::Saver);
    let count = calls.lock().unwrap().len();
    linux_type(&mut router, SESSION.0, "yi", Some((&long_before, "")));
    let (ctx, texts) = tick_until_scored(&mut router, &calls, count);
    assert_eq!((texts.len(), ctx.chars().count()), (5, 32));

    // 热切到 balanced：不卸载既有模型实例，窗口立即扩到 9 条、上文 64 字
    write_config(
        &config_path,
        "[model]\nenabled = true\nname = \"zhiyi\"\nzhiyi_model = \"zhiyi-flash\"\nzhiyi_tier = \"balanced\"\n",
        200,
    );
    wait_for_reload(&mut router, |r| r.choice_tier() == ChoiceTier::Balanced);
    assert!(router.has_choice_model());
    linux_reset(&mut router, SESSION.0);
    let count = calls.lock().unwrap().len();
    linux_type(&mut router, SESSION.0, "yi", Some((&long_before, "")));
    let (ctx, texts) = tick_until_scored(&mut router, &calls, count);
    assert_eq!((texts.len(), ctx.chars().count()), (9, 64));

    // 热切到 accurate：仍为同一模型实例，全部 12 条进入窗口且 70 字上文不再被截断
    write_config(
        &config_path,
        "[model]\nenabled = true\nname = \"zhiyi\"\nzhiyi_model = \"zhiyi-flash\"\nzhiyi_tier = \"accurate\"\n",
        300,
    );
    wait_for_reload(&mut router, |r| r.choice_tier() == ChoiceTier::Accurate);
    assert!(router.has_choice_model());
    linux_reset(&mut router, SESSION.0);
    let count = calls.lock().unwrap().len();
    linux_type(&mut router, SESSION.0, "yi", Some((&long_before, "")));
    let (ctx, texts) = tick_until_scored(&mut router, &calls, count);
    assert_eq!((texts.len(), ctx.chars().count()), (12, 70));

    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn hot_reload_transitions_between_tongbian_zhiyi_and_zhiyi_model() {
    let dir = temp_dir("model-transitions");
    let (mut router, config_path) = watched_router(
        &dir,
        choice_engine(),
        "[model]\nenabled = true\nname = \"zhiyi\"\nzhiyi_model = \"zhiyi-flash\"\n",
    );

    // 1. 切换 zhiyi_model：必须卸载旧知意模型
    let (model, _) = RecordingChoice::prefers("权利");
    router.attach_choice_model(model);
    assert!(router.has_choice_model());
    write_config(
        &config_path,
        "[model]\nenabled = true\nname = \"zhiyi\"\nzhiyi_model = \"zhiyi-feather\"\n",
        200,
    );
    wait_for_reload(&mut router, |r| !r.has_choice_model());

    // 2. zhiyi → tongbian：卸载知意模型
    let (model, _) = RecordingChoice::prefers("权利");
    router.attach_choice_model(model);
    assert!(router.has_choice_model());
    write_config(
        &config_path,
        "[model]\nenabled = true\nname = \"tongbian\"\nzhiyi_model = \"zhiyi-feather\"\n",
        300,
    );
    wait_for_reload(&mut router, |r| !r.has_choice_model());

    // 3. tongbian → zhiyi：卸载含章·通变整句模型
    router.attach_sentence_scorer(Box::new(Prefers("你它")));
    assert!(router.has_sentence_scorer());
    write_config(
        &config_path,
        "[model]\nenabled = true\nname = \"zhiyi\"\nzhiyi_model = \"zhiyi-feather\"\n",
        400,
    );
    wait_for_reload(&mut router, |r| !r.has_sentence_scorer());

    std::fs::remove_dir_all(&dir).unwrap();
}
