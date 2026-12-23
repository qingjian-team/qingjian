//! 按键分派用的虚拟键码与字符解析。

use qingjian_platform::protocol::{KeyEvent, KeyModifiers};
use qingjian_platform::{KeyCombo, MAX_PAGE_SIZE, SwitchKeys};

pub(crate) const BACK: u32 = 0x08;
pub(crate) const DELETE: u32 = 0x2E;
pub(crate) const TAB: u32 = 0x09;
pub(crate) const RETURN: u32 = 0x0D;
pub(crate) const SHIFT: u32 = 0x10;
pub(crate) const CONTROL: u32 = 0x11;
pub(crate) const ESCAPE: u32 = 0x1B;
pub(crate) const SPACE: u32 = 0x20;
pub(crate) const PRIOR: u32 = 0x21;
pub(crate) const NEXT: u32 = 0x22;
pub(crate) const END: u32 = 0x23;
pub(crate) const HOME: u32 = 0x24;
pub(crate) const LEFT: u32 = 0x25;
pub(crate) const UP: u32 = 0x26;
pub(crate) const RIGHT: u32 = 0x27;
pub(crate) const DOWN: u32 = 0x28;

/// 没在组句时会让光标离开原处的功能键：方向键、翻页、Home / End、Tab 与向后删除。
pub(crate) fn moves_caret(vk: u32) -> bool {
    matches!(
        vk,
        TAB | PRIOR | NEXT | END | HOME | LEFT | UP | RIGHT | DOWN | DELETE
    )
}

/// 翻页键对 `(上一页, 下一页)`：返回 -1 / +1。
pub(crate) fn page_key(event: &KeyEvent, page_keys: (char, char)) -> Option<isize> {
    let c = event.character?;
    // Linux 上 `+` 是 Shift+=；配置成 `-` `=` 时也当下一页。
    if c == '+' && page_keys.1 == '=' {
        return Some(1);
    }
    if c == page_keys.0 {
        Some(-1)
    } else if c == page_keys.1 {
        Some(1)
    } else {
        None
    }
}

/// 敲出来是数字的键（选候选用）：按 `character` 认，Shift 出的 `!@#` 不算。
///
/// `0` 是第 10 个：每页调到 10 时才用得上，与 Windows 那边一致。
pub(crate) fn digit(event: &KeyEvent) -> Option<usize> {
    match event.character {
        Some('0') => Some(MAX_PAGE_SIZE),
        Some(c @ '1'..='9') => Some(c as usize - '0' as usize),
        Some(_) => None,
        None => digit_key(event.virtual_key),
    }
}

/// 主键盘区数字键的键码，不管修饰键（修饰键 + 数字的快捷键按键位认）。
pub(crate) fn digit_key(virtual_key: u32) -> Option<usize> {
    match virtual_key {
        0x31..=0x39 => Some((virtual_key - 0x30) as usize),
        0x30 => Some(MAX_PAGE_SIZE),
        _ => None,
    }
}

/// 协议保留小键盘来源，运算符保持半角。
/// Linux 前端直接把 ASCII 键符放进 `virtual_key`，小写字母 `'a'..='o'` 与 ``'`'`` 落在
/// Windows `VK_NUMPAD0..=VK_DIVIDE`（`0x60..=0x6F`）区间内，需按字符排除，避免注音下误当小键盘键。
pub(crate) fn is_keypad(event: &KeyEvent) -> bool {
    (0x60..=0x6F).contains(&event.virtual_key)
        && matches!(
            event.character,
            None | Some('0'..='9' | '*' | '+' | ',' | '-' | '.' | '/')
        )
}

/// 单击切换用的修饰键本身：按下时交给应用，不进 Engine。
pub(crate) fn is_tap_modifier(virtual_key: u32) -> bool {
    matches!(virtual_key, SHIFT | CONTROL)
}

/// 这次按下的是勾选了的单击切换键、且没和别的修饰键一起按：返回它的键码，等松开时认。
/// Ctrl 按下那一刻插件报的状态可能已带 Ctrl，只看另外几个修饰键。
pub(crate) fn switch_tap(keys: SwitchKeys, event: &KeyEvent) -> Option<u32> {
    let modifiers = event.modifiers;
    let tap = match event.virtual_key {
        SHIFT => keys.shift && !modifiers.has_command_key(),
        CONTROL => keys.control && !modifiers.shift && !modifiers.alt && !modifiers.win,
        _ => false,
    };
    tap.then_some(event.virtual_key)
}

