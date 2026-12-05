//! 缓冲区与模式：按键进出、光标移动、表达式 / 英文直输 / 问字等模式判断、标点与上屏链。

use super::backspace::Backspace;
use super::commit::LastCommit;
use super::input_log::{INPUT_LOG_VERSION, InputLogEntry, InputLogger, InputSource};
use super::learning::Learner;
use super::mode_keys::QUESTION_PREFIX;
use super::{Engine, RECENT_COMMITS};
use crate::composition::Composition;
use crate::engine::keys::{is_raw, looks_like_english_word, segment_longest_prefix};
use crate::shortcut;
use std::time::Instant;

/// 直通字符攒到这么多就先写一条，免得长时间纯英文输入时一条攒得没边。
const MAX_PENDING_PASSTHROUGH: usize = 200;

impl Engine {
    /// 中文模式下把半角字符转成全角标点；不需要转换返回 `None`。
    pub fn punctuate(&mut self, c: char) -> Option<&'static str> {
        // 组句外敲的标点：辅码态到此结束（壳已经把高亮候选上屏了）
        self.aux_code = None;
        let converted = self.full_width_punctuation_of(c);
        if let Some(text) = converted {
            self.note_text(text);
            self.remember_commit(LastCommit::plain(text));
            // 全角标点也是文本流的一部分，与直通字符攒在一起
            self.passthrough_pending.push_str(text);
        } else {
            self.recent_commits.clear();
        }
        self.chain.reset();
        converted
    }

    /// 中文标点开着、`c` 又没被指定保持半角时转成的全角标点。
    pub(super) fn full_width_punctuation_of(&mut self, c: char) -> Option<&'static str> {
        if self.full_width_punctuation && !self.half_width_symbols.contains(&c) {
            self.punctuation.convert(c)
        } else {
            None
        }
    }

    /// 壳把字符原样透传给应用后告知，用于「数字后的点保持半角」，也记入输入历史与输入日志（攒成一条 `passthrough`）。
    pub fn note_passthrough(&mut self, c: char) {
        self.punctuation.note_passthrough(c);
        let text = c.encode_utf8(&mut [0; 4]).to_owned();
        self.note_text(&text);
        self.chain.reset();
        self.remember_commit(LastCommit::plain(&text));
        self.passthrough_pending.push(c);
        if self.passthrough_pending.chars().count() >= MAX_PENDING_PASSTHROUGH {
            self.flush_passthrough();
        }
    }

    /// 把攒着的直通字符写成一条输入日志。上屏、上文断开、会话记录前都调，保证日志里的顺序与真实顺序一致。
    pub(super) fn flush_passthrough(&mut self) {
        if self.passthrough_pending.is_empty() {
            return;
        }
        let text = std::mem::take(&mut self.passthrough_pending);
        self.logger.record(InputLogEntry::Passthrough { text });
    }

    /// 壳告知光标离开了刚才上屏的位置（切换应用、点了别处、停用输入法）：之后上屏的词按句首记。
    /// 上次断开之后有过上屏才往输入日志记一条 `break`，连着失焦几次只记一次。
    pub fn break_chain(&mut self) {
        self.chain.reset();
        self.punctuation.pairs().clear();
        self.recent_commits.clear();
        self.flush_passthrough();
        self.finish_examples();
        if self.committed_since_break {
            self.committed_since_break = false;
            self.logger.record(InputLogEntry::Break {
                app: self.application.clone(),
            });
        }
    }

    /// 壳告知正在输入的应用（macOS bundle identifier / Windows exe 名），写进输入日志；不知道就给 `None`。
    pub fn set_application(&mut self, app: Option<String>) {
        self.history.set_application(app.as_deref());
        self.application = app;
    }

    /// 焦点进了一个输入框（壳在 IMK `activateServer`、Fcitx focus in 时调）：之前在这个应用里打的字不再当前文。
    pub fn enter_input_box(&mut self) {
        self.history.forget_current();
    }

    pub fn application(&self) -> Option<&str> {
        self.application.as_deref()
    }

    /// 壳翻了一页候选：记进这段组句的翻页数（写进输入日志，候选质量的隐式信号）。
    pub fn note_page_turn(&mut self) {
        self.page_turns = self.page_turns.saturating_add(1);
    }

    /// 往输入日志记一条会话信息（版本、平台、本地模型开没开）。壳在启动和打开日志时调。
    pub fn log_session(&mut self, version: &str, platform: &str) {
        self.flush_passthrough();
        self.logger.record(InputLogEntry::Session {
            v: INPUT_LOG_VERSION,
            version: version.to_owned(),
            platform: platform.to_owned(),
            model: self.has_sentence_scorer(),
            scheme: self.scheme_key(),
        });
    }

    /// 键盘方案的键，输入日志用。全拼为空串（老日志里没有这个字段就是全拼），双拼是 `xiaohe` 这类，
    /// 注音是 `zhuyin`，只用形码是形码方案的键（86 五笔是 `wubi`），
    /// **混输是 `<拼音侧>+<形码>`**（`pinyin+wubi` / `xiaohe+wubi`）。
    ///
    /// 日志里必须能分辨这几种：形码那些行的「拼音」列其实是编码，回放要照着它装配引擎，
    /// 混输的行两边都要装配。形码键单独出现是「只用形码」，不是「全拼 + 形码」。
    pub(super) fn scheme_key(&self) -> String {
        let phonetic = if self.zhuyin {
            "zhuyin".to_owned()
        } else {
            self.shuangpin
                .as_deref()
                .map_or_else(String::new, |layout| layout.key().to_owned())
        };
        let Some(code) = &self.code else {
            return phonetic;
        };
        if !self.phonetic {
            return code.key.clone();
        }
        let base = if phonetic.is_empty() {
            "pinyin"
        } else {
            &phonetic
        };
        format!("{base}+{}", code.key)
    }

    /// 组句里要删东西了：第一次删之前把缓冲区留个快照，上屏时对比最终键串，不同就是一次重打（`retype`）。
    fn note_edit(&mut self) {
        self.chain.clear_code_words();
        self.typing.edit(Instant::now());
        if self.retype_snapshot.is_none() && !self.composition.is_empty() {
            self.retype_snapshot = Some(self.composition.text().to_owned());
        }
    }

    /// 壳告知：不在组句时按了退格，删的是应用里刚上屏的文字。从最近一次上屏往前数，一次上屏的字删光了就是「可能选错了」的信号：
    /// 接着重打那段拼音选了别的词，那次记的学习就退回去（见 `apply_retraction`）。
    /// 删得比记着的几次上屏加起来还多说明在改别处，全忘掉。
    pub fn note_backspace(&mut self) {
        self.chain.clear_code_words();
        let Some(commit) = self
            .recent_commits
            .iter_mut()
            .rev()
            .find(|c| !c.is_erased())
        else {
            self.recent_commits.clear();
            self.chain.reset();
            return;
        };
        commit.erased += 1;
        if commit.is_erased() {
            // 刚上屏的词没了，它不再是下一个词的上文
            self.chain.reset();
        }
    }

    /// 记一次上屏到最近上屏列表，超出条数丢最早的。
    pub(super) fn remember_commit(&mut self, commit: LastCommit) {
        if commit.chars == 0 {
            return;
        }
        if self.recent_commits.len() >= RECENT_COMMITS {
            self.recent_commits.remove(0);
        }
        self.recent_commits.push(commit);
    }

    pub fn composition(&self) -> &Composition {
        &self.composition
    }

    /// 单字模式开关（#848）：组句中候选只留单字，再切一次恢复；只管这一段组句，上屏完或清空就回到正常候选。
    /// 没在组句时不起作用，返回 `false`，壳把按键交还应用。切完要重新 [`Self::query`]。
    pub fn toggle_single_chars(&mut self) -> bool {
        self.composition.toggle_single_chars()
    }

    pub fn push(&mut self, c: char) {
        // 打了新键：退回成数字的音节不再偏向用户之前选的写法
        self.nine_key_unpinned = None;
        if self.composition.is_empty() {
            // 新一段组句：从这一键起算耗时、翻页与重打
            self.composition_started = Some(Instant::now());
            *self.generated_forms.borrow_mut() = None;
            self.page_turns = 0;
            self.retype_snapshot = None;
            self.typing.restart();
            // 新一段组句：「上一记退格把组句删空」属于上一段，到此作废（issue #932）。
            // 不清的话，删空 → 打字 → 按住退格的自动重复会被当成「删空后的重复」全吞掉。
            self.backspace_emptied = false;
            // 翻译框里选着字时开始打拼音：同记事本一样先删掉选中的字，拼音画在原处
            self.remove_panel_selection();
        }
        self.typing.key(Instant::now());
        // 进缓冲区的字符也更新「上一个字符是不是数字」：直通了 `3` 再接着打拼音，
        // 后面的 `.` 不该仍按小数点保持半角（组句中标点会先把候选上屏，见壳的 apply_printable）
        self.punctuation.note_passthrough(c);
        // 中文模式下 Shift+字母（配置 `shift_letter = "compose"` 时才收）：按小写进缓冲区参与匹配
        // （`Cpan` 与 `cpan` 一样出 C盘），原样上屏（回车 / 无候选）时再还原大写。
        // 缺省关：壳把大写字母直接交给应用，根本进不到这里；英文模式与英文直输段（`no-Way`）始终保留原样。
        // 十四键的码是大写字母，原样进缓冲区
        if self.shift_letter_compose
            && !self.nine_key
            && c.is_ascii_uppercase()
            && !self.english_mode
            && !self.raw_mode()
        {
            self.composition.push_shifted(c);
        } else {
            self.composition.push(c);
        }
    }

    /// 退格。辅码态里删的是码段：删掉最后一个码字母；删空时按「码删空后留在辅码态」开关分岔——
    /// 开（缺省）停在辅码态（`;` 仍在、无码词也回来），关则回拼音态。码段本来就空（刚触发，或删空停住）
    /// 时按退格 = 退出辅码态、拼音一个字符都不动。每次退格候选都当场重筛。
    /// 前面有选好还没上屏的词时，退格先撤回最后一次选择（那段拼音接回来），都撤完了才删字母。
    ///
    /// `repeat` 是这一记按键**是不是按住不放的自动重复**：各平台的按键事件本身都能分出来
    /// （Windows 是 `lParam` 的 bit 30、macOS 是 `NSEvent.isARepeat`、安卓是 `KeyEvent.repeatCount`），
    /// 拿它判断就不会误伤手动连按 —— 手一下一下点，隔多近都照删。
    ///
    /// 返回三态而不是 `bool`：把组句删空的那一下之后，自动重复由 [`Backspace::Held`] 拦在输入法里，
    /// 别让它接着删掉应用里已经上屏的字（见 issue #932）。
    pub fn backspace(&mut self, repeat: bool) -> Backspace {
        // 上一记刚把组句删空，这一记又是自动重复：继续吞，手不松就一直吞
        if repeat && self.backspace_emptied {
            return Backspace::Held;
        }
        // 手动按的一记（或者重复已经断了）：保护到此为止，重新开始算
        self.backspace_emptied = false;
        let removed = self.backspace_inner();
        if removed && self.composition.is_empty() {
            self.backspace_emptied = true;
        }
        if removed {
            Backspace::Deleted
        } else {
            Backspace::Released
        }
    }

    /// 退格真正删东西的那部分，与长按保护无关。
    fn backspace_inner(&mut self) -> bool {
        // 码段只在光标停在拼音段末尾时才轮得到删：光标挪到中间以后，退格该删光标前那个字母
        // （码段原样留着，候选按改过的拼音重算），一直删到光标前没有字母才回头删码段。
        let at_end = self.composition.cursor() >= self.composition.text().len();
        if at_end && let Some(code) = self.aux_code.take() {
            if code.len() > 1 {
                self.aux_code = Some(code[..code.len() - 1].to_owned());
            } else if code.len() == 1 && self.aux_keep_empty {
                self.aux_code = Some(String::new());
            }
            return true;
        }
        // 选过词的时候（`你hao` 在界面上是「已选的词 + 剩下的拼音」）按光标位置分派：
        // 两头（贴着已选词、或停在剩余拼音末尾）撤选词 —— `你hao|` → `nihao|`、`你|hao` → `ni|hao`；
        // 中间删光标前那个字母、选过的词留着 —— `你h|ao` → `你|ao`。
        if self.cursor_at_pinyin_edge() && self.undo_selection() {
            return true;
        }
        self.note_edit();
        // 九宫格：末尾是拼音列选定的音节就整个退回成数字，先撤选择、再删键
        if self.unpin_nine_key() {
            return true;
        }
        let before = self.nine_key.then(|| self.composition.text().to_owned());
        let removed = self.composition.backspace();
        if removed {
            if let Some(before) = before {
                self.follow_nine_key_deletion(&before);
            }
            self.drop_pin_separator();
            // 组句里删了字母：这段拼音被编辑过，整段合成词到此为止（issue #1024）
            self.chain.note_edit();
        }
        removed
    }

    /// 光标是不是贴在拼音段两头（开头或末尾）。退格在这两处撤选词、中间才删字母。
    fn cursor_at_pinyin_edge(&self) -> bool {
        self.composition.cursor() == 0 || self.composition.cursor() >= self.composition.text().len()
    }

    pub fn clear(&mut self) {
        self.retract_held_learning();
        self.composition.clear();
        self.held.clear();
        self.take_panel();
        self.aux_code = None;
        self.chain.leave_buffer();
        // 壳给的光标前文只对这段组句有效，下一段第一键再读
        self.rescoring_before = None;
        self.retype_snapshot = None;
        self.composition_started = None;
        self.typing.restart();
        self.page_turns = 0;
        self.traditional.forget();
        // 组句结束了：「刚删空」属于刚才那段，下一记退格删的是应用里的字（issue #932）
        self.backspace_emptied = false;
    }

    /// 这段拼音有没有在组句里被改过（退格删字母、删音节、删到光标后）。
    /// 测试与诊断用；`finish_buffer` 按它决定整段还合不合成。
    pub fn chain_edited(&self) -> bool {
        self.chain.edited()
    }

    pub fn delete_forward(&mut self) -> bool {
        self.note_edit();
        let removed = self.composition.delete_forward();
        if removed {
            self.chain.note_edit();
        }
        removed
    }

    /// 删掉光标前的一个音节（壳里 ⌥⌫）：全拼按最优切分的最后一个音节连同它后面的 `'`，切不动的尾巴整个删；
    /// 双拼两键一音节，落单的一键单删；英文直输段 / 表达式 / 问字里删最后一段字母或数字，标点一次删一个。
    /// 光标在开头时返回 `false`。
    pub fn delete_syllable_backward(&mut self) -> bool {
        self.note_edit();
        let cursor = self.composition.cursor();
        let before = &self.composition.text()[..cursor];
        let plain =
            self.raw_mode() || self.expression_mode() || self.question_mode() || self.zhuyin;
        let len = unit_len_before(before, self.shuangpin.is_some(), plain);
        let removed = self.composition.delete_before_cursor(len);
        if removed {
            self.chain.note_edit();
        }
        removed
    }

    /// 光标向左跳过一个音节，遇 `'` 连它一起跳过。光标在开头时返回 `false`。
    pub fn move_cursor_syllable_left(&mut self) -> bool {
        let cursor = self.composition.cursor();
        let before = &self.composition.text()[..cursor];
        let plain =
            self.raw_mode() || self.expression_mode() || self.question_mode() || self.zhuyin;
        let len = unit_len_before(before, self.shuangpin.is_some(), plain);
        len > 0 && (0..len).all(|_| self.composition.move_left())
    }

    /// 光标向右跳过一个音节，遇 `'` 连它一起跳过。光标在末尾时返回 `false`。
    pub fn move_cursor_syllable_right(&mut self) -> bool {
        let cursor = self.composition.cursor();
        let after = &self.composition.text()[cursor..];
        let plain =
            self.raw_mode() || self.expression_mode() || self.question_mode() || self.zhuyin;
        let len = unit_len_after(after, self.shuangpin.is_some(), plain);
        len > 0 && (0..len).all(|_| self.composition.move_right())
    }

    /// 光标跳到首字母为 `letter` 的音节前（`Ctrl + 字母` / macOS `⌃ + 字母`）。
    ///
    /// 有多个同首字母音节时按光标位置往后循环（到末尾折回第一个）；
    /// 当前拼音里没有该字母开头的音节，或不在拼音组句（英文、直输段、表达式、问字、注音、纯形码、九宫格）时返回 `false`，
    /// 光标不动、壳把组合键交还应用。
    pub fn move_cursor_to_syllable(&mut self, letter: char) -> bool {
        if !letter.is_ascii_alphabetic() || !self.can_syllable_jump() {
            return false;
        }
        let target = letter.to_ascii_lowercase();
        let matches = self.syllable_positions_for(target);
        if matches.is_empty() {
            return false;
        }
        let cursor = self.composition.cursor();
        let next = matches
            .iter()
            .copied()
            .find(|&pos| pos > cursor)
            .unwrap_or(matches[0]);
        self.composition.move_to(next);
        true
    }

    /// 当前组句中所有能被 [`Self::move_cursor_to_syllable`] 命中的首字母位图（bit 0 = `'a'` .. bit 25 = `'z'`）。
    ///
    /// 不在可跳转的拼音组句状态时返回 `0`。Windows 壳据此只在组句中把真正会命中的 `Ctrl + 字母`
    /// 动态登记为 TSF 保留键，避免 Electron 等应用在普通 `OnTestKeyDown` 阶段抢走 `Ctrl + Z` 等快捷键。
    pub fn syllable_jump_mask(&self) -> u32 {
        if !self.can_syllable_jump() {
            return 0;
        }
        let mut mask = 0u32;
        let mut mark = |text: &str| {
            if let Some(&byte) = text.as_bytes().first()
                && byte.is_ascii_lowercase()
            {
                mask |= 1u32 << (byte - b'a');
            }
        };
        let text = self.composition.text();
        if let Some(layout) = &self.shuangpin {
            let decoded = layout.decode_fuzzy(text, &self.fuzzy);
            let mut offset = 0;
            for unit in decoded.units() {
                if !unit.is_separator() {
                    mark(&unit.pinyin);
                    mark(&unit.keys);
                }
                offset += unit.keys.len();
            }
            let tail_start = offset + text[offset..].bytes().take_while(|&b| b == b'\'').count();
            if tail_start < text.len() {
                mark(&text[tail_start..]);
            }
            return mask;
        }
        match segment_longest_prefix(text) {
            Ok((segmentations, _)) => {
                let mut pos = 0;
                if let Some(best) = segmentations.first() {
                    for syllable in &best.syllables {
                        while text.as_bytes().get(pos) == Some(&b'\'') {
                            pos += 1;
                        }
                        if text[pos..].starts_with(&syllable.text) {
                            mark(&syllable.text);
                            pos += syllable.text.len();
                        }
                    }
                }
                while text.as_bytes().get(pos) == Some(&b'\'') {
                    pos += 1;
                }
                if pos < text.len() {
                    mark(&text[pos..]);
                }
            }
            Err(_) => {
                for part in text.split('\'') {
                    mark(part);
                }
            }
        }
        mask
    }

    fn can_syllable_jump(&self) -> bool {
        !(self.composition.is_empty()
            || self.english_mode
            || self.raw_mode()
            || self.expression_mode()
            || self.question_mode()
            || self.zhuyin
            || !self.phonetic
            || self.nine_key)
    }

    /// 缓冲区里所有以 `target`（小写 ASCII 字母）开头的音节起始字节位置，按出现先后排。
    fn syllable_positions_for(&self, target: char) -> Vec<usize> {
        let text = self.composition.text();
        if let Some(layout) = &self.shuangpin {
            let decoded = layout.decode_fuzzy(text, &self.fuzzy);
            let mut offset = 0;
            let mut by_pinyin = Vec::new();
            let mut by_key = Vec::new();
            for unit in decoded.units() {
                if unit.is_separator() {
                    offset += unit.keys.len();
                    continue;
                }
                if unit.pinyin.starts_with(target) {
                    by_pinyin.push(offset);
                }
                if unit.keys.starts_with(target) {
                    by_key.push(offset);
                }
                offset += unit.keys.len();
            }
            // 解不动的尾巴按首字母兜底（如末尾敲错的音节）
            let tail_start = offset + text[offset..].bytes().take_while(|&b| b == b'\'').count();
            if tail_start < text.len() && text[tail_start..].starts_with(target) {
                by_pinyin.push(tail_start);
                by_key.push(tail_start);
            }
            let (primary, fallback) = if self.shuangpin_raw_preedit {
                (by_key, by_pinyin)
            } else {
                (by_pinyin, by_key)
            };
            return if primary.is_empty() {
                fallback
            } else {
                primary
            };
        }
        let mut positions = Vec::new();
        match segment_longest_prefix(text) {
            Ok((segmentations, _)) => {
                let mut pos = 0;
                if let Some(best) = segmentations.first() {
                    for syllable in &best.syllables {
                        while text.as_bytes().get(pos) == Some(&b'\'') {
                            pos += 1;
                        }
                        if text[pos..].starts_with(&syllable.text) {
                            if syllable.text.starts_with(target) {
                                positions.push(pos);
                            }
                            pos += syllable.text.len();
                        }
                    }
                }
                while text.as_bytes().get(pos) == Some(&b'\'') {
                    pos += 1;
                }
                if pos < text.len() && text[pos..].starts_with(target) {
                    positions.push(pos);
                }
            }
            Err(_) => {
                let mut pos = 0;
                for part in text.split('\'') {
                    if !part.is_empty() && part.starts_with(target) {
                        positions.push(pos);
                    }
                    pos += part.len() + 1;
                }
            }
        }
        positions
    }

    /// 删掉光标前的全部拼音（壳里 ⌘⌫），光标后的留着。光标在开头时返回 `false`。
    pub fn delete_to_start(&mut self) -> bool {
        self.note_edit();
        let cursor = self.composition.cursor();
        self.composition.delete_before_cursor(cursor)
    }

    pub fn move_cursor_left(&mut self) -> bool {
        self.composition.move_left()
    }

    pub fn move_cursor_right(&mut self) -> bool {
        self.composition.move_right()
    }

    pub fn move_cursor_home(&mut self) {
        self.composition.move_home();
    }

    pub fn move_cursor_end(&mut self) {
        self.composition.move_end();
    }

    /// 是否处在表达式模式（缓冲区以表达式键、缺省 `v` 开头）。此时壳应把数字和运算符也交给 [`Self::push`]，而不是当选词键。
    pub fn expression_mode(&self) -> bool {
        !self.has_custom_phrase()
            && self
                .modes()
                .is_expression(self.composition.text(), self.zhuyin)
    }

    /// `vbit:` 这类子模式只在全拼下认。
    ///
    /// 双拼的 `;` 是 ing 键、注音里字母是另一个键位、形码里字母都是字根 —— 那些方案把带
    /// 冒号的串当子模式解析，会把正常输入吃掉。
    pub(in crate::engine) fn expression_sub_modes(&self) -> bool {
        self.shuangpin.is_none() && !self.zhuyin && self.code.is_none()
    }
    /// 表达式模式下这个字符进算式（数字与运算符），壳据此决定交给 [`Self::push`] 还是当选词键。
    /// `vuuid`、`vts` 不是算式：数字留给选词；但分号要收，`vts;2026-11-05` 得能接着敲参数。
    pub fn expression_input(&self, c: char) -> bool {
        if !self.expression_mode() {
            return false;
        }
        // 子模式（`vbit:`、`vts;`）的按键规则全在 `shortcut::modes` 里统一登记，
        // 这里只问「这个名字收不收这个键」：`None` 表示不是子模式，往下走算式判断。
        if self.expression_sub_modes() {
            let body = &self.composition.text()[self.modes().expression.len_utf8()..];
            if let Some(accepts) = crate::shortcut::modes::accepts_key(body, c) {
                return accepts;
            }
        }
        shortcut::is_expression_char(c)
    }
    /// 英文直输段：缓冲区里有拼音以外的字符（`no-way`），整段原样上屏、不解析拼音。
    /// 表达式模式与问字模式优先于它。
    pub fn raw_mode(&self) -> bool {
        is_raw(
            self.composition.text(),
            self.modes(),
            self.shuangpin.as_deref(),
            self.zhuyin,
            &self.fuzzy,
            self.direct_aux_active().then_some(self.aux_gather_key),
        )
    }

    /// 是否处在问字模式（缓冲区以问字键、缺省 `u`，或 `?` 开头）：拼音问题由云端答，十六进制码点本地答。
    pub fn question_mode(&self) -> bool {
        !self.has_custom_phrase()
            && self
                .modes()
                .is_question(self.composition.text(), self.zhuyin)
    }

    /// 问字模式下正在敲的还可能是 Unicode 码点（前缀后为空，或到目前为止全是十六进制 / 开头 `+`）：
    /// 此时壳应把数字交给 [`Self::push`] 而不是当选词键。全是字母又拆得出字（`udada`）时数字留给选字。
    pub fn unicode_entry(&self) -> bool {
        let text = self.composition.text();
        if !self.modes().is_question(text, self.zhuyin) {
            return false;
        }
        let body = self.modes().question_body(text, self.zhuyin);
        shortcut::could_be_unicode(body)
            && !(body.bytes().all(|b| b.is_ascii_alphabetic()) && crate::chaizi::has_match(body))
    }

    /// 缓冲区里只有一个 `?`：还没决定是问字还是标点。壳在确认标点时调用 [`Self::restore_bare_question`]。
    pub fn bare_question(&self) -> bool {
        self.composition.text() == QUESTION_PREFIX.to_string()
    }

    /// 确认单独的问号并清空缓冲区；中文遵循标点设置，英文原样输出。
    /// 不是单独的问号时返回 `None`，不改变组句；壳负责取消联想界面并插入返回的文本。
    pub fn restore_bare_question(&mut self, english: bool) -> Option<String> {
        if !self.bare_question() {
            return None;
        }
        self.clear();
        if !english && let Some(mark) = self.punctuate(QUESTION_PREFIX) {
            return Some(mark.to_owned());
        }
        self.note_passthrough(QUESTION_PREFIX);
        Some(QUESTION_PREFIX.to_string())
    }

    /// 用一段完整拼音替换当前缓冲区，供 CLI 和测试一次性喂入。
    pub fn set_input(&mut self, input: &str) {
        self.composition.clear();
        self.held.clear();
        for c in input.chars() {
            self.push(c);
        }
    }

    /// 放弃当前拼音，原样返回给壳（通常是用户按回车要上屏字母本身）。
    pub fn take_raw(&mut self) -> String {
        // 回车原样上屏拼音段：码段（没上屏的码）到此结束
        self.aux_code = None;
        // 纠错生效时用户仍按了回车：这个串就是要原样打的，记下来以后不再纠它
        let scope = self.composition.scope().to_owned();
        if !self.english_mode && self.active_correction(&scope).is_some() {
            self.learner.record_raw(&scope);
            // 缓存里还是「要纠」，清掉让下次重算
            *self.correction_cache.borrow_mut() = None;
        }
        let raw = if self.nine_key && !self.english_mode {
            self.nine_key_raw()
        } else {
            self.raw_preedit().text
        };
        let held = self.take_held();
        if raw.is_empty() {
            // 壳在回车 / 失焦时不管有没有在组句都会来一趟：空的不记日志、不计统计
            self.clear();
            self.chain.reset();
            return held;
        }
        self.log_commit(&raw, &raw, InputSource::Raw);
        // 原样上屏的是个英文词（`gist`）：记进个人英文词表，下次直接出候选。
        // 双拼下全部键都能解成完整音节的（`nihc`）不是英文，是用户要原样打出双拼键。
        // 整段能读成「拼音头 + 英文尾」的（`woxiangxuexirust`）不学：那是我们没给对候选、用户放弃了，
        // 把整串学成英文词会反过来堵掉混输那条路
        let english_word = looks_like_english_word(&raw, self.english_mode)
            && (self.english_mode || self.decode(&raw).is_none_or(|d| !d.is_complete()))
            && (self.english_mode || self.split_english_tail(&raw).is_none());
        if english_word {
            self.learner.learn_english(&raw);
        }
        self.meter_commit(&raw, InputSource::Raw, english_word);
        // 补的空格要在组句清空前判（还没上屏过时靠组句开始时的应用前文），并先于这次上屏记下
        let lead = self.auto_space_before(&raw);
        self.composition.clear();
        self.traditional.forget();
        self.remember_commit(LastCommit::plain(&raw));
        self.punctuation.note_committed(&raw);
        self.note_text(&raw);
        self.chain.reset();
        if lead {
            format!("{held} {raw}")
        } else {
            held + &raw
        }
    }
}

