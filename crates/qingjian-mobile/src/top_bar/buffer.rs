//! 顶部浮条（常用语编辑条、快捷翻译条）共用的字符索引文本缓冲。

/// 以 Unicode 标量值（`char`）为光标单位的纯文本编辑缓冲。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextBuffer {
    text: String,
    /// 光标位置（字符下标，`0..=char_count()`）。
    cursor: usize,
}

impl TextBuffer {
    pub fn new(initial: &str) -> Self {
        let cursor = initial.chars().count();
        Self {
            text: initial.to_owned(),
            cursor,
        }
    }

    pub fn as_str(&self) -> &str {
        &self.text
    }

    pub fn is_empty(&self) -> bool {
        self.text.is_empty()
    }

    pub fn char_count(&self) -> usize {
        self.text.chars().count()
    }

    pub fn cursor(&self) -> usize {
        self.cursor.min(self.char_count())
    }

    pub fn set_cursor(&mut self, index: usize) -> bool {
        let clamped = index.min(self.char_count());
        if self.cursor == clamped {
            return false;
        }
        self.cursor = clamped;
        true
    }

    pub fn clear(&mut self) {
        self.text.clear();
        self.cursor = 0;
    }

    /// 把字符下标换算为字节下标。
    fn byte_index(&self, char_idx: usize) -> usize {
        self.text
            .char_indices()
            .nth(char_idx)
            .map_or(self.text.len(), |(b, _)| b)
    }

    /// 在光标处插入文字（最多保留到 `max_chars` 个字符），返回实际插入的字符数。
    pub fn insert(&mut self, s: &str, max_chars: usize) -> usize {
        let current = self.char_count();
        let room = max_chars.saturating_sub(current);
        if room == 0 || s.is_empty() {
            return 0;
        }
        let accepted: String = s.chars().take(room).collect();
        let added = accepted.chars().count();
        if added == 0 {
            return 0;
        }
        let byte = self.byte_index(self.cursor());
        self.text.insert_str(byte, &accepted);
        self.cursor = self.cursor() + added;
        added
    }

    /// 在光标处插入成对符号并把光标往回退 `back` 个字符。
    pub fn insert_pair(&mut self, s: &str, back: usize, max_chars: usize) -> usize {
        let added = self.insert(s, max_chars);
        if added > 0 && back > 0 {
            self.cursor = self.cursor().saturating_sub(back.min(added));
        }
        added
    }

    /// 若光标后正是 `closer` 则跳过它，否则正常插入。
    pub fn skip_closer(&mut self, closer: &str, max_chars: usize) -> bool {
        if closer.is_empty() {
            return false;
        }
        let byte = self.byte_index(self.cursor());
        if self.text[byte..].starts_with(closer) {
            self.cursor += closer.chars().count();
            true
        } else {
            self.insert(closer, max_chars) > 0
        }
    }

    /// 若光标前后正是 `open` 和 `close` 则成对删除，否则退格 1 格。
    pub fn delete_pair(&mut self, open: &str, close: &str) -> bool {
        let cur = self.cursor();
        let byte = self.byte_index(cur);
        if !open.is_empty()
            && !close.is_empty()
            && self.text[..byte].ends_with(open)
            && self.text[byte..].starts_with(close)
        {
            let start = byte - open.len();
            let end = byte + close.len();
            self.text.replace_range(start..end, "");
            self.cursor = cur.saturating_sub(open.chars().count());
            true
        } else {
            !self.delete_backward(1).is_empty()
        }
    }

    /// 删除光标前 `count` 个字符，返回被删除的文本。
    pub fn delete_backward(&mut self, count: usize) -> String {
        let cur = self.cursor();
        if cur == 0 || count == 0 {
            return String::new();
        }
        let new_cur = cur.saturating_sub(count);
        let start = self.byte_index(new_cur);
        let end = self.byte_index(cur);
        let removed = self.text[start..end].to_owned();
        self.text.replace_range(start..end, "");
        self.cursor = new_cur;
        removed
    }

