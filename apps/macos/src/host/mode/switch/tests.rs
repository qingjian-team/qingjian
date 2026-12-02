//! `ModeSwitch` 单击 / 双击 Shift 判定、默认英文与按应用记忆的单元测试。

use std::time::{Duration, Instant};

use super::ModeSwitch;

const LEFT_SHIFT: u16 = 56;

fn enabled() -> ModeSwitch {
    let mut switch = ModeSwitch::default();
    switch.apply_policy(true, false, false, false);
    switch
}

#[test]
fn a_bounce_right_after_switching_is_ignored() {
    let mut switch = enabled();
    let start = Instant::now();
    let at = |ms| start + Duration::from_millis(ms);
    assert!(!switch.shift_event_at(LEFT_SHIFT, true, at(0)));
    assert!(switch.shift_event_at(LEFT_SHIFT, false, at(80)));
    // 松开后 10 ms 补来的一对按下 / 抬起
    assert!(!switch.shift_event_at(LEFT_SHIFT, true, at(90)));
    assert!(!switch.shift_event_at(LEFT_SHIFT, false, at(95)));
    assert!(switch.english());
    // 冷却过后的下一次单击照常切回
    assert!(!switch.shift_event_at(LEFT_SHIFT, true, at(400)));
    assert!(switch.shift_event_at(LEFT_SHIFT, false, at(480)));
    assert!(!switch.english());
}

#[test]
fn holding_shift_too_long_is_not_a_tap() {
    let mut switch = enabled();
    let start = Instant::now();
    assert!(!switch.shift_event_at(LEFT_SHIFT, true, start));
    assert!(!switch.shift_event_at(LEFT_SHIFT, false, start + Duration::from_millis(900)));
    assert!(!switch.english());
}

#[test]
fn double_shift_toggles_the_third_input_method() {
    let mut switch = enabled();
    switch.set_third_enabled(true);
    let start = Instant::now();
    let at = |ms| start + Duration::from_millis(ms);
    assert!(!switch.shift_event_at(LEFT_SHIFT, true, at(0)));
    assert!(!switch.shift_event_at(LEFT_SHIFT, false, at(40)));
    assert!(!switch.english(), "第一下待定，不先闪英文");
    assert!(!switch.shift_event_at(LEFT_SHIFT, true, at(90)));
    assert!(switch.shift_event_at(LEFT_SHIFT, false, at(120)));
    assert!(switch.vietnamese());
    assert!(!switch.english());
    assert!(!switch.shift_event_at(LEFT_SHIFT, true, at(220)));
    assert!(!switch.shift_event_at(LEFT_SHIFT, false, at(250)));
    assert!(!switch.shift_event_at(LEFT_SHIFT, true, at(300)));
    assert!(switch.shift_event_at(LEFT_SHIFT, false, at(330)));
    assert!(switch.english());
    assert!(!switch.vietnamese());
}

#[test]
fn double_shift_works_without_single_shift_switching() {
    let mut switch = ModeSwitch::default();
    switch.set_third_enabled(true);
    let start = Instant::now();
    let at = |ms| start + Duration::from_millis(ms);
    assert!(!switch.shift_event_at(LEFT_SHIFT, true, at(0)));
    assert!(!switch.shift_event_at(LEFT_SHIFT, false, at(40)));
    assert!(!switch.english());
    assert!(!switch.shift_event_at(LEFT_SHIFT, true, at(90)));
    assert!(switch.shift_event_at(LEFT_SHIFT, false, at(120)));
    assert!(switch.vietnamese());
}

#[test]
fn a_fast_human_double_tap_is_not_mistaken_for_keyboard_bounce() {
    let mut switch = enabled();
    switch.set_third_enabled(true);
    let start = Instant::now();
    let at = |ms| start + Duration::from_millis(ms);
    assert!(!switch.shift_event_at(LEFT_SHIFT, true, at(0)));
    assert!(!switch.shift_event_at(LEFT_SHIFT, false, at(30)));
    assert!(!switch.shift_event_at(LEFT_SHIFT, true, at(80)));
    assert!(switch.shift_event_at(LEFT_SHIFT, false, at(110)));
    assert!(switch.vietnamese());
}

