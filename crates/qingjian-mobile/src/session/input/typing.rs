//! 打字：字母、九宫格、十四键、注音、分隔符与标点，滑行输入与空格。

use qingjian_core::{SwipeKey, SwipeLexicon, SwipePoint, TouchHint};

use crate::gesture::ShiftState;
use crate::layout::{KeyboardMode, half_of_full};
use crate::session::ShellCommand;
use crate::session::input::InputSession;

impl InputSession {
    /// 输入一个字母键（全拼 / 双拼 / 五笔 / 英文 / 日语罗马音）。
    pub fn push_letter(&mut self, ch: char, upper: bool) -> Option<ShellCommand> {
        self.push_letter_with_hint(ch, upper, None)
    }

    /// 同 [`Self::push_letter`]，并带上落点提示。
    pub fn push_letter_with_hint(
        &mut self,
        ch: char,
        upper: bool,
        hint: Option<TouchHint>,
    ) -> Option<ShellCommand> {
        if self.direct_input {
            let out = if upper {
                ch.to_ascii_uppercase()
            } else {
                ch.to_ascii_lowercase()
            };
            return Some(ShellCommand::CommitText(out.to_string()));
        }
        if let Some(kana) = &mut self.kana {
            if upper && ch.is_ascii_alphabetic() {
                let mut commit = kana.hiragana();
                kana.clear();
                commit.push(ch.to_ascii_uppercase());
                self.refresh();
                return Some(ShellCommand::CommitText(commit));
            }
            kana.push(ch.to_ascii_lowercase());
            self.refresh();
            return None;
        }
        if !self.chinese_mode() {
            let letter = if upper {
                ch.to_ascii_uppercase()
            } else {
                ch.to_ascii_lowercase()
            };
            if !self.english_candidates {
                let mut commit = self.engine.take_raw();
                commit.push(letter);
                self.refresh();
                return Some(ShellCommand::CommitText(commit));
            }
            self.engine.push(letter);
            self.refresh();
            return None;
        }
        // 中文模式下按住 Shift 直接输入大写字母；但双拼/五笔空缓冲区的 Shift+U / Shift+V 是问字/算式模式入口
        if upper {
            let upper_ch = ch.to_ascii_uppercase();
            if !self.is_composing() && self.engine.takes_mode_letter(upper_ch) {
                self.engine.push(upper_ch);
                self.refresh();
                return None;
            }
            let mut commit = self.engine.take_raw();
            commit.push(upper_ch);
            self.refresh();
            return Some(ShellCommand::CommitText(commit));
        }
        let lower = ch.to_ascii_lowercase();
        if self.engine.code_clears_empty(lower) {
            self.engine.clear();
        }
        self.engine.push_with_hint(lower, hint);
        self.refresh();
        None
    }

    /// 输入九宫格数字键 `'1'`..=`'9'`。
    pub fn push_nine_key(&mut self, digit: char) -> Option<ShellCommand> {
        self.push_nine_key_with_hint(digit, None)
    }

    /// 同 [`Self::push_nine_key`]，并带上落点提示。
    pub fn push_nine_key_with_hint(
        &mut self,
        digit: char,
        hint: Option<TouchHint>,
    ) -> Option<ShellCommand> {
        if self.direct_input || !self.chinese_mode() {
            return Some(ShellCommand::CommitText(digit.to_string()));
        }
        if self.active_mode != KeyboardMode::NineKey {
            self.active_mode = KeyboardMode::NineKey;
            self.sync_scheme_to_engine();
        }
        if digit == '1' {
            self.push_separator();
            return None;
        }
        self.engine.push_with_hint(digit, hint);
        self.refresh();
        None
    }

    /// 九宫格 / 十四键组句期间长按选中小写字母：直接推入当前缓冲区定下这一位字母。
    pub fn push_raw_letter(&mut self, ch: char) {
        if self.kana.is_some() || !self.is_composing() {
            return;
        }
        self.engine.push(ch.to_ascii_lowercase());
        self.refresh();
    }

    /// 组句中提交首候选（无候选则原样提交原始字母；日语提交平假名）。
    pub fn select_first_or_raw(&mut self) -> Vec<ShellCommand> {
        let mut commands = Vec::new();
        if let Some(kana) = &mut self.kana {
            if !kana.is_empty() {
                let committed = kana.hiragana();
                kana.clear();
                if !committed.is_empty() {
                    commands.push(ShellCommand::CommitText(committed));
                }
                self.refresh();
            }
            return commands;
        }
        if !self.is_composing() {
            return commands;
        }
        let committed = if self.typing_strokes() {
            self.commit_every_segment()
        } else if let Some(first) = self.raw_candidates.items.first().cloned() {
            let text = self.engine.commit(&first);
            if text.is_empty() {
                self.engine.take_raw()
            } else {
                text
            }
        } else {
            self.engine.take_raw()
        };
        if !committed.is_empty() {
            commands.push(ShellCommand::CommitText(committed));
        }
        self.refresh();
        commands
    }

    /// 输入十四键并键键码（大写首字母 `'Q'`/`'E'`…）。
    pub fn push_fourteen_key(&mut self, code: char) -> Option<ShellCommand> {
        if self.direct_input || !self.chinese_mode() {
            return Some(ShellCommand::CommitText(
                code.to_ascii_lowercase().to_string(),
            ));
        }
        if self.active_mode != KeyboardMode::FourteenKey {
            self.active_mode = KeyboardMode::FourteenKey;
            self.sync_scheme_to_engine();
        }
        self.engine.push(code.to_ascii_uppercase());
        self.refresh();
        None
    }