/// 光标后的第一个「单位」占几个字节：先跳过紧跟的 `'`，再算一个音节；规则同 [`unit_len_before`]。
pub(super) fn unit_len_after(after: &str, shuangpin: bool, plain: bool) -> usize {
    let trimmed = after.trim_start_matches('\'');
    let separators = after.len() - trimmed.len();
    let Some(first) = trimmed.chars().next() else {
        return separators;
    };
    if plain || !first.is_ascii_lowercase() {
        let run = if first.is_ascii_alphanumeric() {
            trimmed
                .chars()
                .take_while(char::is_ascii_alphanumeric)
                .map(char::len_utf8)
                .sum()
        } else {
            first.len_utf8()
        };
        return separators + run;
    }
    if shuangpin {
        let run = trimmed
            .chars()
            .take_while(|c| c.is_ascii_lowercase() || *c == ';')
            .count();
        return separators + run.min(2);
    }
    let syllable = match segment_longest_prefix(trimmed) {
        Ok((segmentations, _)) => segmentations
            .first()
            .and_then(|s| s.syllables.first())
            .map_or(1, |s| s.text.len()),
        Err(_) => 1,
    };
    separators + syllable
}

/// 光标前的最后一个「单位」占几个字节：拼音里是一个音节（连同它后面的 `'`），见 [`Engine::delete_syllable_backward`]。
fn unit_len_before(before: &str, shuangpin: bool, plain: bool) -> usize {
    let trimmed = before.trim_end_matches('\'');
    let separators = before.len() - trimmed.len();
    let Some(last) = trimmed.chars().last() else {
        return separators;
    };
    // 直输段 / 表达式 / 问字，或末尾不是字母：字母数字连成一段删，其他字符一次一个
    if plain || !last.is_ascii_lowercase() {
        let run = if last.is_ascii_alphanumeric() {
            trimmed
                .chars()
                .rev()
                .take_while(char::is_ascii_alphanumeric)
                .map(char::len_utf8)
                .sum()
        } else {
            last.len_utf8()
        };
        return separators + run;
    }
    if shuangpin {
        // 两键一音节：连着的键数是奇数说明末尾落单一键
        let run = trimmed
            .chars()
            .rev()
            .take_while(|c| c.is_ascii_lowercase() || *c == ';')
            .count();
        return separators + if run % 2 == 1 { 1 } else { 2 };
    }
    let syllable = match segment_longest_prefix(trimmed) {
        Ok((_, tail)) if !tail.is_empty() => tail.len(),
        Ok((segmentations, _)) => segmentations
            .first()
            .and_then(|s| s.syllables.last())
            .map_or(1, |s| s.text.len()),
        Err(_) => 1,
    };
    separators + syllable
}
