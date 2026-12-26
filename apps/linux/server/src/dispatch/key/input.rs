//! 按键怎么作用到 Engine / 高亮上。分流规则与 macOS 壳的 `handle_text` / `handle_command` 对齐。

use qingjian_core::{Backspace, CandidateKind, QUESTION_PREFIX, punctuation, zhuyin};
use qingjian_platform::protocol::KeyEvent;
use qingjian_platform::{CommitKey, CommitKeys, CommitRoute};

use super::{Effect, codes, with_prefix};
use crate::dispatch::Router;

impl Router {
    /// 功能键靠键码，其余靠字符。组句中修饰键 + 数字是快捷键；带 Ctrl / Alt / Win 而没配到快捷键的键归应用。
    /// 表达式模式里 Shift + 数字打的是 `^ * ( )`，不当快捷键。
    pub(crate) fn apply_key(&mut self, event: &KeyEvent) -> Effect {
        // 以词定字：组句中按快捷键取高亮候选的第一个字，带 Shift 取最后一个字。
        // 这一下把整段拼音吃掉（取字用的是这个词的读音），所以不必再问剩下的拼音怎么处理。
        if self.composing()
            && self
                .config
                .pick_char
                .is_some_and(|combo| codes::matches_pick_char(combo, event))
        {
            let Some(candidate) = self.layout_candidate(self.highlight) else {
                return Effect::Navigated;
            };
            let index = if event.modifiers.shift {
                candidate.text.chars().count().saturating_sub(1)
            } else {
                0
            };
            // 取不出字（云端词、字数与音节数对不上）就吃掉这一下，别把组合键漏给应用
            let Some(single) = self.engine.pick_char(&candidate, index) else {
                return Effect::Changed(None);
            };
            return Effect::Changed(Some(self.engine.commit(&single)));
        }
        if let Some(effect) = self.apply_commit_key(event) {
            return effect;
        }
        if self.composing()
            && !self.engine.expression_mode()
            && let Some(digit) = codes::digit_key(event.virtual_key)
            && let Some(effect) = self.apply_digit_shortcut(digit, event.modifiers.chord())
        {
            return effect;
        }
        // v 模式（算式与它的子模式）里数字属于输入内容（`v1+2`、`vts;2026-11-05`）：
        // 选候选改用 Ctrl + 数字，与 Windows 同一形状；平时 Ctrl+数字 仍是上屏译词。
        // 这一下必须放在中英文分派之前：中文模式的数字走 `apply_chinese`，
        // 落到英文模式那段里就永远轮不到。
        if let Some(digit) = codes::digit_key(event.virtual_key)
            && let Some(effect) = self.apply_expression_digit_select(digit, event.modifiers.chord())
        {
            return effect;
        }
        // 大千注音下按纯 Ctrl + `, . ; / ' -` 直接输入标点（原键位被注音韵母占用，#397）。
        let ctrl_only = event.modifiers.ctrl
            && !event.modifiers.alt
            && !event.modifiers.win
            && !event.modifiers.shift;
        if self.engine.is_zhuyin_mode()
            && !event.modifiers.caps
            && !event.modifiers.english_mode
            && ctrl_only
            && let Some(key) = zhuyin_ctrl_punct_key(event)
            && let Some(mark) = zhuyin::punctuation_for(key, self.full_width_for(false))
        {
            let prefix = if self.composing() {
                self.commit_highlighted() + &self.engine.take_held()
            } else {
                String::new()
            };
            self.engine
                .note_passthrough(mark.chars().next().unwrap_or(key));
            return Effect::Changed(Some(format!("{prefix}{mark}")));
        }
        if event.modifiers.has_command_key() {
            // 组句外放行给应用的编辑 / 选区 / 整词删快捷键会改写光标前文，清空本地历史避免喂脏上文（对齐 macOS / Windows 壳）
            if !self.composing() && is_context_breaking_shortcut(event) {
                self.engine.break_chain();
                self.engine.enter_input_box();
            }
            return Effect::Passthrough;
        }
        let Some(c) = event.character.filter(|c| !c.is_control()) else {
            return self.apply_function_key(event);
        };
        // Caps 亮着无论中英模式都直接出大写英文；英文候选只在持久英文模式、Caps 灭、应用允许时给。
        let caps = event.modifiers.caps;
        let english = caps || event.modifiers.english_mode;
        let english_candidates = event.modifiers.english_mode
            && !caps
            && self.config.english_candidates_in(self.focused_app());
        // 缓冲区为空时敲 `?` 先进问字模式（配置 `[shortcut] question_mark`，缺省关），中英文模式都行：
        // 后面跟字母就是在问字，跟别的键就还原成问号。
        if !self.composing() && c == QUESTION_PREFIX && self.engine.takes_question_mark() {
            self.engine.set_english_mode(false);
            self.engine.push(c);
            return Effect::Changed(None);
        }
        // 双拼下 Shift+V / Shift+U 进表达式 / 问字模式（全拼下的 v / u 被音节占了）。
        if !self.composing() && !english && self.engine.takes_mode_letter(c) {
            self.engine.set_english_mode(false);
            self.engine.push(c);
            return Effect::Changed(None);
        }
        let question = self.composing() && self.engine.question_mode();
        // 英文模式下问字：Caps 让字母以大写送来，按小写收进问题。
        let c = if question && english && c.is_ascii_uppercase() {
            c.to_ascii_lowercase()
        } else {
            c
        };
        // 只有一个 `?` 时敲了字母以外的键：还原成问号上屏；空格只是「把这个 ? 上屏」，其他键按没在组句重新分派。
        if question && !c.is_ascii_lowercase() && self.engine.bare_question() {
            let mark = self.restore_bare_question(english);
            if c == ' ' {
                return Effect::Changed(Some(mark));
            }
            return with_prefix(Some(mark), self.apply_key(event), c);
        }
        // 英文组词中候选被关掉（Caps 亮 / 切应用）：敲过的字母先原样上屏。
        let flushed = (self.composing() && !english_candidates && self.engine.english_mode())
            .then(|| self.engine.take_raw());
        self.engine
            .set_english_mode(english_candidates && !question);
        let effect = if english && !question {
            self.apply_english(c, english_candidates, event)
        } else {
            self.apply_chinese(c, event)
        };
        with_prefix(flushed, effect, c)
    }

