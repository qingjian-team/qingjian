//! 选候选的数字键：`1`–`9` 是同号的那一格，`0` 是第 10 格（每页调到 10 时才用得上，与 Windows / Linux 一致）。

use qingjian_platform::MAX_PAGE_SIZE;

/// 数字行与小键盘的键码对应第几格（从 1 数，ANSI 布局的物理键）；修饰键 + 数字的快捷键按键位认。
pub(super) fn digit_key(key_code: u16) -> Option<usize> {
    Some(match key_code {
        18 | 83 => 1,
        19 | 84 => 2,
        20 | 85 => 3,
        21 | 86 => 4,
        23 | 87 => 5,
        22 | 88 => 6,
        26 | 89 => 7,
        28 | 91 => 8,
        25 | 92 => 9,
        29 | 82 => MAX_PAGE_SIZE,
        _ => return None,
    })
}

/// 敲出来的数字字符在当前页的第几格（从 0 数）；不是数字返回 `None`。
pub(super) fn digit_offset(c: char) -> Option<usize> {
    match c {
        '0' => Some(MAX_PAGE_SIZE - 1),
        '1'..='9' => Some(c as usize - '1' as usize),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::{digit_key, digit_offset};
    use qingjian_platform::MAX_PAGE_SIZE;

    #[test]
    fn zero_is_the_tenth_slot() {
        assert_eq!(MAX_PAGE_SIZE, 10);
        for (c, offset) in [('1', 0), ('5', 4), ('9', 8), ('0', 9)] {
            assert_eq!(digit_offset(c), Some(offset), "{c}");
        }
        for c in ['a', '!', ' ', '中'] {
            assert_eq!(digit_offset(c), None, "{c}");
        }
    }

    /// 数字行与小键盘的 `0` 键码（29、82）与 `1`–`9` 同一套，都是第 10 格。
    #[test]
    fn zero_key_codes_map_to_the_tenth_slot() {
        assert_eq!(digit_key(18), Some(1));
        assert_eq!(digit_key(92), Some(9));
        assert_eq!(digit_key(29), Some(10));
        assert_eq!(digit_key(82), Some(10));
        assert_eq!(digit_key(0), None);
    }
}