#[test]
fn cooldown_is_150ms_without_double_shift_and_50ms_with_it() {
    let start = Instant::now();
    let at = |ms| start + Duration::from_millis(ms);

    let mut single = enabled();
    assert!(!single.shift_event_at(LEFT_SHIFT, true, at(0)));
    assert!(single.shift_event_at(LEFT_SHIFT, false, at(60)));
    // 距上次切换 100 ms：没开双击时仍按原来的 150 ms 防抖丢掉。
    assert!(!single.shift_event_at(LEFT_SHIFT, true, at(160)));
    assert!(!single.shift_event_at(LEFT_SHIFT, false, at(210)));
    assert!(single.english());

    let mut double = enabled();
    double.set_third_enabled(true);
    assert!(!double.shift_event_at(LEFT_SHIFT, true, at(0)));
    assert!(!double.shift_event_at(LEFT_SHIFT, false, at(40)));
    // 距上次边沿超过 50 ms，且第二次抬起仍在首个抬起后的 400 ms 内。
    assert!(!double.shift_event_at(LEFT_SHIFT, true, at(100)));
    assert!(double.shift_event_at(LEFT_SHIFT, false, at(130)));
    assert!(double.vietnamese());
}

#[test]
fn single_shift_returns_to_the_last_foreign_language() {
    let mut switch = enabled();
    switch.set_third_enabled(true);
    let start = Instant::now();
    let at = |ms| start + Duration::from_millis(ms);

    assert!(!switch.shift_event_at(LEFT_SHIFT, true, at(0)));
    assert!(!switch.shift_event_at(LEFT_SHIFT, false, at(30)));
    assert!(!switch.resolve_pending_at(at(429)));
    assert!(switch.resolve_pending_at(at(430)));
    assert!(switch.english());

    assert!(!switch.shift_event_at(LEFT_SHIFT, true, at(550)));
    assert!(!switch.shift_event_at(LEFT_SHIFT, false, at(580)));
    assert!(switch.resolve_pending_at(at(980)));
    assert!(!switch.english());

    // 中文双击换到另一个外文（越南语），不经过英文中间态。
    assert!(!switch.shift_event_at(LEFT_SHIFT, true, at(1100)));
    assert!(!switch.shift_event_at(LEFT_SHIFT, false, at(1130)));
    assert!(!switch.shift_event_at(LEFT_SHIFT, true, at(1380)));
    assert!(switch.shift_event_at(LEFT_SHIFT, false, at(1410)));
    assert!(switch.vietnamese());

    assert!(!switch.shift_event_at(LEFT_SHIFT, true, at(1520)));
    assert!(!switch.shift_event_at(LEFT_SHIFT, false, at(1550)));
    assert!(switch.resolve_pending_at(at(1950)));
    assert!(!switch.vietnamese());
    assert!(!switch.shift_event_at(LEFT_SHIFT, true, at(2070)));
    assert!(!switch.shift_event_at(LEFT_SHIFT, false, at(2100)));
    assert!(switch.resolve_pending_at(at(2500)));
    assert!(switch.vietnamese(), "中文单击回到上次外文越南语");
}

#[test]
fn shift_single_does_nothing_when_only_double_shift_is_enabled() {
    let mut switch = ModeSwitch::default();
    switch.set_third_enabled(true);
    let start = Instant::now();
    let at = |ms| start + Duration::from_millis(ms);

    assert!(!switch.shift_event_at(LEFT_SHIFT, true, at(0)));
    assert!(!switch.shift_event_at(LEFT_SHIFT, false, at(30)));
    assert!(!switch.resolve_pending_at(at(430)));
    assert!(!switch.english());
    assert!(!switch.vietnamese());
}

#[test]
fn apps_remember_independent_modes_case_insensitively() {
    let mut switch = ModeSwitch::default();
    switch.apply_policy(true, false, false, true);
    let start = Instant::now();
    let at = |ms| start + Duration::from_millis(ms);

    // 首次进入两个应用均用默认中文
    assert!(!switch.activate_app(Some("com.tencent.xinWeChat")));
    assert!(!switch.english());
    assert!(!switch.activate_app(Some("com.apple.Terminal")));
    assert!(!switch.english());

    // 终端内单击 Shift 切英文
    assert!(!switch.shift_event_at(LEFT_SHIFT, true, at(0)));
    assert!(switch.shift_event_at(LEFT_SHIFT, false, at(40)));
    assert!(switch.english());

    // 切回微信恢复中文，再回终端（大小写不同）恢复英文
    assert!(switch.activate_app(Some("com.tencent.xinWeChat")));
    assert!(!switch.english());
    assert!(switch.activate_app(Some("COM.APPLE.TERMINAL")));
    assert!(switch.english());
}

#[test]
fn unknown_app_does_not_overwrite_known_app_memory() {
    let mut switch = ModeSwitch::default();
    switch.apply_policy(true, false, true, true);
    let start = Instant::now();
    let at = |ms| start + Duration::from_millis(ms);

    // 默认英文，微信切到中文
    assert!(!switch.activate_app(Some("com.tencent.xinWeChat")));
    assert!(switch.english());
    assert!(!switch.shift_event_at(LEFT_SHIFT, true, at(0)));
    assert!(switch.shift_event_at(LEFT_SHIFT, false, at(40)));
    assert!(!switch.english());

    // 未知宿主用默认英文，且切换不污染微信记录
    assert!(switch.activate_app(None));
    assert!(switch.english());
    assert!(!switch.activate_app(Some("")));
    assert!(switch.english());

    // 回到微信仍是中文
    assert!(switch.activate_app(Some("com.tencent.xinWeChat")));
    assert!(!switch.english());
}