    /// 组句中换过的上屏键（`[shortcut] commit_candidate` / `commit_raw`，怎么分见 `CommitKeys::route`）；
    /// 注音下缺省键仍走既有的空格一声 / 回车选词规则，自定义换键时放行生效（#1264），但缺声调时空格仍优先补一声。
    fn apply_commit_key(&mut self, event: &KeyEvent) -> Option<Effect> {
        if !self.composing() {
            return None;
        }
        if self.engine.is_zhuyin_mode() {
            if self.engine.zhuyin_needs_tone() && CommitKey::SPACE.matches(event) {
                return None;
            }
            if self.config.commit_keys == CommitKeys::default() {
                return None;
            }
        }
        let route = self.config.commit_keys.route(event);
        if route == CommitRoute::Keep {
            return None;
        }
        // 只有一个 `?`：上屏键就是「把这个 ? 上屏」，与空格、回车一样
        if route != CommitRoute::Unbound && self.engine.bare_question() {
            let english = event.modifiers.caps || event.modifiers.english_mode;
            return Some(Effect::Changed(Some(self.restore_bare_question(english))));
        }
        Some(match route {
            CommitRoute::Candidate => Effect::Changed(Some(self.commit_highlighted())),
            CommitRoute::Raw => Effect::Changed(Some(self.engine.take_raw())),
            CommitRoute::Unbound | CommitRoute::Keep => Effect::Navigated,
        })
    }

    /// 缓冲区里只有一个 `?`：清掉，还原成问号（按当前模式的全角设置转）。
    fn restore_bare_question(&mut self, english: bool) -> String {
        self.engine.clear();
        if self.full_width_for(english)
            && let Some(mark) = self.engine.punctuate(QUESTION_PREFIX)
        {
            return mark.to_owned();
        }
        self.engine.note_passthrough(QUESTION_PREFIX);
        QUESTION_PREFIX.to_string()
    }

