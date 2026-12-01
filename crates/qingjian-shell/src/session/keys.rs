//! 打字：按键、选词、删词、回车、空格与补全。

use super::Session;
use crate::frame::{Frame, FrameCandidate};

/// 清空之后候选条上那一项的字。
const UNDO_LABEL: &str = "撤销";

impl Session {
    /// 不在组句时按光标前的文字给补全（「用户名@」之后的邮箱后缀、刚打完的算式的结果），放进帧的候选；组句中不动。
    pub fn complete(&mut self, before_cursor: &str) -> Frame {
        if !self.engine.composition().is_empty()
            || self.kana.as_ref().is_some_and(|kana| !kana.is_empty())
        {
            return self.refresh(String::new());
        }
        // 刚上屏的名字还在光标前：接着给它的电话、邮箱；刚上屏的词还在光标前：接着给联想词；
        // 刚清空、光标前还是空的：留着「撤销」（`refresh` 会清掉，先拿出来）
        let after_contact = self.after_contact.take();
        let after_commit = self.after_commit.take();
        let cleared = self.cleared.take();
        let mut frame = self.refresh(String::new());
        if let Some(text) = cleared.filter(|_| before_cursor.is_empty()) {
            self.offer_undo(text, &mut frame);
        }
        if let Some(name) = after_contact.filter(|name| before_cursor.ends_with(name.as_str())) {
            self.offer_contact(&name, &mut frame);
        }
        if let Some(text) = after_commit.filter(|text| before_cursor.ends_with(text.as_str())) {
            self.offer_follow_ups(&text, &mut frame);
        }
        let mut labels = Vec::new();
        for completion in qingjian_core::email_completions(before_cursor) {
            labels.push(completion.domain.to_owned());
            self.completions.push((0, completion.insert));
        }
        for completion in qingjian_core::calculation_completions(before_cursor) {
            labels.push(completion.label);
            self.completions
                .push((completion.replace, completion.insert));
        }
        frame
            .candidates
            .extend(labels.iter().map(|label| FrameCandidate::plain(label)));
        frame
    }

    pub fn push(&mut self, c: char) -> Frame {
        if let Some(kana) = &mut self.kana {
            kana.push(c);
            return self.refresh(String::new());
        }
        self.engine.push(c);
        self.refresh(String::new())
    }

    /// `repeat` 是这一记是不是长按重发的：组句删空之后，重发的那几记要停在输入法里
    /// （issue #932），手一下一下点的照删。
    pub fn backspace(&mut self, repeat: bool) -> Frame {
        if let Some(kana) = &mut self.kana {
            kana.backspace();
            return self.refresh(String::new());
        }
        // 点拼音行把光标放到了开头：屏幕键盘没有方向键挪回去，退格接着从末尾删，不卡住
        if self.engine.composition().cursor() == 0 {
            self.engine.move_cursor_end();
        }
        self.engine.backspace(repeat);
        self.refresh(String::new())
    }

    /// 点了拼音行第 `index` 个字之后（#881）：光标挪过去重查；对不上的写法（双拼外的解码、纠错、辅码）不动。
    pub fn move_caret(&mut self, index: usize) -> Frame {
        if self.kana.is_none()
            && let Ok(query) = self.engine.query()
            && self.engine.move_cursor_to_marked(&query, index)
        {
            return self.refresh(String::new());
        }
        self.frame(String::new())
    }

    /// 选中上一帧的第 `index` 个候选；手写候选（空闲态放着的那批）优先，拼音没吃完就接着组句。
    pub fn select(&mut self, index: usize) -> Frame {
        if !self.handwrite_candidates.is_empty() {
            return self.select_handwrite(index);
        }
        if !self.completions.is_empty() {
            let (replace, commit) = self.completions.get(index).cloned().unwrap_or_default();
            if self.follow_up_at.is_some_and(|at| index >= at) {
                return self.select_follow_up(&commit);
            }
            let mut frame = self.refresh(commit);
            frame.replace = replace;
            return frame;
        }
        if let Some(kana) = &mut self.kana {
            let commit = kana.candidates().get(index).cloned().unwrap_or_default();
            if !commit.is_empty() {
                kana.clear();
            }
            return self.refresh(commit);
        }
        if let Some(commit) = self.select_sentence(index) {
            return self.refresh(commit);
        }
        let Some(candidate) = self.candidates.items.get(index).cloned() else {
            return self.refresh(String::new());
        };
        let commit = self.engine.commit(&candidate);
        let mut frame = self.refresh(commit.clone());
        if self.engine.is_contact(&candidate.text) {
            self.offer_contact(&candidate.text, &mut frame);
        } else {
            self.offer_follow_ups(&commit, &mut frame);
        }
        frame
    }