/// 事件自带的修饰键状态里，正按着且配置为单击切换键的修饰键。
/// 普通键按下时若已带该修饰键，说明切换键的按下事件还没被处理（同批事件乱序），随后的切换键按下不算单击。
pub(crate) fn pressed_switch_modifier(keys: SwitchKeys, event: &KeyEvent) -> Option<u32> {
    let modifiers = event.modifiers;
    if keys.shift && modifiers.shift && !modifiers.has_command_key() {
        Some(SHIFT)
    } else if keys.control && modifiers.ctrl && !modifiers.shift && !modifiers.alt && !modifiers.win
    {
        Some(CONTROL)
    } else {
        None
    }
}

/// Ctrl + Alt + Space，不带 Shift / Win。
pub(crate) fn is_ctrl_alt_space(event: &KeyEvent) -> bool {
    let modifiers = event.modifiers;
    event.virtual_key == SPACE
        && modifiers.ctrl
        && modifiers.alt
        && !modifiers.shift
        && !modifiers.win
}

/// `event` 是否命中以词定字组合键（原组合取首字，叠 Shift 取末字）。
///
/// Linux 前端把 ASCII 字母原样放进 `virtual_key`（小写 `'a'..='o'` 与小键盘 `0x61..=0x6F` 重叠），
/// Shift + 数字在前端已折回主键盘键码 `0x30..=0x39`、`character` 仍保留 `!@#`，
/// 句号键 `0x2E` 则与 Delete 冲突；这里按配置键类型分开比对，避开这三处歧义。
pub(crate) fn matches_pick_char(combo: KeyCombo, event: &KeyEvent) -> bool {
    let plain: KeyModifiers = combo.modifiers.into();
    let shifted = KeyModifiers {
        shift: true,
        ..plain
    };
    let chord = event.modifiers.chord();
    if chord != plain && chord != shifted {
        return false;
    }
    if combo.key.is_ascii_alphabetic() {
        match event.character.filter(|c| !c.is_control()) {
            Some(c) => c.eq_ignore_ascii_case(&combo.key),
            None => event.virtual_key == combo.key.to_ascii_uppercase() as u32,
        }
    } else if combo.key.is_ascii_digit() {
        event.virtual_key == combo.key as u32
    } else if combo.key == '.' {
        match event.character.filter(|c| !c.is_control()) {
            Some('.') => true,
            Some('>') => event.modifiers.shift,
            Some(_) => false,
            None => event.virtual_key == 0xBE,
        }
    } else {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::{digit, digit_key, page_key};
    use qingjian_platform::MAX_PAGE_SIZE;
    use qingjian_platform::protocol::KeyEvent;

    /// 每页 10 个时 `0` 是第 10 个；1–9 照旧是自己的位次；别的字符不是数字键。
    #[test]
    fn zero_is_the_tenth_slot_and_letters_are_not_digits() {
        assert_eq!(MAX_PAGE_SIZE, 10);
        for (c, slot) in [('1', 1), ('5', 5), ('9', 9), ('0', 10)] {
            let event = KeyEvent::new(c as u32, Some(c), Default::default());
            assert_eq!(digit(&event), Some(slot), "{c}");
        }
        for c in ['a', '!', ' ', '中'] {
            let event = KeyEvent::new(c as u32, Some(c), Default::default());
            assert_eq!(digit(&event), None, "{c}");
        }
    }

    /// 没有字符（功能键）时按键码认：主键盘 `0` 的键码是 `0x30`，与 `1`–`9` 同一套。
    #[test]
    fn the_zero_key_code_maps_to_the_tenth_slot() {
        assert_eq!(digit_key(0x30), Some(MAX_PAGE_SIZE));
        assert_eq!(digit_key(0x31), Some(1));
        assert_eq!(digit_key(0x39), Some(9));
        assert_eq!(digit_key(0x60), None, "小键盘走另一套");
    }

    #[test]
    fn plus_pages_next_when_page_keys_are_minus_equals() {
        let plus = KeyEvent::new(0, Some('+'), Default::default());
        let underscore = KeyEvent::new(0, Some('_'), Default::default());
        assert_eq!(page_key(&plus, ('-', '=')), Some(1));
        assert_eq!(page_key(&underscore, ('-', '=')), None);
    }

    /// Linux 前端小写字母 `'a'..='o'`（`0x61..=0x6F`）与 ``'`'``（`0x60`）的键符和小键盘键码重叠，
    /// 必须靠 `character` 区分，不能误判成小键盘。
    #[test]
    fn lowercase_ascii_and_backtick_are_not_keypad() {
        use super::is_keypad;
        for c in "`abcdefghijklmno".chars() {
            let event = KeyEvent::new(c as u32, Some(c), Default::default());
            assert!(!is_keypad(&event), "{c:?} 不应判为小键盘");
        }
        for (vk, ch) in [
            (0x60, '0'),
            (0x69, '9'),
            (0x6A, '*'),
            (0x6B, '+'),
            (0x6E, '.'),
            (0x6F, '/'),
        ] {
            let event = KeyEvent::new(vk, Some(ch), Default::default());
            assert!(is_keypad(&event), "0x{vk:x} ({ch}) 应判为小键盘");
        }
    }

    #[test]
    fn pick_char_matching_handles_linux_letters_digits_and_period() {
        use super::matches_pick_char;
        use qingjian_platform::protocol::KeyModifiers;
        use qingjian_platform::{KeyCombo, Modifiers};

        let ctrl = KeyModifiers {
            ctrl: true,
            ..Default::default()
        };
        let ctrl_shift = KeyModifiers {
            ctrl: true,
            shift: true,
            ..Default::default()
        };
        let ctrl_alt = KeyModifiers {
            ctrl: true,
            alt: true,
            ..Default::default()
        };

        let letter = KeyCombo {
            modifiers: Modifiers::CONTROL,
            key: 'e',
        };
        assert!(matches_pick_char(
            letter,
            &KeyEvent::new('e' as u32, Some('e'), ctrl)
        ));
        assert!(matches_pick_char(
            letter,
            &KeyEvent::new('E' as u32, Some('E'), ctrl_shift)
        ));
        assert!(matches_pick_char(
            letter,
            &KeyEvent::new('E' as u32, Some('E'), KeyModifiers { caps: true, ..ctrl })
        ));
        assert!(matches_pick_char(
            letter,
            &KeyEvent::new('E' as u32, None, ctrl)
        ));
        assert!(!matches_pick_char(
            letter,
            &KeyEvent::new('e' as u32, Some('e'), ctrl_alt)
        ));
        // 小键盘 KP_1（0x61）带字符 '1'，不能误命中字母 'a'（0x61）
        let letter_a = KeyCombo {
            modifiers: Modifiers::CONTROL,
            key: 'a',
        };
        assert!(!matches_pick_char(
            letter_a,
            &KeyEvent::new(0x61, Some('1'), ctrl)
        ));

        let digit = KeyCombo {
            modifiers: Modifiers::CONTROL,
            key: '1',
        };
        assert!(matches_pick_char(
            digit,
            &KeyEvent::new(0x31, Some('1'), ctrl)
        ));
        assert!(matches_pick_char(
            digit,
            &KeyEvent::new(0x31, Some('!'), ctrl_shift)
        ));
        assert!(!matches_pick_char(
            digit,
            &KeyEvent::new(0x61, Some('1'), ctrl)
        ));

        let period = KeyCombo {
            modifiers: Modifiers::CONTROL,
            key: '.',
        };
        assert!(matches_pick_char(
            period,
            &KeyEvent::new(0x2E, Some('.'), ctrl)
        ));
        assert!(matches_pick_char(
            period,
            &KeyEvent::new('>' as u32, Some('>'), ctrl_shift)
        ));
        // Delete 的键码也是 0x2E，但 character 为 None，不能误命中句号
        assert!(!matches_pick_char(period, &KeyEvent::new(0x2E, None, ctrl)));
    }
}
