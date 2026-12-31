//! 中文模式下的全角标点，以及各模式通用的成对符号（[`Pairs`]）。
//!
//! 组句期间 `,` `.` 是翻页键、`-` `=` 也是，这些由壳决定；这里只回答「这个半角字符在中文模式下该变成什么」。

mod pairs;

pub use pairs::{PairEdit, Pairs};

/// 这个半角字符是不是会转成全角标点的一员（`,` `.` `?` `!` 引号、括号这些）。
/// 壳用它分流组句中的标点：会转的先把高亮候选上屏再补标点（`nihao,` 一气打完「你好，」），
/// 其余（`-` `@`）仍进英文直输段。数字后的 `.` 保持半角是 [`Punctuation::convert`] 的状态决定的，
/// 这里照算「会转」，上屏候选后交给它判断即可。
pub fn converts(c: char) -> bool {
    matches!(
        c,
        ',' | '.'
            | '?'
            | '!'
            | ':'
            | ';'
            | '('
            | ')'
            | '['
            | ']'
            | '{'
            | '}'
            | '<'
            | '>'
            | '\\'
            | '/'
            | '^'
            | '_'
            | '$'
            | '~'
            | '"'
            | '\''
            | '`'
    )
}

/// 引号成对切换与成对符号的状态。
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Punctuation {
    /// 下一个 `"` 是左引号。
    double_quote_open: bool,

    /// 下一个 `'` 是左引号。
    single_quote_open: bool,

    /// 光标前紧挨着几个 ASCII 数字；不为零时 `.` 保持半角（`3.14`）。
    digits_before: usize,

    /// 补过、还没跳过的右半边。
    pairs: Pairs,
}

