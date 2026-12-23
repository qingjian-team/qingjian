//! 输入状态机：拼音缓冲区与光标。
//!
//! 只维护「用户已经敲了什么、光标在哪」与这段组句是否在单字模式，不理解拼音，也不知道候选。
//! 缓冲区只含 ASCII 小写字母和 `'`（表达式模式下还有数字与运算符，见 `shortcut`；微软 / 搜狗双拼下还有 `;`），所以字节下标即字符下标。
//! 中文模式下 Shift+字母按**小写**进缓冲区参与匹配（`Cpan` 与 `cpan` 一样出 C盘），
//! 敲的是大写记在 `shifted` 里，原样上屏时用 [`Composition::typed_text`] 还原。

use crate::touch_hint::TouchHint;

/// 手动分音节的分隔符。缓冲区只认它一种分隔符（双拼的 `;` 在解码阶段就消化掉了）。
const SEPARATOR: char = '\'';

#[derive(Debug, Default, Clone, PartialEq)]
pub struct Composition {
    /// 用户已敲入、尚未上屏的拼音，匹配用的小写形式。
    buffer: String,

    /// 与 `buffer` 的字符一一对应：该位是按住 Shift 敲的大写字母。
    shifted: Vec<bool>,

    /// 与 `buffer` 的字符一一对应：触屏落点靠近邻键时的提示，桌面端都是 `None`。
    touch_hints: Vec<Option<TouchHint>>,

    /// 光标位置（字节下标，`0..=buffer.len()`），插入和退格都相对它。
    cursor: usize,

    /// 单字模式（#848）：候选只留单字。只管这一段组句，缓冲区空了就回到正常候选。
    single_chars: bool,
}

impl Composition {
    pub fn text(&self) -> &str {
        &self.buffer
    }

    pub fn is_empty(&self) -> bool {
        self.buffer.is_empty()
    }

    pub fn cursor(&self) -> usize {
        self.cursor
    }

    pub fn single_chars(&self) -> bool {
        self.single_chars
    }

    /// 切换单字模式；缓冲区空着时不进，返回 `false`。
    pub fn toggle_single_chars(&mut self) -> bool {
        if self.buffer.is_empty() {
            return false;
        }
        self.single_chars = !self.single_chars;
        true
    }

    /// 缓冲区删空或上屏完，这段组句就结束了：单字模式不带到下一段。
    fn end_if_empty(&mut self) {
        if self.buffer.is_empty() {
            self.single_chars = false;
        }
    }

    /// 参与候选生成的那段拼音：光标停在中间时只算光标前的（`ni|hao` → `ni`），
    /// 光标在开头或末尾时算整段。搜狗的行为：往回挪光标就是要先把前半段上屏。
    pub fn scope(&self) -> &str {
        if self.cursor == 0 || self.cursor >= self.buffer.len() {
            &self.buffer
        } else {
            &self.buffer[..self.cursor]
        }
    }

    /// 作用域之后剩下的拼音（`ni|hao` → `hao`），只用于显示。
    pub fn rest(&self) -> &str {
        &self.buffer[self.scope().len()..]
    }

    /// 字节位置 `byte`（须落在字符边界上）对应的字符下标。
    fn char_index(&self, byte: usize) -> usize {
        self.buffer[..byte].chars().count()
    }

    /// 在光标处插入一个字符，大小写原样保留。
    ///
    /// 分隔符 `'` 连着按只记一次：缓冲区里 `''` 与开头的 `'` 都不参与切分，
    /// 拼音行会把它们折起来显示成一个，而退格是按字符删的——不在这里吞掉，
    /// 就成了「只看到一次、要删好几次」。
    pub fn push(&mut self, c: char) {
        self.push_with_hint(c, None);
    }

    /// 同 [`Self::push`]，并记下这个字符的落点提示。
    pub fn push_with_hint(&mut self, c: char, hint: Option<TouchHint>) {
        if c == SEPARATOR && self.beside_separator() {
            return;
        }
        let index = self.char_index(self.cursor);
        self.buffer.insert(self.cursor, c);
        self.shifted.insert(index, false);
        self.touch_hints.insert(index, hint);
        self.cursor += c.len_utf8();
    }