    /// 退格 / Esc / 回车 / Tab / 方向键；没在组句时都交还应用。
    fn apply_function_key(&mut self, event: &KeyEvent) -> Effect {
        // 退格先问 Core：组句刚被删空之后那一记重复要吞在输入法里（issue #932），
        // 别让它接着删掉应用里已经上屏的字；Core 说 Released 才真的交给应用。
        if event.virtual_key == codes::BACK {
            return match self.engine.backspace(event.repeat) {
                Backspace::Released => {
                    self.engine.note_backspace();
                    Effect::Passthrough
                }
                Backspace::Deleted | Backspace::Held => Effect::Changed(None),
            };
        }
        if !self.composing() {
            // 回车交给应用：文本流里是一个段落边界（macOS 壳同样记）
            if event.virtual_key == codes::RETURN {
                self.engine.note_passthrough('\n');
            } else if event.virtual_key == codes::DELETE {
                self.engine.break_chain();
            } else if codes::moves_caret(event.virtual_key) {
                self.engine.note_caret_moved();
            }
            return Effect::Passthrough;
        }
        // 只有一个 `?` 时按了回车：回车就是「把这个 ? 上屏」，吞掉，否则聊天框会连消息一起发出去；
        // 退格 / Esc 照常删掉它。其他功能键 macOS 壳还原后交给应用，Windows 放行同步、上屏异步，
        // 先动光标再插问号会插错位置，所以还原后一并吞掉。
        if self.engine.bare_question() && !matches!(event.virtual_key, codes::BACK | codes::ESCAPE)
        {
            let english = event.modifiers.caps || event.modifiers.english_mode;
            return Effect::Changed(Some(self.restore_bare_question(english)));
        }
        match event.virtual_key {
            codes::DELETE => {
                self.engine.delete_forward();
                Effect::Changed(None)
            }
            codes::ESCAPE => {
                self.engine.clear();
                Effect::Changed(None)
            }
            codes::RETURN => {
                if self.engine.is_zhuyin_mode() {
                    if event.modifiers.shift {
                        Effect::Changed(Some(self.engine.take_raw()))
                    } else {
                        Effect::Changed(Some(self.commit_highlighted()))
                    }
                } else {
                    Effect::Changed(Some(self.engine.take_raw()))
                }
            }
            codes::TAB if event.modifiers.shift => {
                self.page(-1);
                Effect::Navigated
            }
            codes::TAB if self.engine.english_mode() => {
                Effect::Changed(Some(self.commit_highlighted()))
            }
            // 中文模式 Tab：有整句补全就接受，否则下一页。
            codes::TAB => match self.sentence.take() {
                Some(sentence) => Effect::Changed(Some(self.engine.accept_prediction(&sentence))),
                None => {
                    self.page(1);
                    Effect::Navigated
                }
            },
            codes::DOWN => {
                self.move_highlight(1);
                Effect::Navigated
            }
            codes::UP => {
                self.move_highlight(-1);
                Effect::Navigated
            }
            codes::NEXT => {
                self.page(1);
                Effect::Navigated
            }
            codes::PRIOR => {
                self.page(-1);
                Effect::Navigated
            }
            codes::LEFT => {
                self.engine.move_cursor_left();
                Effect::Changed(None)
            }
            codes::RIGHT => {
                self.engine.move_cursor_right();
                Effect::Changed(None)
            }
            codes::HOME => {
                self.engine.move_cursor_home();
                Effect::Changed(None)
            }
            codes::END => {
                self.engine.move_cursor_end();
                Effect::Changed(None)
            }
            _ => Effect::Passthrough,
        }
    }