impl Punctuation {
    /// 半角字符对应的全角标点；不需要转换的返回 `None`，壳把原字符交给应用。
    pub fn convert(&mut self, c: char) -> Option<&'static str> {
        // 数字自己不转换，接着由 `note_passthrough` 续上计数；别的字符都把它断开
        let after_digit = self.digits_before > 0;
        if !c.is_ascii_digit() {
            self.digits_before = 0;
        }
        let converted = match c {
            ',' => "，",
            '.' if after_digit => return None,
            '.' => "。",
            '?' => "？",
            '!' => "！",
            ':' => "：",
            ';' => "；",
            '(' => "（",
            ')' => "）",
            '[' => "【",
            ']' => "】",
            // macOS / Windows 键盘 ⇧[ ⇧] 产生的字符；与 [ ] 的方头括号区分，出直角引号
            '{' => "「",
            '}' => "」",
            '<' => "《",
            '>' => "》",
            // 与搜狗、微软一致：全角下 `/` 与 `\` 都出顿号；半角时壳不走转换，原样出斜杠。
            '/' | '\\' => "、",
            '^' => "……",
            '_' => "——",
            '$' => "￥",
            '~' => "～",
            // 外国人名的间隔号（约翰·史密斯），与微软拼音、搜狗一致（issue #831）
            '`' => "·",
            '"' => {
                self.double_quote_open = !self.double_quote_open;
                if self.double_quote_open { "“" } else { "”" }
            }
            '\'' => {
                self.single_quote_open = !self.single_quote_open;
                if self.single_quote_open { "‘" } else { "’" }
            }
            _ => return None,
        };
        Some(converted)
    }

    /// 壳把没有转换的字符原样交给应用后调用，用来记住「刚打了数字」。
    pub fn note_passthrough(&mut self, c: char) {
        self.count_digits(c.encode_utf8(&mut [0; 4]));
        self.pairs.note_typed();
    }

    /// 组句缓冲区收进了一个按键：断开数字计数，不再等着跳过右半边。
    /// 九宫格、大千注音的键码本身就是数字，没有上屏，不计入（#1367）。
    pub fn note_composing(&mut self) {
        self.digits_before = 0;
        self.pairs.note_typed();
    }

    /// 有文本上屏后调用（候选、拼音、英文词），数字状态按最后一个字符更新。
    pub fn note_committed(&mut self, text: &str) {
        self.count_digits(text);
        self.pairs.note_typed();
    }

    /// 光标前删掉了一个字符：删完还是数字才接着算，再往前是什么不知道就当不是。
    pub fn note_backspace(&mut self) {
        self.digits_before = self.digits_before.saturating_sub(1);
    }

    /// 光标离开了刚才的位置（方向键、换输入框、切应用）：不知道前面是不是数字，当作不是。
    pub fn note_caret_moved(&mut self) {
        self.forget_digits();
    }

    /// 接下来的 `.` 不当作跟在数字后面。
    pub fn forget_digits(&mut self) {
        self.digits_before = 0;
    }

    /// 光标前又多了 `text`：数它末尾连着的数字，整段都是数字时接在原来的后面。
    fn count_digits(&mut self, text: &str) {
        let tail = text.bytes().rev().take_while(u8::is_ascii_digit).count();
        self.digits_before = if tail == text.len() {
            self.digits_before + tail
        } else {
            tail
        };
    }

    /// 成对符号的记录，见 [`Pairs`]。
    pub fn pairs(&mut self) -> &mut Pairs {
        &mut self.pairs
    }

    /// 符号 `text` 要上屏了，按成对规则改（见 [`Pairs::edit`]）。开着成对时中文弯引号的左右由成对记录定：
    /// 补过、还没跳过的右引号才是右引号，别的一律当左引号补一对——交替状态可能停在上一次（删掉过半边、挪过光标），
    /// 不能再信它；左右交替跟着成对记录走，关了成对之后接着交替也是对的。
    pub fn pair(&mut self, text: &str, enabled: bool) -> Option<PairEdit> {
        let text = match text {
            "”" if enabled && !self.pairs.closes('”') => "“",
            "’" if enabled && !self.pairs.closes('’') => "‘",
            _ => text,
        };
        let edit = self.pairs.edit(text, enabled);
        match &edit {
            Some(PairEdit::Insert { text, .. }) if text.starts_with('“') => {
                self.double_quote_open = true
            }
            Some(PairEdit::Insert { text, .. }) if text.starts_with('‘') => {
                self.single_quote_open = true
            }
            Some(PairEdit::Skip { closer: '”' }) => self.double_quote_open = false,
            Some(PairEdit::Skip { closer: '’' }) => self.single_quote_open = false,
            _ => {}
        }
        edit
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_common_marks_and_toggles_quotes() {
        let mut p = Punctuation::default();
        assert_eq!(p.convert(','), Some("，"));
        assert_eq!(p.convert('"'), Some("“"));
        assert_eq!(p.convert('"'), Some("”"));
        assert_eq!(p.convert('\''), Some("‘"));
        assert_eq!(p.convert('\''), Some("’"));
        assert_eq!(p.convert('a'), None);
        assert_eq!(p.convert('-'), None);
    }

    // macOS 壳把 ⇧[ / ⇧] 当作字符 { / } 传进来，没有映射就原样上屏了半角花括号（issue #228）
    #[test]
    fn shifted_brackets_map_to_corner_quotes() {
        let mut p = Punctuation::default();
        assert_eq!(p.convert('{'), Some("「"));
        assert_eq!(p.convert('}'), Some("」"));
        assert_eq!(p.convert('['), Some("【"));
        assert_eq!(p.convert(']'), Some("】"));
    }

    #[test]
    fn backtick_maps_to_middle_dot() {
        assert_eq!(Punctuation::default().convert('`'), Some("·"));
    }

    #[test]
    fn slash_and_backslash_map_to_dunhao() {
        assert_eq!(Punctuation::default().convert('/'), Some("、"));
        assert_eq!(Punctuation::default().convert('\\'), Some("、"));
    }

    #[test]
    fn period_after_digit_stays_ascii() {
        let mut p = Punctuation::default();
        p.note_passthrough('3');
        assert_eq!(p.convert('.'), None);
        assert_eq!(p.convert('.'), Some("。"));
        p.note_committed("第1");
        assert_eq!(p.convert('.'), None);
        p.note_committed("开发");
        assert_eq!(p.convert('.'), Some("。"));
    }

    /// 数字后隔了空格、换行或挪了光标，`.` 就是句号；退格后按剩下的数字算。
    #[test]
    fn period_is_full_width_once_the_digit_is_no_longer_before_the_caret() {
        // 壳对每个直通字符先问 `convert` 再 `note_passthrough`
        fn typed(p: &mut Punctuation, text: &str) {
            for c in text.chars() {
                assert_eq!(p.convert(c), None);
                p.note_passthrough(c);
            }
        }
        for gap in [" ", "  ", "\n"] {
            let mut p = Punctuation::default();
            typed(&mut p, "3");
            typed(&mut p, gap);
            assert_eq!(p.convert('.'), Some("。"), "{gap:?}");
        }
        let mut p = Punctuation::default();
        typed(&mut p, "3");
        p.note_caret_moved();
        assert_eq!(p.convert('.'), Some("。"));

        typed(&mut p, "35");
        p.note_backspace();
        assert_eq!(p.convert('.'), None);
        typed(&mut p, "3");
        p.note_backspace();
        assert_eq!(p.convert('.'), Some("。"));
        p.note_committed("第12");
        p.note_backspace();
        assert_eq!(p.convert('.'), None);
    }

    /// `converts` 与 `convert` 能转的字符集合一致（数字后的 `.` 除外，那是状态决定的）。
    #[test]
    fn converts_covers_exactly_the_convertible_characters() {
        for c in ('\t'..='~').filter(char::is_ascii_graphic) {
            let convertible = Punctuation::default().convert(c).is_some();
            assert_eq!(converts(c), convertible, "{c}");
        }
        assert!(converts('\''));
        assert!(!converts('a'));
        assert!(!converts('-'));
        assert!(converts('/'));
        assert!(!converts('@'));
        assert!(!converts('中'));
    }
}
