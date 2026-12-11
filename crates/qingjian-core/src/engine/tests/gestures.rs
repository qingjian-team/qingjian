//! 删除键手势在 Core 这边要保证的事：拖删一格删掉的东西，右滑一格能原样放回来。

use super::*;

/// 组句被退格删空之后，把删掉的字母一个个 push 回去，拼音与候选一起回来。
///
/// 安卓壳的右滑放回就是这条：拖删时一格记下一个字符（或一个音节），
/// 往回滑时逐格 `Engine::push` 回去，不整段重设缓冲区。
#[test]
fn pushing_letters_back_rebuilds_an_emptied_composition() {
    let mut engine = engine();
    engine.set_input("nihao");
    assert_eq!(engine.query().unwrap().marked_text(), "ni'hao");

    // 模拟左拖把拼音删空：删空之后没有可查的东西
    for _ in 0..8 {
        engine.backspace(false);
    }
    assert!(engine.query().is_err(), "删空之后不该还有候选");

    // 右拖放回：一格一个字母地放回，拼音与候选跟着回来
    for c in "nihao".chars() {
        engine.push(c);
    }
    assert_eq!(engine.query().unwrap().marked_text(), "ni'hao");
}

/// 删到一半再放回：回一格就是回到删之前的状态，不是憋到最后才一起回来。
#[test]
fn one_step_back_leaves_the_composition_at_the_previous_step() {
    let mut engine = engine();
    engine.set_input("nihao");
    assert_eq!(engine.query().unwrap().marked_text(), "ni'hao");

    engine.backspace(false);
    assert_eq!(engine.query().unwrap().marked_text(), "ni'ha");
    engine.backspace(false);
    assert_eq!(engine.query().unwrap().marked_text(), "ni'h");

    // 右滑一格：只补回一个字母
    engine.push('a');
    assert_eq!(engine.query().unwrap().marked_text(), "ni'ha");
    engine.push('o');
    assert_eq!(engine.query().unwrap().marked_text(), "ni'hao");
}
