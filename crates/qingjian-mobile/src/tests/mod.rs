//! `qingjian-mobile` 端到端单元测试：覆盖全键盘/九宫格打字、双指重叠防丢键、上滑角标、
//! 退格长按连删、地球键、脏矩形局部渲染、零拷贝 strided 写回与 C FFI 全生命周期。

mod backspace;
mod candidate_batches;
mod clipboard;
mod custom_schemes;
mod delete_drag;
mod ffi;
mod follow_up;
mod interaction;
mod layout;
mod options;
mod overlays;
mod panel;
mod render;
mod session;
mod spatial_typo;
mod split;
mod strip;
mod stroke;
mod symbol_prefs;
mod top_bar;
mod typing;

use bamboo_slip::{TouchEvent, TouchPhase};
use qingjian_core::Engine;
use qingjian_dictionary::Dictionary;

use crate::{KeyAction, MobileKeyboard, ShellCommand, SurfaceMetrics};

const SAMPLE_DICT: &str = "\
你好\tni hao\t10000
你\tni\t9000
好\thao\t8500
青简\tqing jian\t12000
世界\tshi jie\t9500
";

fn sample_keyboard(metrics: SurfaceMetrics) -> MobileKeyboard {
    let dict = Dictionary::parse(SAMPLE_DICT).expect("valid sample dictionary");
    let mut engine = Engine::new(dict);
    engine.set_char_tables(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../assets/sample/chars"
    ));
    MobileKeyboard::from_engine(engine, metrics, false).expect("mobile keyboard init")
}

fn find_key_center(kb: &MobileKeyboard, pred: impl Fn(&KeyAction) -> bool) -> (f32, f32) {
    let slot = kb
        .layout()
        .keys
        .iter()
        .find(|key| pred(&key.action))
        .expect("expected key present in layout");
    (slot.x + slot.width * 0.5, slot.y + slot.height * 0.5)
}

fn tap_at(kb: &mut MobileKeyboard, pointer_id: u64, x: f32, y: f32, t0: u64) -> Vec<ShellCommand> {
    let mut commands = Vec::new();
    let down = kb.on_touch(TouchEvent {
        id: pointer_id,
        phase: TouchPhase::Down,
        x,
        y,
        time_ms: t0,
    });
    commands.extend(down.commands);
    let up = kb.on_touch(TouchEvent {
        id: pointer_id,
        phase: TouchPhase::Up,
        x,
        y,
        time_ms: t0 + 30,
    });
    commands.extend(up.commands);
    commands
}
