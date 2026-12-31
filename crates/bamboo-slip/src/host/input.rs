//! winit 的输入 → 交互层的事件。

use winit::event::MouseScrollDelta;
use winit::keyboard::{Key, KeyLocation, ModifiersState, NamedKey};

use crate::ui::{KeyCode, Modifiers};

/// 滚轮一格滚多远（点）。
const LINE: f32 = 40.0;

/// 快捷键按不带修饰键时的字认（如 ⇧/ 认作 /），打出来的字另走文字输入。
pub(super) fn key_code(location: KeyLocation, logical: &Key, unmodified: &Key) -> Option<KeyCode> {
    // 去掉修饰键也会忽略 Num Lock，小键盘 4、6 就会在插入数字前先移动光标。
    let key = if location == KeyLocation::Numpad {
        logical
    } else {
        unmodified
    };
    Some(match key {
        Key::Named(NamedKey::Tab) => KeyCode::Tab,
        Key::Named(NamedKey::Enter) => KeyCode::Enter,
        Key::Named(NamedKey::Space) => KeyCode::Space,
        Key::Named(NamedKey::Escape) => KeyCode::Escape,
        Key::Named(NamedKey::ArrowLeft) => KeyCode::ArrowLeft,
        Key::Named(NamedKey::ArrowRight) => KeyCode::ArrowRight,
        Key::Named(NamedKey::ArrowUp) => KeyCode::ArrowUp,
        Key::Named(NamedKey::ArrowDown) => KeyCode::ArrowDown,
        Key::Named(NamedKey::Home) => KeyCode::Home,
        Key::Named(NamedKey::End) => KeyCode::End,
        Key::Named(NamedKey::Backspace) => KeyCode::Backspace,
        Key::Named(NamedKey::Delete) => KeyCode::Delete,
        Key::Character(text) => KeyCode::Character(text.to_string()),
        _ => return None,
    })
}

/// `command` 是 macOS 的 ⌘、其他平台的 Ctrl。
pub(super) fn modifiers(state: ModifiersState) -> Modifiers {
    Modifiers {
        shift: state.shift_key(),
        alt: state.alt_key(),
        command: if cfg!(target_os = "macos") {
            state.super_key()
        } else {
            state.control_key()
        },
        control: state.control_key(),
        logo: state.super_key(),
    }
}

/// 滚动位置的增量（像素）：winit 给的是内容该挪的方向，反过来；行增量按行高换成像素。
pub(super) fn scroll(delta: MouseScrollDelta, scale: f32) -> (f32, f32) {
    let (dx, dy) = match delta {
        MouseScrollDelta::PixelDelta(position) => (position.x as f32, position.y as f32),
        MouseScrollDelta::LineDelta(x, y) => (x * LINE * scale, y * LINE * scale),
    };
    (-dx, -dy)
}

#[cfg(test)]
mod tests {
    use winit::keyboard::{Key, KeyLocation, NamedKey};

    use super::key_code;
    use crate::ui::{KeyCode, KeyPress, Modifiers, TextInput};
    use crate::widgets::{Edit, TextEdit};

    #[test]
    fn numpad_digits_insert_in_order_without_moving_the_caret_first() {
        let mut edit = TextEdit::new("");
        for (digit, base) in [
            ("1", NamedKey::End),
            ("2", NamedKey::ArrowDown),
            ("3", NamedKey::PageDown),
            ("4", NamedKey::ArrowLeft),
            ("5", NamedKey::Clear),
            ("6", NamedKey::ArrowRight),
            ("7", NamedKey::Home),
            ("8", NamedKey::ArrowUp),
            ("9", NamedKey::PageUp),
            ("0", NamedKey::Insert),
            (".", NamedKey::Delete),
        ] {
            let logical = Key::Character(digit.into());
            let key = key_code(KeyLocation::Numpad, &logical, &Key::Named(base)).unwrap();
            assert_eq!(key, KeyCode::Character(digit.to_owned()));
            edit.apply(&Edit::Key(KeyPress::new(key, Modifiers::default())));
            edit.apply(&Edit::Text(TextInput::Insert(digit.to_owned())));
        }
        assert_eq!(edit.text(), "1234567890.");
        assert_eq!(edit.caret(), edit.text().len());
    }

    #[test]
    fn numpad_navigation_and_enter_match_the_main_keyboard() {
        for location in [KeyLocation::Numpad, KeyLocation::Standard] {
            for (named, expected) in [
                (NamedKey::ArrowLeft, KeyCode::ArrowLeft),
                (NamedKey::ArrowRight, KeyCode::ArrowRight),
                (NamedKey::Delete, KeyCode::Delete),
                (NamedKey::Enter, KeyCode::Enter),
            ] {
                let key = Key::Named(named);
                assert_eq!(key_code(location, &key, &key), Some(expected));
            }
        }
    }

    #[test]
    fn standard_shortcuts_keep_the_unmodified_character() {
        let shifted = Key::Character("?".into());
        let base = Key::Character("/".into());
        assert_eq!(
            key_code(KeyLocation::Standard, &shifted, &base),
            Some(KeyCode::Character("/".to_owned()))
        );
    }
}
