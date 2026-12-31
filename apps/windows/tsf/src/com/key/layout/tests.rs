//! 键盘布局映射 / 数字键盘 / 死键测试，以及测试期间的键盘布局与线程键盘状态清理。

use std::sync::{Mutex, MutexGuard};

use super::*;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    ActivateKeyboardLayout, GetKeyboardLayoutList, KLF_NOTELLSHELL, LoadKeyboardLayoutW,
    SetKeyboardState, UnloadKeyboardLayout, VK_CAPITAL, VK_CONTROL, VK_LSHIFT, VK_NUMLOCK,
    VK_SHIFT,
};
use windows::core::{Error, PCWSTR, w};

/// 会加载 / 卸载键盘布局或修改线程键盘状态的测试共用一把锁。
/// Windows 8 起 `LoadKeyboardLayout` 作用于整个系统；测试默认并行运行在同一进程里，
/// 不串行的话一个测试会卸载另一个测试正在用的布局，或者看到别的测试改过的键盘状态。
static KEYBOARD_TEST_LOCK: Mutex<()> = Mutex::new(());

fn keyboard_test_guard() -> MutexGuard<'static, ()> {
    KEYBOARD_TEST_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn raw(hkl: HKL) -> usize {
    hkl.0 as usize
}

fn current_layouts() -> Result<Vec<HKL>, String> {
    let count = unsafe { GetKeyboardLayoutList(None) };
    if count <= 0 {
        return Err(format!(
            "GetKeyboardLayoutList(count) returned {count}: {}",
            Error::from_thread()
        ));
    }
    // 句柄保持 windows 返回的完整 HKL，不截断、不按布局号重新构造。
    let mut layouts = vec![HKL(std::ptr::null_mut()); count as usize];
    let got = unsafe { GetKeyboardLayoutList(Some(&mut layouts)) };
    if got <= 0 {
        return Err(format!(
            "GetKeyboardLayoutList(list) returned {got}: {}",
            Error::from_thread()
        ));
    }
    layouts.truncate(got as usize);
    Ok(layouts)
}

fn layout_set() -> Result<Vec<usize>, String> {
    let mut set: Vec<usize> = current_layouts()?
        .iter()
        .map(|layout| raw(*layout))
        .collect();
    set.sort_unstable();
    Ok(set)
}

fn keyboard_state() -> Result<[u8; 256], String> {
    let mut state = [0u8; 256];
    unsafe { GetKeyboardState(&mut state) }
        .map_err(|error| format!("GetKeyboardState failed: {error}"))?;
    Ok(state)
}

/// 一次测试期间的键盘布局与线程键盘状态快照，Drop 负责恢复。
///
/// 限制：Windows 8 起 `LoadKeyboardLayoutW` 加载的布局对整个系统（当前登录会话）可用，
/// 不是测试进程私有。这里用进程内互斥锁串行测试、在加载前后比较完整 HKL 列表，
/// 只卸载加载前不在列表里、加载后出现的句柄；但无法阻止同一会话里另一个进程在快照窗口内
/// 同时加载同一个布局（那种情况下可能把它的布局当成测试新增的）。
struct KeyboardLayoutGuard {
    original_layout: HKL,
    original_state: [u8; 256],
    layouts_before: Vec<usize>,
    loaded_here: Vec<HKL>,
}

impl KeyboardLayoutGuard {
    fn new() -> Self {
        let original_layout = unsafe { GetKeyboardLayout(0) };
        let original_state =
            keyboard_state().unwrap_or_else(|error| panic!("before keyboard test: {error}"));
        let layouts_before =
            layout_set().unwrap_or_else(|error| panic!("before keyboard test: {error}"));
        Self {
            original_layout,
            original_state,
            layouts_before,
            loaded_here: Vec::new(),
        }
    }