    /// 中文模式：字母进拼音。缺省 Shift 大写是临时打英文——组句中先把拼音原样上屏、字母交给应用；
    /// 配 `[general] shift_letter = "compose"` 时大写也收进缓冲区（Core 按小写匹配、原样上屏时还原大小写）。
    /// 没在组句时的其他字符走全角标点；组句中会转全角的标点先上屏高亮候选再补标点，其余符号仍进英文直输段（见 apply_printable）。
    fn apply_chinese(&mut self, c: char, event: &KeyEvent) -> Effect {
        // 注音模式下小键盘数字与运算符直接出数字 / 半角符号，不被大千键位吞掉（#397）。
        if self.engine.is_zhuyin_mode() && codes::is_keypad(event) {
            if !self.composing() {
                return self.apply_punctuation(c, event);
            }
            let committed = self.commit_highlighted() + &self.engine.take_held();
            let effect = self.apply_punctuation(c, event);
            return with_prefix(Some(committed), effect, c);
        }
        // 注音模式下主键盘数字与 `- ; , . /` 就是键盘上的音节键，跟着进缓冲区；
        // 方向键切到候选选词态（`navigated`）后，数字键让给下游选候选。
        let is_zhuyin_key = self.engine.is_zhuyin_mode()
            && ((c.is_ascii_digit() && (!self.composing() || !self.navigated))
                || matches!(c, '-' | ';' | ',' | '.' | '/'));
        if c.is_ascii_lowercase()
            || is_zhuyin_key
            || (c.is_ascii_uppercase() && self.config.shift_letter_compose)
        {
            return Effect::Changed(self.push_letter(c));
        }
        if c.is_ascii_uppercase() {
            let raw = self.composing().then(|| self.engine.take_raw());
            self.engine.note_passthrough(c);
            return with_prefix(raw, Effect::Passthrough, c);
        }
        if !self.composing() {
            return self.apply_punctuation(c, event);
        }
        self.apply_printable(c, event)
    }

    fn push_letter(&mut self, character: char) -> Option<String> {
        let topped = self
            .engine
            .code_tops(character)
            .then(|| self.commit_highlighted());
        if topped.is_none() && self.engine.code_clears_empty(character) {
            self.engine.clear();
        }
        self.engine.push(character);
        let committed: String = topped
            .into_iter()
            .chain(self.engine.commit_unique_code())
            .collect();
        (!committed.is_empty()).then_some(committed)
    }

    /// 当前模式开着全角就让 Core 转（数字后的 `.` 与小键盘的键保持半角）；转不了的原样交给应用并告知 Core。
    fn apply_punctuation(&mut self, c: char, event: &KeyEvent) -> Effect {
        let english = event.modifiers.caps || event.modifiers.english_mode;
        if !codes::is_keypad(event)
            && self.full_width_for(english)
            && let Some(text) = self.engine.punctuate(c)
        {
            return Effect::Changed(Some(text.to_owned()));
        }
        self.engine.note_passthrough(c);
        Effect::Passthrough
    }

    /// 英文模式。开着候选：字母进缓冲区，选词与中文模式一样（空格选高亮、数字选当前页第 N 个、翻页键翻页），
    /// 词上屏后空格照样交给应用；数字对应的格子没有候选（词表没有的词、候选不足 N 个）时是标识符的一部分（`foo1`）。
    /// 回车 / 标点先把字母原样上屏。关着候选：字母由我们插入（大小写按 Shift）。
    /// 其他键按英文模式那份全角设置转，转不了的交给应用。
    fn apply_english(&mut self, c: char, candidates: bool, event: &KeyEvent) -> Effect {
        let composing = self.composing();
        if !candidates {
            let raw = composing.then(|| self.engine.take_raw());
            let effect = if c.is_ascii_alphabetic() {
                self.engine.note_passthrough(c);
                Effect::Changed(Some(c.to_string()))
            } else {
                self.apply_punctuation(c, event)
            };
            return with_prefix(raw, effect, c);
        }
        if composing
            && let Some(digit) = codes::digit(event)
            && let Some(index) = self.slot_index(digit)
        {
            return Effect::Changed(self.commit_index(index));
        }
        if c.is_ascii_alphabetic()
            || (composing && (c.is_ascii_digit() || matches!(c, '_' | '\'' | '-')))
        {
            self.engine.push(c);
            return Effect::Changed(None);
        }
        if composing && let Some(step) = codes::page_key(event, self.config.page_keys) {
            self.page(step);
            return Effect::Navigated;
        }
        let committed = composing.then(|| {
            if c == ' ' {
                self.commit_highlighted()
            } else {
                self.engine.take_raw()
            }
        });
        let effect = self.apply_punctuation(c, event);
        with_prefix(committed, effect, c)
    }