#[test]
fn only_mode_policy_changes_reset_remembered_modes() {
    let mut switch = ModeSwitch::default();
    switch.apply_policy(true, false, false, true);
    let start = Instant::now();
    let at = |ms| start + Duration::from_millis(ms);

    switch.activate_app(Some("com.apple.Terminal"));
    assert!(!switch.shift_event_at(LEFT_SHIFT, true, at(0)));
    assert!(switch.shift_event_at(LEFT_SHIFT, false, at(40)));
    assert!(switch.english());

    // 无关配置重载（策略未变）不能冲掉当前和记住的模式
    switch.apply_policy(true, false, false, true);
    assert!(switch.english());
    assert!(switch.activate_app(Some("com.tencent.xinWeChat")));
    assert!(!switch.english());
    assert!(switch.activate_app(Some("com.apple.Terminal")));
    assert!(switch.english());

    // 切换 default_english 策略后清空记忆，并按新默认初始化
    switch.apply_policy(true, false, true, true);
    assert!(switch.english());
    assert!(!switch.activate_app(Some("com.tencent.xinWeChat")));
    assert!(switch.english());

    // 关掉按应用记忆后清空并退回全局
    switch.apply_policy(true, false, false, false);
    assert!(!switch.english());
}

#[test]
fn per_app_memory_is_inactive_without_shift_switch() {
    let mut switch = ModeSwitch::default();
    switch.apply_policy(false, false, true, true);
    assert!(!switch.english());
    assert!(!switch.activate_app(Some("com.apple.Terminal")));
    assert!(!switch.english());
}

#[test]
fn double_shift_vietnamese_is_remembered_per_app() {
    let mut switch = ModeSwitch::default();
    switch.apply_policy(true, false, false, true);
    switch.set_third_enabled(true);
    let start = Instant::now();
    let at = |ms| start + Duration::from_millis(ms);

    switch.activate_app(Some("com.apple.Notes"));
    assert!(!switch.shift_event_at(LEFT_SHIFT, true, at(0)));
    assert!(!switch.shift_event_at(LEFT_SHIFT, false, at(30)));
    assert!(!switch.shift_event_at(LEFT_SHIFT, true, at(90)));
    assert!(switch.shift_event_at(LEFT_SHIFT, false, at(120)));
    assert!(switch.vietnamese());

    // 切去微信恢复中文，再回备忘录恢复越南语
    assert!(switch.activate_app(Some("com.tencent.xinWeChat")));
    assert!(!switch.vietnamese());
    assert!(!switch.english());
    assert!(switch.activate_app(Some("com.apple.Notes")));
    assert!(switch.vietnamese());

    // 策略重置会清掉「上次外文为越南语」历史，再从中文单击 Shift 应回到英文
    assert!(!switch.shift_event_at(LEFT_SHIFT, true, at(220)));
    assert!(!switch.shift_event_at(LEFT_SHIFT, false, at(250)));
    assert!(switch.resolve_pending_at(at(650)));
    assert!(!switch.vietnamese());
    switch.apply_policy(true, false, false, false);
    assert!(!switch.shift_event_at(LEFT_SHIFT, true, at(800)));
    assert!(!switch.shift_event_at(LEFT_SHIFT, false, at(830)));
    assert!(switch.resolve_pending_at(at(1230)));
    assert!(switch.english());
    assert!(!switch.vietnamese());
}

#[test]
fn default_english_survives_reset_and_activate_app_without_per_app_memory() {
    let mut switch = ModeSwitch::default();
    let start = Instant::now();
    let at = |ms| start + Duration::from_millis(ms);

    // 模拟 activateServer 顺序：首次 apply_policy -> reset -> activate_app
    switch.apply_policy(true, false, true, false);
    switch.reset();
    assert!(!switch.activate_app(Some("com.apple.Terminal")));
    assert!(
        switch.english(),
        "只开默认英文、未开按应用记忆时，首次激活仍应为英文"
    );

    // 切到中文后，跨应用再次 reset + activate_app 应保持全局中文，不重置回英文
    assert!(!switch.shift_event_at(LEFT_SHIFT, true, at(0)));
    assert!(switch.shift_event_at(LEFT_SHIFT, false, at(40)));
    assert!(!switch.english());
    switch.reset();
    assert!(!switch.activate_app(Some("com.tencent.xinWeChat")));
    assert!(!switch.english());
}