    /// 加载布局并登记是否为本测试新增；加载前已存在（用户或其他进程）的句柄绝不登记卸载。
    fn load(&mut self, id: &str, name: PCWSTR) -> HKL {
        let before = layout_set().unwrap_or_else(|error| panic!("before loading {id}: {error}"));
        let loaded = unsafe { LoadKeyboardLayoutW(name, KLF_NOTELLSHELL) }
            .unwrap_or_else(|error| panic!("LoadKeyboardLayoutW({id}) failed: {error}"));
        let handle = raw(loaded);
        if !before.contains(&handle)
            && !self.layouts_before.contains(&handle)
            && !self
                .loaded_here
                .iter()
                .any(|existing| raw(*existing) == handle)
        {
            self.loaded_here.push(loaded);
        }
        let after = layout_set().unwrap_or_else(|error| panic!("after loading {id}: {error}"));
        if !after.contains(&handle) {
            panic!(
                "LoadKeyboardLayoutW({id}) returned HKL {loaded:?} ({handle:#X}) that is not in GetKeyboardLayoutList after load"
            );
        }
        loaded
    }

    fn activate(&mut self, layout: HKL) {
        unsafe { ActivateKeyboardLayout(layout, Default::default()) }.unwrap_or_else(|error| {
            panic!("ActivateKeyboardLayout({:#X}) failed: {error}", raw(layout))
        });
    }

    fn set_state(&mut self, state: &[u8; 256]) {
        unsafe { SetKeyboardState(state) }
            .unwrap_or_else(|error| panic!("SetKeyboardState failed: {error}"));
    }
}

impl Drop for KeyboardLayoutGuard {
    fn drop(&mut self) {
        // Drop 也会在断言 panic 展开时运行：所有失败只保留诊断，绝不能再 panic。
        let current = unsafe { GetKeyboardLayout(0) };
        if raw(current) != raw(self.original_layout) {
            match unsafe { ActivateKeyboardLayout(self.original_layout, Default::default()) } {
                Ok(_) => {
                    let restored = unsafe { GetKeyboardLayout(0) };
                    if raw(restored) != raw(self.original_layout) {
                        eprintln!(
                            "keyboard layout test cleanup: active HKL is {:#X} after restoring {:#X}",
                            raw(restored),
                            raw(self.original_layout)
                        );
                    }
                }
                Err(error) => eprintln!(
                    "keyboard layout test cleanup: ActivateKeyboardLayout({:#X}) failed: {error}; active HKL remains {:#X}",
                    raw(self.original_layout),
                    raw(current)
                ),
            }
        }
        if let Err(error) = unsafe { SetKeyboardState(&self.original_state) } {
            eprintln!("keyboard layout test cleanup: SetKeyboardState failed: {error}");
        }
        let loaded_now = match layout_set() {
            Ok(set) => set,
            Err(error) => {
                eprintln!(
                    "keyboard layout test cleanup: {error}; cannot verify or unload layouts safely"
                );
                return;
            }
        };
        for layout in &self.loaded_here {
            let handle = raw(*layout);
            if self.layouts_before.contains(&handle) {
                eprintln!(
                    "keyboard layout test cleanup: refusing to unload pre-existing HKL {handle:#X}"
                );
                continue;
            }
            if !loaded_now.contains(&handle) {
                eprintln!(
                    "keyboard layout test cleanup: test-loaded HKL {handle:#X} is no longer loaded"
                );
                continue;
            }
            if let Err(error) = unsafe { UnloadKeyboardLayout(*layout) } {
                eprintln!(
                    "keyboard layout test cleanup: UnloadKeyboardLayout({handle:#X}) failed: {error}"
                );
            }
        }
        if let Ok(after) = layout_set() {
            for layout in &self.loaded_here {
                let handle = raw(*layout);
                if !self.layouts_before.contains(&handle) && after.contains(&handle) {
                    eprintln!(
                        "keyboard layout test cleanup: test-loaded HKL {handle:#X} is still loaded after cleanup"
                    );
                }
            }
        }
    }
}