    /// 组句中的可打印键：数字选当前页第 N 个（没有这一格就进直输段），翻页键翻页，空格上屏高亮，
    /// 会转全角的标点上屏高亮候选再补标点，其余符号进英文直输段；已在直输段里就一律追加。
    /// 表达式模式（`v1+2`）里数字和运算符进算式；问字模式敲的还可能是码点（`u4e00`、`u+1f600`），数字与 `+` 进缓冲区；
    /// 微软 / 搜狗双拼的 `;` 是 ing 键，末尾有落单声母时进缓冲区。
    fn apply_printable(&mut self, c: char, event: &KeyEvent) -> Effect {
        let expression = self.engine.expression_mode();
        if self.engine.expression_input(c)
            || (self.engine.unicode_entry() && (c.is_ascii_digit() || c == '+'))
            || (c == ';' && self.engine.takes_semicolon())
        {
            self.engine.push(c);
            return Effect::Changed(None);
        }
        // 英文直输段（缓冲区里已有 `-` 这类字符）：可见字符一律追加，数字与翻页键也不再选词 / 翻页；
        // 空格整段原样上屏，空格本身也要在（`hello, world`）；高亮挪到邮箱地址上时只上屏地址。
        if self.engine.raw_mode() {
            if c == ' ' {
                let address = self
                    .layout_candidate(self.highlight)
                    .is_some_and(|candidate| candidate.kind == CandidateKind::Shortcut);
                let committed = self.commit_highlighted();
                if address {
                    return Effect::Changed(Some(committed));
                }
                self.engine.note_passthrough(c);
                return with_prefix(Some(committed), Effect::Passthrough, c);
            }
            if c.is_ascii_graphic() {
                self.engine.push(c);
                return Effect::Changed(None);
            }
        }
        if let Some(digit) = codes::digit(event)
            && (!self.engine.is_zhuyin_mode() || self.navigated)
        {
            if let Some(index) = self.slot_index(digit) {
                return Effect::Changed(self.commit_index(index));
            }
            // 问字模式里数字不是问题的一部分：没有这一格就不算
            if self.engine.question_mode() {
                return Effect::Changed(None);
            }
        }
        // 组句中二三候选符号快捷键（`[shortcut] select_second` / `select_third`，缺省关）；
        // 避开算式、问字、辅码态、注音、翻页键，以及当前页不足 2 / 3 个候选的情况（落回原语义）。
        if !expression
            && !self.engine.question_mode()
            && !self.engine.in_aux()
            && !self.engine.is_zhuyin_mode()
            && codes::page_key(event, self.config.page_keys).is_none()
            && let Some(slot) = self.config.quick_select.slot(c)
            && let Some(index) = self.slot_index(slot)
        {
            return Effect::Changed(self.commit_index(index));
        }
        if let Some(step) = codes::page_key(event, self.config.page_keys) {
            self.page(step);
            return Effect::Navigated;
        }
        if c == ' ' {
            if self.engine.zhuyin_needs_tone() {
                self.engine.push(c);
                return Effect::Changed(None);
            }
            return Effect::Changed(Some(self.commit_highlighted()));
        }
        // 表达式 / 问字模式下的其他字符不进缓冲区（与 macOS 壳一致）；
        // 普通拼音组句里的标点也一样——会转全角的（`,` `.` `?` `!` 引号、括号这些）先把高亮候选上屏再补标点
        //（`nihao,` 一气打完「你好，」），翻页键已在前面上方拦走，数字后的 `.` 是否保持半角由 Core 判断；
        // 这条上屏行为由 `[general] punct_commits` 控制（缺省关：标点进英文直输段）。
        // 不会转的符号（`-` `/` `@`）仍进英文直输段。Core 把缓冲区里的 `'` 一律当隔音符：
        // 问字 / 算式里的 `'` 照旧进缓冲区，拼音组句时只有手动分词键（`[shortcut] separator`）换成 `'` 进去，
        // 分词键改走或关掉后 `'` 当普通标点处理，免得它仍在分词。
        let special = expression || self.engine.question_mode();
        let is_separator = !self.engine.in_aux()
            && if special {
                c == '\''
            } else {
                !self.engine.is_zhuyin_mode() && self.config.separator_key == Some(c)
            };
        if is_separator {
            self.engine.push('\'');
            return Effect::Changed(None);
        }
        if special
            || c == '\''
            || ((self.config.punct_commits || self.engine.composing_code())
                && punctuation::converts(c))
        {
            // 高亮候选没吃完拼音时它留在组句里：连同前面留着的先交给应用，标点才接得在后面
            let committed = self.commit_highlighted() + &self.engine.take_held();
            let effect = self.apply_punctuation(c, event);
            return with_prefix(Some(committed), effect, c);
        }
        self.engine.push(c);
        Effect::Changed(None)
    }