    /// 作用域内各字符的落点提示。
    pub fn scope_touch_hints(&self) -> &[Option<TouchHint>] {
        let count = self.scope().chars().count().min(self.touch_hints.len());
        &self.touch_hints[..count]
    }

    /// 作用域内有没有落点提示。
    pub fn has_touch_hints(&self) -> bool {
        self.scope_touch_hints().iter().any(Option::is_some)
    }

    /// 光标紧挨着分隔符：在开头，或前一个 / 后一个字符已经是 `'`。
    fn beside_separator(&self) -> bool {
        self.cursor == 0
            || self.buffer[..self.cursor].ends_with(SEPARATOR)
            || self.buffer[self.cursor..].starts_with(SEPARATOR)
    }

    /// 中文模式下按住 Shift 敲的字母：按小写进缓冲区参与匹配，原样上屏时还原大写。
    pub fn push_shifted(&mut self, c: char) {
        let index = self.char_index(self.cursor);
        self.push(c.to_ascii_lowercase());
        if let Some(shifted) = self.shifted.get_mut(index) {
            *shifted = true;
        }
    }

    /// 缓冲区里有没有 Shift 敲的大写字母。
    pub fn has_shifted(&self) -> bool {
        self.shifted.iter().any(|shifted| *shifted)
    }

    /// 缓冲区原样（`shifted` 的位置还原大写），回车原样上屏用。
    pub fn typed_text(&self) -> String {
        self.typed(self.buffer.len())
    }

    /// [`Self::scope`] 的原样形式。
    pub fn typed_scope(&self) -> String {
        self.typed(self.scope().len())
    }

    /// 前 `len` 字节的原样形式。
    fn typed(&self, len: usize) -> String {
        if !self.has_shifted() {
            return self.buffer[..len].to_owned();
        }
        self.buffer[..len]
            .chars()
            .enumerate()
            .map(|(index, c)| {
                if self.shifted.get(index) == Some(&true) {
                    c.to_ascii_uppercase()
                } else {
                    c
                }
            })
            .collect()
    }

    /// 删掉光标前一个字符。光标在开头时返回 `false`。
    pub fn backspace(&mut self) -> bool {
        if self.cursor == 0 {
            return false;
        }
        let index = self.char_index(self.cursor) - 1;
        self.cursor -= 1;
        self.buffer.remove(self.cursor);
        self.shifted.remove(index);
        self.touch_hints.remove(index);
        self.end_if_empty();
        true
    }

    /// 删掉光标后一个字符。光标在末尾时返回 `false`。
    pub fn delete_forward(&mut self) -> bool {
        if self.cursor >= self.buffer.len() {
            return false;
        }
        let index = self.char_index(self.cursor);
        self.buffer.remove(self.cursor);
        self.shifted.remove(index);
        self.touch_hints.remove(index);
        self.end_if_empty();
        true
    }

    /// 光标左移一格。已在开头时返回 `false`。
    pub fn move_left(&mut self) -> bool {
        if self.cursor == 0 {
            return false;
        }
        self.cursor -= 1;
        true
    }

    /// 光标右移一格。已在末尾时返回 `false`。
    pub fn move_right(&mut self) -> bool {
        if self.cursor >= self.buffer.len() {
            return false;
        }
        self.cursor += 1;
        true
    }

    /// 删掉光标前 `len` 个字节（不够就删到开头）。光标在开头或 `len` 为零时返回 `false`。
    pub fn delete_before_cursor(&mut self, len: usize) -> bool {
        let len = len.min(self.cursor);
        if len == 0 {
            return false;
        }
        let from = self.char_index(self.cursor - len);
        let to = self.char_index(self.cursor);
        self.buffer.drain(self.cursor - len..self.cursor);
        self.shifted.drain(from..to);
        self.touch_hints.drain(from..to);
        self.cursor -= len;
        self.end_if_empty();
        true
    }

