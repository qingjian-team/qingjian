//! 常用语 / 剪贴板内联编辑条状态与几何常量（100% 对齐 Android `PhraseEditor.kt`）。

pub(crate) mod draw;
pub(crate) mod touch;
pub(crate) mod wrap;

use crate::top_bar::buffer::TextBuffer;

/// 常用语编辑条逻辑高度（点，与 Android `PhraseEditor.HEIGHT_DP` 同值）。
pub const PHRASE_EDITOR_HEIGHT_PT: f32 = 190.0;

/// 剪贴板条目编辑条逻辑高度（点；无底排输入码/目录行，正文区与常用语等高）。
pub const CLIP_EDITOR_HEIGHT_PT: f32 = 148.0;

/// 顶栏标题行高度（点）。
pub(crate) const TITLE_PT: f32 = 48.0;

/// 常用语底排「输入码 / 目录」高度（点）。
pub(crate) const FIELDS_PT: f32 = 44.0;

/// 正文框内边距（点）。
pub(crate) const TEXT_PADDING_PT: f32 = 14.0;

/// 右下角「＋新建」命中宽度（点）。
pub(crate) const NEW_GROUP_PT: f32 = 80.0;

/// 常用语正文默认字数上限。
pub(crate) const MAX_TEXT_CHARS: usize = 500;

/// 输入码最大长度（仅收小写 ASCII 字母）。
pub(crate) const MAX_CODE_CHARS: usize = 32;

/// 新建分组名最大字符数。
pub(crate) const MAX_GROUP_CHARS: usize = 8;

/// 当前正在编辑的模式（新增/编辑常用语，或编辑剪贴板条目）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EditorTarget {
    Phrase { index: Option<usize> },
    Clip { index: usize },
}

/// 当前获得输入焦点的格位。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EditorField {
    Text,
    Code,
    Group,
}

#[derive(Debug, Clone)]
pub struct PhraseEditorState {
    pub target: EditorTarget,
    pub text: TextBuffer,
    pub code: TextBuffer,
    pub groups: Vec<String>,
    pub group_index: usize,
    pub new_group: TextBuffer,
    pub creating_group: bool,
    pub field: EditorField,
    pub max_text: usize,
    /// 正文垂直滚动偏移（像素）。
    pub text_scroll_px: f32,
    /// 正在正文里按住拖动光标的手指 id。
    pub dragging_pointer: Option<u64>,
    /// 本笔触摸按下时落在顶栏里的手指 id。
    pub active_pointer: Option<u64>,
}

impl PhraseEditorState {
    /// 构造新增/编辑常用语状态。
    pub fn for_phrase(
        index: Option<usize>,
        initial_text: &str,
        initial_group: &str,
        initial_code: &str,
        mut groups: Vec<String>,
    ) -> Self {
        let default_group = qingjian_learning::DEFAULT_GROUP;
        if groups.is_empty() {
            groups.push(default_group.to_owned());
        }
        let target_group = if initial_group.trim().is_empty() {
            default_group
        } else {
            initial_group.trim()
        };
        let group_index = match groups.iter().position(|g| g == target_group) {
            Some(i) => i,
            None => {
                groups.push(target_group.to_owned());
                groups.len() - 1
            }
        };
        let max_text = MAX_TEXT_CHARS.max(initial_text.chars().count());
        Self {
            target: EditorTarget::Phrase { index },
            text: TextBuffer::new(initial_text),
            code: TextBuffer::new(&filter_code_chars(initial_code, MAX_CODE_CHARS)),
            groups,
            group_index,
            new_group: TextBuffer::new(""),
            creating_group: false,
            field: EditorField::Text,
            max_text,
            text_scroll_px: 0.0,
            dragging_pointer: None,
            active_pointer: None,
        }
    }

    /// 构造编辑剪贴板条目状态。
    pub fn for_clip(index: usize, initial_text: &str) -> Self {
        let max_text = MAX_TEXT_CHARS.max(initial_text.chars().count());
        Self {
            target: EditorTarget::Clip { index },
            text: TextBuffer::new(initial_text),
            code: TextBuffer::new(""),
            groups: Vec::new(),
            group_index: 0,
            new_group: TextBuffer::new(""),
            creating_group: false,
            field: EditorField::Text,
            max_text,
            text_scroll_px: 0.0,
            dragging_pointer: None,
            active_pointer: None,
        }
    }

