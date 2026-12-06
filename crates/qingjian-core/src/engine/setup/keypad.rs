//! 九宫格方案的开关与并键键盘，以及随键盘和模糊音规则一起换的码表。

use crate::engine::Engine;
use crate::nine_key::{CodeTable, Keypad};

impl Engine {
    /// 九宫格方案开关（手机 9 键或 14 键，见 [`Self::set_keypad`]）。与双拼、注音一样是输入方案，不是模式。
    pub fn set_nine_key(&mut self, on: bool) {
        if self.nine_key != on {
            self.chain.clear_code_words();
        }
        self.nine_key = on;
        self.forget_span_cache();
    }

    pub fn is_nine_key(&self) -> bool {
        self.nine_key
    }

    /// 九宫格方案用哪种并键键盘：九键的数字键，或十四键（全键盘两两并键）。只在 [`Self::set_nine_key`] 开着时起作用；
    /// 换键盘时缓冲区里的码对不上，壳先清掉组句再换。
    pub fn set_keypad(&mut self, keypad: Keypad) {
        if self.keypad != keypad {
            self.chain.clear_code_words();
            self.keypad = keypad;
            self.rebuild_nine_key_fuzzy_table();
        }
        self.forget_span_cache();
    }

    pub fn keypad(&self) -> Keypad {
        self.keypad
    }

    pub(in crate::engine) fn nine_key_table(&self) -> &CodeTable {
        self.nine_key_fuzzy_table
            .as_ref()
            .unwrap_or_else(|| self.keypad.table())
    }

    pub(super) fn rebuild_nine_key_fuzzy_table(&mut self) {
        let extra = self.fuzzy.virtual_syllables();
        self.nine_key_fuzzy_table = if extra.is_empty() {
            None
        } else {
            Some(CodeTable::build_with_extra(self.keypad, &extra))
        };
    }
}