#[test]
fn punctuation_and_digits_follow_layout() {
    let _serial = keyboard_test_guard();
    let mut layouts = KeyboardLayoutGuard::new();
    // 不加 KLF_ACTIVATE，不切换用户正在使用的布局；Drop 只卸载本测试新增的布局。
    let us = layouts.load("00000409", w!("00000409"));
    let de = layouts.load("00000407", w!("00000407"));
    let mut state = [0; 256];
    assert_eq!(resolve(0xBA, &state, us), Some(';'));
    assert_eq!(resolve(0x32, &state, de), Some('2'));
    assert_eq!(resolve(0x20, &state, us), Some(' '));
    state[VK_SHIFT.0 as usize] = 0x80;
    assert_eq!(resolve(0xBA, &state, us), Some(':'));
    assert_eq!(resolve(0xBB, &state, us), Some('+'));
    assert_eq!(resolve(0xBB, &state, de), Some('*'));
    assert_eq!(resolve(0x32, &state, us), Some('@'));
    assert_eq!(resolve(0x32, &state, de), Some('"'));
}

/// 小键盘数字与运算符也要能解出字符：V 模式（表达式模式）里敲小键盘才会进缓冲区。
/// 关掉 NumLock 时系统上报的 vk 是导航键（VK_INSERT / VK_END…），到不了这里。
#[test]
fn keypad_digits_and_operators_resolve() {
    let _serial = keyboard_test_guard();
    let mut layouts = KeyboardLayoutGuard::new();
    let us = layouts.load("00000409", w!("00000409"));
    let mut state = [0; 256];
    state[VK_NUMLOCK.0 as usize] = 0x01;
    for (vk, expected) in [
        (0x60, '0'),
        (0x61, '1'),
        (0x62, '2'),
        (0x63, '3'),
        (0x64, '4'),
        (0x65, '5'),
        (0x66, '6'),
        (0x67, '7'),
        (0x68, '8'),
        (0x69, '9'),
        (0x6A, '*'),
        (0x6B, '+'),
        (0x6D, '-'),
        (0x6E, '.'),
        (0x6F, '/'),
    ] {
        assert_eq!(resolve(vk, &state, us), Some(expected), "vk={vk:#x}");
    }
}

#[test]
fn dead_key_lookup_does_not_change_next_character() {
    let _serial = keyboard_test_guard();
    let mut layouts = KeyboardLayoutGuard::new();
    let intl = layouts.load("00020409", w!("00020409"));
    let state = [0; 256];
    for _ in 0..2 {
        assert_eq!(resolve(0xDE, &state, intl), None);
        // 每次预读后立即检查，避免两次 dead key 抵消副作用。
        assert_eq!(resolve(0x45, &state, intl), Some('e'));
    }
    assert_eq!(resolve(0, &state, intl), None);
    let mut buffer = [0; 8];
    // 与上面的重音检查串行：内核键盘缓冲会让并行测试互相影响。
    let dead = unsafe { ToUnicodeEx(0xDE, 0, &state, &mut buffer, 0, Some(intl)) };
    let result = resolve(0x31, &state, intl);
    // 清掉待组合的重音后再断言。
    let count = unsafe { ToUnicodeEx(0x31, 0, &state, &mut buffer, 0, Some(intl)) };
    assert!(dead < 0);
    assert_eq!(count, 2);
    assert_eq!(result, None);
}

#[test]
fn other_keys_are_not_resolved() {
    let _serial = keyboard_test_guard();
    let _layouts = KeyboardLayoutGuard::new();
    for vk in [0x41, 0x70, 0x0D, 0x14] {
        assert_eq!(character(vk), None);
    }
}