    /// 光标放到第 `byte` 个字节处（超出就放到末尾，不在字符边界上就往前退到边界）。
    pub fn move_to(&mut self, byte: usize) {
        let mut byte = byte.min(self.buffer.len());
        while !self.buffer.is_char_boundary(byte) {
            byte -= 1;
        }
        self.cursor = byte;
    }

    pub fn move_home(&mut self) {
        self.cursor = 0;
    }

    pub fn move_end(&mut self) {
        self.cursor = self.buffer.len();
    }

    pub fn clear(&mut self) {
        self.buffer.clear();
        self.shifted.clear();
        self.touch_hints.clear();
        self.cursor = 0;
        self.single_chars = false;
    }

    /// 删掉开头 `len` 个字节（上屏消耗掉的拼音），光标随之前移；
    /// 被吃掉的部分盖过了光标（`ni|hao` 上屏了 你）时光标落到末尾，接着组句就是往后打。
    pub fn drain_prefix(&mut self, len: usize) {
        let len = len.min(self.buffer.len());
        let removed = self.char_index(len);
        self.buffer.drain(..len);
        self.shifted.drain(..removed);
        self.touch_hints.drain(..removed);
        self.cursor = if self.cursor > len {
            self.cursor - len
        } else {
            self.buffer.len()
        };
        self.end_if_empty();
    }

    /// 开头 `len` 字节那段，光标在它末尾。
    pub fn prefix(&self, len: usize) -> Composition {
        let len = len.min(self.buffer.len());
        let chars = self.char_index(len);
        Composition {
            buffer: self.buffer[..len].to_owned(),
            shifted: self.shifted[..chars].to_vec(),
            touch_hints: self.touch_hints[..chars].to_vec(),
            cursor: len,
            single_chars: false,
        }
    }

    /// 把 `prefix` 接回开头（撤回一次选词），光标跟着后移。
    pub fn prepend(&mut self, prefix: &Composition) {
        self.buffer.insert_str(0, &prefix.buffer);
        self.shifted.splice(0..0, prefix.shifted.iter().copied());
        self.touch_hints
            .splice(0..0, prefix.touch_hints.iter().copied());
        self.cursor += prefix.buffer.len();
    }

