//! 一个键上有几个字母的手机键盘：九键（数字键）与十四键（全键盘两两并键）。

use std::sync::LazyLock;

use super::table::CodeTable;

static NINE_TABLE: LazyLock<CodeTable> = LazyLock::new(|| CodeTable::build(Keypad::Nine));
static FOURTEEN_TABLE: LazyLock<CodeTable> = LazyLock::new(|| CodeTable::build(Keypad::Fourteen));

/// 哪种并键键盘。缓冲区里记的是键的码，读法交给词库与整句分辨；两种键盘的码不重叠，
/// 都不是小写字母，所以码与拼音列选定的字母可以混在一起。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Keypad {
    /// 九宫格：`2`–`9`，abc 是 `2`，wxyz 是 `9`。
    #[default]
    Nine,

    /// 十四键：全键盘三排两两并成一个键，码是键上第一个字母的大写：
    /// qw `Q`、er `E`、ty `T`、ui `U`、op `O`；as `A`、df `D`、gh `G`、jk `J`、l `L`；zx `Z`、cv `C`、bn `B`、m `M`。
    Fourteen,
}

impl Keypad {
    /// 字母所在键的码；不是小写字母返回 `None`。
    pub fn code_of(self, letter: char) -> Option<char> {
        match self {
            Self::Nine => Some(match letter {
                'a'..='c' => '2',
                'd'..='f' => '3',
                'g'..='i' => '4',
                'j'..='l' => '5',
                'm'..='o' => '6',
                'p'..='s' => '7',
                't'..='v' => '8',
                'w'..='z' => '9',
                _ => return None,
            }),
            Self::Fourteen => Some(match letter {
                'q' | 'w' => 'Q',
                'e' | 'r' => 'E',
                't' | 'y' => 'T',
                'u' | 'i' => 'U',
                'o' | 'p' => 'O',
                'a' | 's' => 'A',
                'd' | 'f' => 'D',
                'g' | 'h' => 'G',
                'j' | 'k' => 'J',
                'l' => 'L',
                'z' | 'x' => 'Z',
                'c' | 'v' => 'C',
                'b' | 'n' => 'B',
                'm' => 'M',
                _ => return None,
            }),
        }
    }

    /// `c` 是不是这种键盘上一个键的码。
    pub fn is_code(self, c: char) -> bool {
        match self {
            Self::Nine => matches!(c, '2'..='9'),
            Self::Fourteen => matches!(
                c,
                'Q' | 'E' | 'T' | 'U' | 'O' | 'A' | 'D' | 'G' | 'J' | 'L' | 'Z' | 'C' | 'B' | 'M'
            ),
        }
    }

    /// 一串字母按这种键盘打出来的码（`nihao` 在九键上是 `64426`）；不是小写字母的字符跳过。
    pub fn codes(self, letters: &str) -> String {
        letters.chars().filter_map(|c| self.code_of(c)).collect()
    }

    pub(super) fn table(self) -> &'static CodeTable {
        match self {
            Self::Nine => &NINE_TABLE,
            Self::Fourteen => &FOURTEEN_TABLE,
        }
    }
}