#[test]
fn event_reads_thread_layout_and_keyboard_state() {
    let _serial = keyboard_test_guard();
    let mut layouts = KeyboardLayoutGuard::new();
    use crate::com::key::event::to_key_event;
    use crate::com::service::TextService;
    use windows::Win32::Foundation::{LPARAM, WPARAM};
    use windows::Win32::UI::TextServices::ITfKeyEventSink;
    use windows::core::ComObject;

    let service = ComObject::new(TextService::new());
    let sink: ITfKeyEventSink = service.to_interface();
    for (id, name, expected) in [
        ("00000409", w!("00000409"), '+'),
        ("00000407", w!("00000407"), '*'),
    ] {
        let layout = layouts.load(id, name);
        layouts.activate(layout);
        let mut state = [0; 256];
        state[VK_SHIFT.0 as usize] = 0x80;
        state[VK_LSHIFT.0 as usize] = 0x80;
        layouts.set_state(&state);
        for _ in 0..2 {
            let event = to_key_event(0xBB, true);
            assert_eq!(event.character, Some(expected));
            assert!(event.modifiers.shift);
            assert!(event.modifiers.english_mode);
            // 没连 Server：认出是标点就还给应用，不吃
            assert!(
                !unsafe { sink.OnTestKeyDown(None, WPARAM(0xBB), LPARAM(0)) }
                    .unwrap()
                    .as_bool()
            );
        }
        state[VK_SHIFT.0 as usize] = 0;
        state[VK_LSHIFT.0 as usize] = 0;
        state[VK_CAPITAL.0 as usize] = 1;
        state[VK_CONTROL.0 as usize] = 0x80;
        layouts.set_state(&state);
        let event = to_key_event(0x31, false);
        assert!(!event.modifiers.shift);
        assert!(event.modifiers.caps);
        assert!(event.modifiers.ctrl);
        assert_eq!(event.virtual_key, 0x31);
        assert_eq!(to_key_event(0x41, false).character, Some('A'));
        assert!(
            !unsafe { sink.OnTestKeyDown(None, WPARAM(0x31), LPARAM(0)) }
                .unwrap()
                .as_bool()
        );
    }
}

/// 断言失败触发 panic 展开时，RAII 仍要恢复 HKL 集合、活动布局与键盘状态。
#[test]
fn keyboard_guard_restores_everything_when_the_test_panics() {
    let _serial = keyboard_test_guard();
    let before_layouts = layout_set().expect("before layouts");
    let before_active = unsafe { GetKeyboardLayout(0) };
    let before_state = keyboard_state().expect("before keyboard state");
    let result = std::panic::catch_unwind(|| {
        let mut layouts = KeyboardLayoutGuard::new();
        let de = layouts.load("00000407", w!("00000407"));
        layouts.activate(de);
        let mut state = [0; 256];
        state[VK_SHIFT.0 as usize] = 0x80;
        state[VK_LSHIFT.0 as usize] = 0x80;
        state[VK_CONTROL.0 as usize] = 0x80;
        layouts.set_state(&state);
        panic!("deliberate panic to verify Drop cleanup");
    });
    assert!(result.is_err(), "deliberate panic should unwind");
    assert_eq!(
        layout_set().expect("after layouts"),
        before_layouts,
        "test HKL set must be restored after a failed assertion"
    );
    assert_eq!(
        raw(unsafe { GetKeyboardLayout(0) }),
        raw(before_active),
        "active layout must be restored after a failed assertion"
    );
    assert_eq!(
        keyboard_state().expect("after keyboard state"),
        before_state,
        "keyboard state must be restored after a failed assertion"
    );
}

/// 已经存在的布局即使再次被测试加载，也只能复用句柄，不能被当作测试新增而卸载。
#[test]
fn existing_german_and_international_layouts_are_never_unloaded() {
    let _serial = keyboard_test_guard();
    for (id, name) in [("00000407", w!("00000407")), ("00020409", w!("00020409"))] {
        let before_setup = layout_set().expect("before setup");
        let mut setup = KeyboardLayoutGuard::new();
        let layout = setup.load(id, name);
        let handle = raw(layout);
        let setup_added = !before_setup.contains(&handle);
        assert!(layout_set().expect("after setup").contains(&handle));
        {
            let mut inner = KeyboardLayoutGuard::new();
            let again = inner.load(id, name);
            assert_eq!(
                raw(again),
                handle,
                "{id}: already loaded layout should return the same full HKL"
            );
            assert!(
                inner.loaded_here.is_empty(),
                "{id}: pre-existing layout must not be tracked for unloading"
            );
        }
        assert!(
            layout_set().expect("after inner guard").contains(&handle),
            "{id}: inner guard unloaded a pre-existing layout"
        );
        drop(setup);
        let after = layout_set().expect("after setup guard");
        assert_eq!(
            after.contains(&handle),
            !setup_added,
            "{id}: cleanup must return the layout list to its pre-test state"
        );
    }
}