    /// 吃掉整个作用域（云端词 / 英文词 / 整句对应的是整个作用域）。
    pub fn drain_scope(&mut self) {
        let len = self.scope().len();
        self.drain_prefix(len);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn typed(text: &str) -> Composition {
        let mut composition = Composition::default();
        for c in text.chars() {
            composition.push(c);
        }
        composition
    }

    #[test]
    fn repeated_separator_is_swallowed() {
        let mut composition = Composition::default();
        for c in "de''bu'''g".chars() {
            composition.push(c);
        }
        // 连按只记一次，退格也只需要一次
        assert_eq!(composition.text(), "de'bu'g");
        assert!(composition.backspace());
        assert_eq!(composition.text(), "de'bu'");
        assert!(composition.backspace());
        assert_eq!(composition.text(), "de'bu");
    }

    #[test]
    fn separator_at_start_or_around_cursor_is_swallowed() {
        let mut composition = Composition::default();
        composition.push('\'');
        assert!(composition.is_empty());
        composition.push('n');
        composition.push('i');
        // 光标在 `ni` 末尾：再按一次分隔符才记账
        composition.push('\'');
        assert_eq!(composition.text(), "ni'");
        // 光标挪到开头再按分隔符也不记
        composition.move_home();
        composition.push('\'');
        assert_eq!(composition.text(), "ni'");
    }

    #[test]
    fn push_and_backspace() {
        let mut composition = Composition::default();
        // 原样保留大小写（英文直输段 `no-Way` 要用），中文模式下壳只会送小写
        composition.push('K');
        composition.push('a');
        assert_eq!(composition.text(), "Ka");
        assert_eq!(composition.cursor(), 2);
        assert!(composition.backspace());
        assert!(composition.backspace());
        assert!(!composition.backspace());
        assert!(composition.is_empty());
    }

    #[test]
    fn shifted_letters_match_lowercase_and_restore_case_on_raw_commit() {
        let mut composition = Composition::default();
        composition.push_shifted('C');
        composition.push('p');
        composition.push('a');
        composition.push('n');
        // 匹配用的小写形式
        assert_eq!(composition.text(), "cpan");
        assert_eq!(composition.scope(), "cpan");
        // 原样上屏用的大小写
        assert_eq!(composition.typed_text(), "Cpan");
        assert_eq!(composition.typed_scope(), "Cpan");
        // 退格把后面的小写删掉，大写那一位还留着
        for _ in 0..3 {
            composition.backspace();
        }
        composition.push('b');
        assert_eq!(composition.text(), "cb");
        assert_eq!(composition.typed_text(), "Cb");
        composition.clear();
        assert_eq!(composition.typed_text(), "");
        assert!(!composition.has_shifted());
    }

    #[test]
    fn edits_happen_at_the_cursor() {
        let mut composition = typed("kaifa");
        assert!(composition.move_left());
        assert!(composition.move_left());
        composition.push('n');
        assert_eq!(composition.text(), "kainfa");
        assert_eq!(composition.cursor(), 4);
        assert!(composition.backspace());
        assert_eq!(composition.text(), "kaifa");
        assert!(composition.delete_forward());
        assert_eq!(composition.text(), "kaia");
        composition.move_home();
        assert!(!composition.move_left());
        assert!(!composition.backspace());
        composition.move_end();
        assert!(!composition.move_right());
        assert!(!composition.delete_forward());
    }

    #[test]
    fn delete_before_cursor_stops_at_the_start() {
        let mut composition = typed("kaifa");
        composition.move_left();
        assert!(composition.delete_before_cursor(2));
        assert_eq!(composition.text(), "kaa");
        assert_eq!(composition.cursor(), 2);
        assert!(composition.delete_before_cursor(5));
        assert_eq!(composition.text(), "a");
        assert_eq!(composition.cursor(), 0);
        assert!(!composition.delete_before_cursor(1));
        assert!(!composition.delete_before_cursor(0));
    }

    #[test]
    fn scope_is_text_before_cursor_unless_cursor_is_at_either_end() {
        let mut composition = typed("nihao");
        assert_eq!(composition.scope(), "nihao");
        assert_eq!(composition.rest(), "");
        composition.move_left();
        composition.move_left();
        composition.move_left();
        assert_eq!(composition.scope(), "ni");
        assert_eq!(composition.rest(), "hao");
        composition.move_home();
        assert_eq!(composition.scope(), "nihao");
        assert_eq!(composition.rest(), "");
    }

    #[test]
    fn draining_past_the_cursor_moves_it_to_the_end() {
        let mut composition = typed("nihao");
        for _ in 0..3 {
            composition.move_left();
        }
        composition.drain_scope();
        assert_eq!(composition.text(), "hao");
        assert_eq!(composition.cursor(), 3);
    }

    #[test]
    fn prefix_and_prepend_round_trip() {
        let mut composition = typed("yu");
        composition.push_shifted('k');
        for c in "uaide".chars() {
            composition.push(c);
        }
        let before = composition.clone();
        let prefix = composition.prefix(6);
        composition.drain_prefix(6);
        assert_eq!(prefix.typed_text(), "yuKuai");
        composition.prepend(&prefix);
        assert_eq!(composition, before);
    }

    #[test]
    fn drain_prefix_moves_cursor_back() {
        let mut composition = typed("kaifazhe");
        composition.move_left();
        composition.drain_prefix(5);
        assert_eq!(composition.text(), "zhe");
        assert_eq!(composition.cursor(), 2);
        composition.drain_prefix(10);
        assert!(composition.is_empty());
        assert_eq!(composition.cursor(), 0);
    }
}