    /// 输入分词符（九宫格「1 分词」、十四键「分词」、全键盘/双拼组句中「分词」；仅组句中生效）。
    pub fn push_separator(&mut self) {
        if !self.is_composing() {
            return;
        }
        let text = self.engine.composition().text();
        let cursor = self.engine.composition().cursor().min(text.len());
        if cursor > 0 && !text[..cursor].ends_with('\'') {
            self.engine.push('\'');
            self.refresh();
        }
    }

    /// 输入大千注音键码（对应电脑键盘 ASCII 键码）。
    pub fn push_zhuyin(&mut self, code: char) -> Option<ShellCommand> {
        if self.direct_input || !self.chinese_mode() {
            return Some(ShellCommand::CommitText(code.to_string()));
        }
        if self.active_mode != KeyboardMode::Zhuyin {
            self.active_mode = KeyboardMode::Zhuyin;
            self.sync_scheme_to_engine();
        }
        self.engine.push(code);
        self.refresh();
        None
    }

    /// 输入笔画键码（`h`/`s`/`p`/`n`/`z`/`?`）。
    pub fn push_stroke(&mut self, code: char) -> Option<ShellCommand> {
        if self.direct_input || !self.chinese_mode() {
            return Some(ShellCommand::CommitText(
                qingjian_core::stroke::display_char(code).to_string(),
            ));
        }
        if self.active_mode != KeyboardMode::Stroke {
            self.active_mode = KeyboardMode::Stroke;
            self.sync_scheme_to_engine();
        }
        self.engine.push(code);
        self.refresh();
        None
    }

    /// 中文标点键转换（经 Core 处理全半角与数字后的小数点、引号配对）。
    pub fn punctuate(&mut self, half: char) -> String {
        if self.direct_input || self.plain_punctuation || !self.chinese_mode() {
            self.engine.note_passthrough(half);
            return half.to_string();
        }
        match self.engine.punctuate(half) {
            Some(text) => text.to_owned(),
            None => {
                self.engine.note_passthrough(half);
                half.to_string()
            }
        }
    }

    /// 左侧栏的一个符号点下去要上屏的文字：全角标点经 Core 转换（数字后的句点仍是半角），其余与键面一致。
    pub(crate) fn side_symbol(&mut self, label: &str) -> String {
        if let Some(half) = half_of_full(label) {
            return self.punctuate(half);
        }
        let mut chars = label.chars();
        if let (Some(c), None) = (chars.next(), chars.next())
            && c.is_ascii()
        {
            self.engine.note_passthrough(c);
        }
        label.to_owned()
    }

    /// 九宫格左侧栏点选一个拼音音节。
    pub fn pin_pinyin(&mut self, syllable: &str) {
        self.engine.pin_nine_key(syllable);
        self.refresh();
    }

    /// 笔画左侧栏点选一个高频偏旁部首。
    pub fn apply_stroke_radical(&mut self, label: &str) {
        if self.engine.apply_stroke_radical(label) {
            self.refresh();
        }
    }

    /// 滑行输入解码：中文按拼音词库、英文按英文词表解出字母串后推入组句；
    /// 直通/关英文候选/非组句态按住 Shift 时按 Shift 大小写直接上屏。
    pub fn apply_swipe(
        &mut self,
        trace: &[SwipePoint],
        keys: &[SwipeKey],
        shift: ShiftState,
    ) -> Option<ShellCommand> {
        if trace.len() < 2 || keys.is_empty() || self.japanese_mode() {
            return None;
        }
        let lexicon = if !self.chinese_mode() {
            self.swipe_english.get_or_init(|| {
                self.engine
                    .english_words()
                    .map(SwipeLexicon::from_word_list)
                    .unwrap_or_default()
            })
        } else {
            self.swipe_pinyin
                .get_or_init(|| SwipeLexicon::from_dictionary(self.engine.dictionary()))
        };
        let letters = self
            .swipe_decoder
            .decode(trace, keys, lexicon)
            .into_iter()
            .next()
            .unwrap_or_default();
        if letters.is_empty() {
            return None;
        }
        let direct_commit = self.direct_input
            || (!self.chinese_mode() && !self.english_candidates)
            || (!self.is_composing() && shift.is_upper());
        if direct_commit {
            let cased = match shift {
                ShiftState::Locked => letters.to_ascii_uppercase(),
                ShiftState::Once => {
                    let mut chars = letters.chars();
                    match chars.next() {
                        Some(first) => {
                            let mut out = first.to_ascii_uppercase().to_string();
                            out.push_str(chars.as_str());
                            out
                        }
                        None => letters,
                    }
                }
                ShiftState::Off => letters,
            };
            return Some(ShellCommand::CommitText(cased));
        }
        for ch in letters.chars() {
            self.engine.push(ch);
        }
        self.refresh();
        None
    }

    /// 空格键：注音音节缺声调时补一声；组句中上屏首选（无候选则原样上屏）；非组句收起联想并插入空格。
    pub fn space(&mut self) -> Vec<ShellCommand> {
        if !self.is_composing() {
            self.dismiss_offers();
            return vec![ShellCommand::CommitText(" ".to_owned())];
        }
        if self.kana.is_some() {
            let cmds = self.select_candidate(0);
            if !cmds.is_empty() {
                return cmds;
            }
            return self.return_key().into_iter().collect();
        }
        if self.engine.zhuyin_needs_tone() {
            self.engine.push(' ');
            self.refresh();
            return Vec::new();
        }
        if !self.chinese_mode() {
            let mut raw = self.engine.take_raw();
            raw.push(' ');
            self.refresh();
            return vec![ShellCommand::CommitText(raw)];
        }
        if !self.raw_candidates.items.is_empty() {
            return self.select_candidate(0);
        }
        let raw = self.engine.take_raw();
        self.refresh();
        (!raw.is_empty())
            .then_some(ShellCommand::CommitText(raw))
            .into_iter()
            .collect()
    }
}