    pub fn is_clip(&self) -> bool {
        matches!(self.target, EditorTarget::Clip { .. })
    }

    pub fn height_pt(&self) -> f32 {
        if self.is_clip() {
            CLIP_EDITOR_HEIGHT_PT
        } else {
            PHRASE_EDITOR_HEIGHT_PT
        }
    }

    pub fn fields_pt(&self) -> f32 {
        if self.is_clip() { 0.0 } else { FIELDS_PT }
    }

    pub fn code_focused(&self) -> bool {
        self.field == EditorField::Code
    }

    pub fn title(&self) -> &'static str {
        match self.target {
            EditorTarget::Clip { .. } => "编辑剪贴板",
            EditorTarget::Phrase { index: None } => "添加常用语",
            EditorTarget::Phrase { index: Some(_) } => "编辑常用语",
        }
    }

    pub fn current_group(&self) -> &str {
        self.groups
            .get(self.group_index)
            .map(String::as_str)
            .unwrap_or(qingjian_learning::DEFAULT_GROUP)
    }

    pub fn chosen_group(&self) -> String {
        if self.creating_group && !self.new_group.as_str().trim().is_empty() {
            self.new_group.as_str().trim().to_owned()
        } else {
            self.current_group().to_owned()
        }
    }

    pub fn active_buffer(&self) -> &TextBuffer {
        match self.field {
            EditorField::Text => &self.text,
            EditorField::Code => &self.code,
            EditorField::Group => &self.new_group,
        }
    }

    pub fn active_buffer_mut(&mut self) -> &mut TextBuffer {
        match self.field {
            EditorField::Text => &mut self.text,
            EditorField::Code => &mut self.code,
            EditorField::Group => &mut self.new_group,
        }
    }

    /// 往当前聚焦格位插入文本（自动按格位过滤与截断）。
    pub fn insert_text(&mut self, text: &str) -> bool {
        match self.field {
            EditorField::Text => self.text.insert(text, self.max_text) > 0,
            EditorField::Code => {
                let room = MAX_CODE_CHARS.saturating_sub(self.code.char_count());
                let filtered = filter_code_chars(text, room);
                self.code.insert(&filtered, MAX_CODE_CHARS) > 0
            }
            EditorField::Group => {
                let cleaned: String = text.chars().filter(|&c| c != '\n' && c != '\r').collect();
                self.new_group.insert(&cleaned, MAX_GROUP_CHARS) > 0
            }
        }
    }

    pub fn insert_pair(&mut self, text: &str, back: usize) -> bool {
        match self.field {
            EditorField::Text => self.text.insert_pair(text, back, self.max_text) > 0,
            EditorField::Code => self.insert_text(text),
            EditorField::Group => {
                let cleaned: String = text.chars().filter(|&c| c != '\n' && c != '\r').collect();
                self.new_group.insert_pair(&cleaned, back, MAX_GROUP_CHARS) > 0
            }
        }
    }

    pub fn skip_closer(&mut self, closer: &str) -> bool {
        match self.field {
            EditorField::Text => self.text.skip_closer(closer, self.max_text),
            EditorField::Code => false,
            EditorField::Group => self.new_group.skip_closer(closer, MAX_GROUP_CHARS),
        }
    }

    pub fn delete_pair(&mut self, open: &str, close: &str) -> bool {
        self.active_buffer_mut().delete_pair(open, close)
    }

    pub fn delete_backward(&mut self, count: usize) -> bool {
        !self.active_buffer_mut().delete_backward(count).is_empty()
    }

    pub fn move_cursor(&mut self, delta: i32) -> bool {
        if self.field == EditorField::Text {
            self.text.move_cursor(delta)
        } else {
            false
        }
    }

    pub fn insert_newline(&mut self) -> bool {
        if self.field == EditorField::Text {
            self.text.insert("\n", self.max_text) > 0
        } else {
            false
        }
    }

    pub fn clear_before_cursor(&mut self) -> String {
        self.active_buffer_mut().clear_before_cursor()
    }

    pub fn text_before_cursor(&self) -> String {
        self.active_buffer().text_before_cursor()
    }
}

/// 过滤输入码字符：只收 ASCII 字母并转小写，截断到 `room`。
pub(crate) fn filter_code_chars(value: &str, room: usize) -> String {
    value
        .chars()
        .filter(char::is_ascii_alphabetic)
        .map(|c| c.to_ascii_lowercase())
        .take(room)
        .collect()
}