    /// 上屏第 `index` 个候选的第 `sense` 条译文；学习与拼音消耗同选了这个候选。没有那条译文就不动。
    pub fn select_translation(&mut self, index: usize, sense: usize) -> Frame {
        let commit = self
            .candidates
            .items
            .get(index)
            .and_then(|candidate| self.engine.commit_translation(candidate, sense))
            .unwrap_or_default();
        self.refresh(commit)
    }

    /// 删掉第 `index` 个候选：用户词整删，词库词清学习记录；结果写进帧的 `notice`。
    pub fn forget(&mut self, index: usize) -> Frame {
        let Some(candidate) = self.candidates.items.get(index).cloned() else {
            return self.refresh(String::new());
        };
        let forgotten = self.engine.forget(&candidate);
        let text = &candidate.text;
        let notice = if forgotten.user_word {
            format!("已删除用户词「{text}」")
        } else if forgotten.learning {
            format!("已忘掉对「{text}」的学习记录")
        } else {
            format!("「{text}」是词库里的词，没什么可删")
        };
        let mut frame = self.refresh(String::new());
        frame.notice = notice;
        frame
    }

    /// 回车：敲的字母原样上屏；日语上屏转好的平假名（与日文输入法回车确定一致）。
    pub fn commit_raw(&mut self) -> Frame {
        if let Some(kana) = &mut self.kana {
            let hiragana = kana.hiragana();
            kana.clear();
            return self.refresh(hiragana);
        }
        let raw = self.engine.take_raw();
        self.refresh(raw)
    }

    /// 展开面板的「全部 / 单字」：切换单字模式（#848），只管这一段组句；没在组句时不变。
    pub fn toggle_single_chars(&mut self) -> Frame {
        self.engine.toggle_single_chars();
        self.refresh(String::new())
    }

    /// 清空组句（九宫格的「重输」）。
    pub fn clear(&mut self) -> Frame {
        if let Some(kana) = &mut self.kana {
            kana.clear();
        }
        self.engine.clear();
        self.refresh(String::new())
    }

    /// 组句中按空格：注音的音节还缺声调时空格是一声、进缓冲区（与桌面端一致），否则选第一个候选；
    /// 切不出候选就原样上屏。第一个候选没吃完拼音时选的词留在组句里（见 [`qingjian_core::Engine::take_held`]），接着选后面的。
    pub fn space(&mut self) -> Frame {
        if self.engine.zhuyin_needs_tone() {
            return self.push(' ');
        }
        let selectable = match &self.kana {
            Some(kana) => !kana.candidates().is_empty(),
            // 手写候选也算可选：空格顶首选（设计文档 harmony-handwriting.md 功能行）
            None => !self.candidates.items.is_empty() || !self.handwrite_candidates.is_empty(),
        };
        if selectable {
            self.select(0)
        } else {
            self.commit_raw()
        }
    }

    /// 删除键上划清掉了光标前的 `text`（壳已经删了）：候选条放一个「撤销」，点了原样放回；光标前又有字就收起。
    /// 组句中的上划只清拼音，壳调 [`Self::clear`]，不经这里。
    pub fn cleared(&mut self, text: &str) -> Frame {
        let mut frame = self.refresh(String::new());
        if !text.is_empty() {
            self.offer_undo(text.to_owned(), &mut frame);
        }
        frame
    }