    /// 数字键在当前页对应的格子下标；这一页没有这一格（`gpt6` 只有三个候选）返回 `None`，数字当内容进缓冲区。
    /// 云端词还没到的占位格算有：按了不算，免得结果一到就选错。
    pub(super) fn slot_index(&self, digit: usize) -> Option<usize> {
        let page_size = self.config.page_size;
        let index = self.highlight / page_size * page_size + digit - 1;
        (digit <= page_size && index < self.candidate_count()).then_some(index)
    }

    /// 上屏高亮候选；纯形码空码清除，其他无候选时缓冲原样上屏。
    fn commit_highlighted(&mut self) -> String {
        if self.engine.composing_code() && self.candidate_count() == 0 {
            self.engine.clear();
            return String::new();
        }
        match self.commit_index(self.highlight) {
            Some(text) => text,
            None => self.engine.take_raw(),
        }
    }

    pub(super) fn composing(&self) -> bool {
        !self.engine.composition().is_empty()
    }
}

/// 组句外放行给应用的 Ctrl 编辑快捷键是否会改动光标前文（`Ctrl+A/V/X/Y/Z`、`Ctrl+Backspace/Delete`，含带 Shift 的重做/纯文本粘贴）。
fn is_context_breaking_shortcut(event: &KeyEvent) -> bool {
    let chord = event.modifiers.chord();
    if !(chord.ctrl && !chord.alt && !chord.win) {
        return false;
    }
    matches!(
        event.virtual_key,
        codes::BACK | codes::DELETE | 0x41 | 0x56 | 0x58 | 0x59 | 0x5A
    ) || event
        .character
        .is_some_and(|c| matches!(c.to_ascii_lowercase(), 'a' | 'v' | 'x' | 'y' | 'z'))
}

/// 大千注音 `Ctrl + 标点` 对应的半角标点键（兼容 X11/Wayland 虚拟键码与 ASCII 字符）。
fn zhuyin_ctrl_punct_key(event: &KeyEvent) -> Option<char> {
    match event.virtual_key {
        0xBC => Some(','),
        0xBE => Some('.'),
        0xBA => Some(';'),
        0xBF => Some('/'),
        0xDE => Some('\''),
        0xBD => Some('-'),
        _ => event
            .character
            .filter(|c| matches!(c, ',' | '.' | ';' | '/' | '\'' | '-')),
    }
}

#[cfg(test)]
mod context_shortcut_tests {
    use qingjian_platform::protocol::KeyModifiers;

    use super::*;

    fn ctrl_event(vk: u32, shift: bool) -> KeyEvent {
        KeyEvent {
            virtual_key: vk,
            character: None,
            modifiers: KeyModifiers {
                ctrl: true,
                shift,
                ..KeyModifiers::default()
            },
            repeat: false,
        }
    }

    #[test]
    fn context_breaking_shortcuts_match_edits_and_ignore_readonly_commands() {
        for vk in [codes::BACK, codes::DELETE, 0x41, 0x56, 0x58, 0x59, 0x5A] {
            assert!(is_context_breaking_shortcut(&ctrl_event(vk, false)));
        }
        assert!(is_context_breaking_shortcut(&ctrl_event(0x56, true)));
        assert!(is_context_breaking_shortcut(&ctrl_event(0x5A, true)));
        for vk in [0x43, 0x53, 0x46] {
            assert!(!is_context_breaking_shortcut(&ctrl_event(vk, false)));
        }
        let mut alt_ctrl = ctrl_event(0x41, false);
        alt_ctrl.modifiers.alt = true;
        assert!(!is_context_breaking_shortcut(&alt_ctrl));
    }
}