#[test]
fn switching_app_clears_pending_shift_and_pending_tap() {
    let mut switch = ModeSwitch::default();
    switch.apply_policy(true, false, false, true);
    let start = Instant::now();
    let at = |ms| start + Duration::from_millis(ms);

    // 场景 1：应用 A 按下 Shift 未抬起就切到应用 B，B 内抬起不构成单击
    switch.activate_app(Some("com.tencent.xinWeChat"));
    assert!(!switch.shift_event_at(LEFT_SHIFT, true, at(0)));
    assert!(!switch.activate_app(Some("com.apple.Terminal")));
    assert!(!switch.shift_event_at(LEFT_SHIFT, false, at(40)));
    assert!(!switch.english());

    // 场景 2：开启双击 Shift 时，应用 A 第一下单击待定期间切到应用 B，pending_tap 必须作废
    switch.set_third_enabled(true);
    switch.activate_app(Some("com.tencent.xinWeChat"));
    assert!(!switch.shift_event_at(LEFT_SHIFT, true, at(300)));
    assert!(!switch.shift_event_at(LEFT_SHIFT, false, at(330)));
    assert!(switch.has_pending_tap());
    assert!(!switch.activate_app(Some("com.apple.Terminal")));
    assert!(!switch.has_pending_tap());
    // B 内再敲一次 Shift 只是新的一次待定，不会与 A 的第一下拼成双击越南语
    assert!(!switch.shift_event_at(LEFT_SHIFT, true, at(400)));
    assert!(!switch.shift_event_at(LEFT_SHIFT, false, at(430)));
    assert!(!switch.vietnamese());
    assert!(switch.has_pending_tap());
}

#[test]
fn disabling_third_input_clears_remembered_vietnamese_for_all_apps() {
    let mut switch = ModeSwitch::default();
    switch.apply_policy(true, false, false, true);
    switch.set_third_enabled(true);
    let start = Instant::now();
    let at = |ms| start + Duration::from_millis(ms);

    switch.activate_app(Some("com.apple.Notes"));
    assert!(!switch.shift_event_at(LEFT_SHIFT, true, at(0)));
    assert!(!switch.shift_event_at(LEFT_SHIFT, false, at(30)));
    assert!(!switch.shift_event_at(LEFT_SHIFT, true, at(90)));
    assert!(switch.shift_event_at(LEFT_SHIFT, false, at(120)));
    assert!(switch.vietnamese());

    // 切去别的应用后关闭第三输入法，再重新开启并切回备忘录，旧的越南语记忆已被清掉
    assert!(switch.activate_app(Some("com.tencent.xinWeChat")));
    switch.set_third_enabled(false);
    switch.set_third_enabled(true);
    assert!(!switch.activate_app(Some("com.apple.Notes")));
    assert!(!switch.vietnamese());
    assert!(!switch.english());
}

#[test]
fn policy_change_while_only_double_shift_is_enabled_preserves_vietnamese() {
    let mut switch = ModeSwitch::default();
    switch.apply_policy(false, false, false, false);
    switch.set_third_enabled(true);
    let start = Instant::now();
    let at = |ms| start + Duration::from_millis(ms);

    assert!(!switch.shift_event_at(LEFT_SHIFT, true, at(0)));
    assert!(!switch.shift_event_at(LEFT_SHIFT, false, at(30)));
    assert!(!switch.shift_event_at(LEFT_SHIFT, true, at(90)));
    assert!(switch.shift_event_at(LEFT_SHIFT, false, at(120)));
    assert!(switch.vietnamese());

    // 未开单击 Shift 时仅改动 default_english / remember_per_app，不应把正在用的越南语打回中文
    switch.apply_policy(false, false, true, true);
    assert!(switch.vietnamese());
    assert!(!switch.english());

    // 关掉英文总开关后则必须一并退出越南语
    switch.apply_policy(false, true, true, true);
    assert!(!switch.vietnamese());
    assert!(!switch.english());
    assert!(switch.english_off());
}

#[test]
fn english_off_clears_english_vietnamese_and_remembered_modes() {
    let mut switch = ModeSwitch::default();
    switch.apply_policy(true, false, false, true);
    let start = Instant::now();
    let at = |ms| start + Duration::from_millis(ms);

    switch.activate_app(Some("com.apple.Terminal"));
    assert!(!switch.shift_event_at(LEFT_SHIFT, true, at(0)));
    assert!(switch.shift_event_at(LEFT_SHIFT, false, at(40)));
    assert!(switch.english());

    // 关闭英文总开关：清掉当前英文与按应用记忆
    switch.apply_policy(false, true, false, true);
    assert!(!switch.english());
    assert!(switch.english_off());

    // 重新打开英文开关后不恢复旧记忆
    switch.apply_policy(true, false, false, true);
    assert!(!switch.activate_app(Some("com.apple.Terminal")));
    assert!(!switch.english());
}