    /// 相对移动光标，返回是否实际移动。
    pub fn move_cursor(&mut self, delta: i32) -> bool {
        let cur = self.cursor() as isize;
        let max = self.char_count() as isize;
        let next = (cur + delta as isize).clamp(0, max) as usize;
        self.set_cursor(next)
    }

    /// 光标移到当前行首。
    pub fn move_line_start(&mut self) -> bool {
        let before = self.text_before_cursor();
        let start = before
            .rfind('\n')
            .map_or(0, |b| before[..=b].chars().count());
        self.set_cursor(start)
    }

    /// 光标移到当前行尾。
    pub fn move_line_end(&mut self) -> bool {
        let cur = self.cursor();
        let byte = self.byte_index(cur);
        let after = &self.text[byte..];
        let extra = after
            .find('\n')
            .map_or_else(|| after.chars().count(), |b| after[..b].chars().count());
        self.set_cursor(cur + extra)
    }

    /// 光标上移一行（保留列偏移）。
    pub fn move_line_up(&mut self) -> bool {
        let before = self.text_before_cursor();
        let Some(cur_nl) = before.rfind('\n') else {
            return self.set_cursor(0);
        };
        let col = before[cur_nl + 1..].chars().count();
        let prev_part = &before[..cur_nl];
        let prev_start_b = prev_part.rfind('\n').map_or(0, |b| b + 1);
        let prev_len = prev_part[prev_start_b..].chars().count();
        let prev_start_c = prev_part[..prev_start_b].chars().count();
        self.set_cursor(prev_start_c + col.min(prev_len))
    }

    /// 光标下移一行（保留列偏移）。
    pub fn move_line_down(&mut self) -> bool {
        let cur = self.cursor();
        let byte = self.byte_index(cur);
        let before = &self.text[..byte];
        let col = before.rfind('\n').map_or_else(
            || before.chars().count(),
            |b| before[b + 1..].chars().count(),
        );
        let after = &self.text[byte..];
        let Some(next_nl) = after.find('\n') else {
            return self.set_cursor(self.char_count());
        };
        let next_start_b = next_nl + 1;
        let rest = &after[next_start_b..];
        let next_len = rest
            .find('\n')
            .map_or_else(|| rest.chars().count(), |b| rest[..b].chars().count());
        let delta_chars = after[..next_start_b].chars().count() + col.min(next_len);
        self.set_cursor(cur + delta_chars)
    }

    /// 返回光标前全部文字。
    pub fn text_before_cursor(&self) -> String {
        let byte = self.byte_index(self.cursor());
        self.text[..byte].to_owned()
    }

    /// 清空光标前全部文字并返回被清掉的内容（供撤销条恢复）。
    pub fn clear_before_cursor(&mut self) -> String {
        let cur = self.cursor();
        if cur == 0 {
            return String::new();
        }
        let byte = self.byte_index(cur);
        let removed = self.text[..byte].to_owned();
        self.text.replace_range(..byte, "");
        self.cursor = 0;
        removed
    }

    /// 把正在组句的 `composing` 临时拼进光标处用于展示，返回 `(展示全文, 展示光标字符下标, 组句字符区间)`。
    pub fn display_with_composing(
        &self,
        composing: &str,
        composing_cursor: usize,
    ) -> (String, usize, Option<(usize, usize)>) {
        let cur = self.cursor();
        if composing.is_empty() {
            return (self.text.clone(), cur, None);
        }
        let byte = self.byte_index(cur);
        let mut out = String::with_capacity(self.text.len() + composing.len());
        out.push_str(&self.text[..byte]);
        out.push_str(composing);
        out.push_str(&self.text[byte..]);
        let comp_chars = composing.chars().count();
        let caret = cur + composing_cursor.min(comp_chars);
        (out, caret, Some((cur, cur + comp_chars)))
    }
}