    /// 候选条上放着上屏名字后的电话邮箱、或清空后的「撤销」：删除键、重输键先只收起它们，不动输入框里的字。
    /// 联想词不算 offer：上屏词后第一下退格照常删词（同安卓），联想帧被退格的新帧顶掉。
    pub fn has_offer(&self) -> bool {
        self.after_contact.is_some() || self.cleared.is_some()
    }

    /// 候选条上放着上屏后的联想词：壳的退格对它要删词并收起候选条（电话邮箱 / 撤销只收起）。
    pub fn has_follow_ups(&self) -> bool {
        self.follow_up_at.is_some()
    }

    fn offer_undo(&mut self, text: String, frame: &mut Frame) {
        frame.candidates.push(FrameCandidate::plain(UNDO_LABEL));
        self.completions.push((0, text.clone()));
        self.cleared = Some(text);
    }

    /// 九宫格拼音列里点了一个写法。
    pub fn pin(&mut self, alternative: &str) -> Frame {
        self.engine.pin_nine_key(alternative);
        self.refresh(String::new())
    }
}

#[cfg(test)]
mod nine_bubble_tests {
    use std::path::PathBuf;

    use qingjian_core::dictionary::Dictionary;
    use qingjian_core::Engine;

    use super::Session;

    fn session() -> Session {
        let dictionary = Dictionary::parse("你好\tni hao\t5000\n你\tni\t9000\n好\thao\t8000\n").unwrap();
        let engine = Engine::new(dictionary);
        Session::new(engine, PathBuf::new(), PathBuf::new(), PathBuf::new())
    }

    /// 九宫格：数字进组句、气泡选的字母接在后面，退格一次删一个（鸿蒙 #删不掉 复现）
    #[test]
    fn nine_key_letter_then_backspace() {
        let mut session = session();
        session.set_nine_key(true);
        session.push('9');
        session.push('4');
        let frame = session.push('g');
        assert_eq!(frame.preedit, "yi'g", "字母接在九键拼音后（起一个新段）");
        let frame = session.backspace(false);
        assert_eq!(frame.preedit, "yi", "第一次退格删掉气泡选的字母");
        let frame = session.backspace(false);
        assert!(!frame.preedit.is_empty(), "第二次退格还在组句里");
        let frame = session.backspace(false);
        assert!(frame.preedit.is_empty(), "第三次退格组句删空");
    }

    /// 九宫格：长按气泡选的小写字母直接 push 进组句，第一下退格就删掉它。
    /// 不能当成拼音列钉选先退回数字（鸿蒙「点删除第一下无效」）。
    #[test]
    fn nine_key_bubbled_letter_backspace_deletes_first() {
        let mut session = session();
        session.set_nine_key(true);
        let frame = session.push('g');
        assert_eq!(frame.preedit, "g", "字母进组句");
        let frame = session.backspace(false);
        assert!(frame.preedit.is_empty(), "气泡选的字母第一下退格就删掉");
    }

    /// 九宫格：拼音列钉选的字母段仍保留「先退回数字重选、再退格才删键」，
    /// 不受气泡选字母修复的影响（来源不同，缓冲区文本长得一样）。
    #[test]
    fn nine_key_pinned_syllable_still_unpins_first() {
        let mut session = session();
        session.set_nine_key(true);
        session.push('6');
        session.push('4');
        let frame = session.pin("ni");
        assert_eq!(frame.preedit, "ni", "钉选后拼音行显示 ni");
        let frame = session.backspace(false);
        // 退回成数字后仍按用户选过的 ni 显示，但组句还在（不会像气泡字母那样第一下删空）
        assert!(!frame.preedit.is_empty(), "钉选段先退回数字，可重选");
    }

    /// 九宫格：滑选字母后接着按数字、再退格
    #[test]
    fn nine_key_letter_digit_backspace() {
        let mut session = session();
        session.set_nine_key(true);
        session.push('g');
        let frame = session.push('9');
        let mixed = frame.preedit.clone();
        assert!(!mixed.is_empty());
        let frame = session.backspace(false);
        assert_eq!(frame.preedit, "g", "退格先删数字");
    }
}
