//! 快捷翻译条状态与 6 语种定义（100% 对齐 Android `TranslateBar.kt` 与 `QuickTranslate.kt`）。

pub(crate) mod draw;
pub(crate) mod touch;

use crate::top_bar::buffer::TextBuffer;

/// 快捷翻译条逻辑高度（点，与 Android `TranslateBar.HEIGHT_DP`、iOS `TranslateBarOverlay.barHeight` 同值）。
pub const TRANSLATE_BAR_HEIGHT_PT: f32 = 54.0;

/// 右侧「取消 / 确定 / 返回」按钮宽度（点）。
pub(crate) const BUTTON_PT: f32 = 72.0;

/// 清空图标槽宽（点）。
pub(crate) const CLEAR_PT: f32 = 36.0;

/// 语种胶囊宽（点）。
pub(crate) const LANG_PILL_PT: f32 = 30.0;

/// 中间 `⇄` 互换按钮宽（点）。
pub(crate) const SWAP_WIDTH_PT: f32 = 24.0;

/// 原文最大字符数。
pub(crate) const MAX_TEXT_CHARS: usize = 500;

/// 停顿防抖间隔（毫秒，与 Android/iOS 同值）。
pub const TRANSLATE_DEBOUNCE_MS: u64 = 450;

/// 快捷翻译支持的 6 种语言，与 `qingjian-core` / `TranslateBar.kt` 一致。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TranslateLanguage {
    Chinese,
    English,
    Japanese,
    Spanish,
    Vietnamese,
    German,
}

impl TranslateLanguage {
    pub const ALL: [Self; 6] = [
        Self::Chinese,
        Self::English,
        Self::Japanese,
        Self::Spanish,
        Self::Vietnamese,
        Self::German,
    ];

    pub const fn code(self) -> &'static str {
        match self {
            Self::Chinese => "zh",
            Self::English => "en",
            Self::Japanese => "ja",
            Self::Spanish => "es",
            Self::Vietnamese => "vi",
            Self::German => "de",
        }
    }

    pub const fn short(self) -> &'static str {
        match self {
            Self::Chinese => "中",
            Self::English => "英",
            Self::Japanese => "日",
            Self::Spanish => "西",
            Self::Vietnamese => "越",
            Self::German => "德",
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Chinese => "中文",
            Self::English => "英语",
            Self::Japanese => "日语",
            Self::Spanish => "西语",
            Self::Vietnamese => "越语",
            Self::German => "德语",
        }
    }

    pub fn from_code(code: &str, fallback: Self) -> Self {
        let trimmed = code.trim();
        Self::ALL
            .into_iter()
            .find(|lang| lang.code().eq_ignore_ascii_case(trimmed))
            .unwrap_or(fallback)
    }
}

/// 当前正在行内选择哪一端语种。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PickingSide {
    Source,
    Target,
}

#[derive(Debug, Clone)]
pub struct TranslateBarState {
    pub source_lang: TranslateLanguage,
    pub target_lang: TranslateLanguage,
    pub text: TextBuffer,
    pub picking: Option<PickingSide>,
    /// 翻译框右侧状态文案（如 `"翻译中…"`、`"翻译失败"`）。
    pub status: Option<String>,
    /// 状态文案是否为失败（红字）。
    pub failed: bool,
    /// 当前最新译文（实时通过 `MobileKeyboard::preedit()` 预览到宿主输入框）。
    pub live_translation: String,
    /// 上次实际发出或安排翻译的原文（防重复发包）。
    pub last_source: String,
    /// 递增翻译请求序号（丢弃过期响应）。
    pub request_seq: u64,
    /// 计划发送云端翻译的时间戳（毫秒）；`None` 表示无挂起防抖任务。
    pub pending_send_at_ms: Option<u64>,
    /// 上一次绘制窗口的起始字符下标与左侧像素 x（供点击框内定位光标）。
    pub drawn_start: usize,
    pub drawn_left: f32,
    /// 当前按下在翻译条内的手指 id。
    pub active_pointer: Option<u64>,
}

impl TranslateBarState {
    pub fn new(source_code: &str, target_code: &str) -> Self {
        let source_lang = TranslateLanguage::from_code(source_code, TranslateLanguage::Chinese);
        let fallback_target = if source_lang == TranslateLanguage::Chinese {
            TranslateLanguage::English
        } else {
            TranslateLanguage::Chinese
        };
        let mut target_lang = TranslateLanguage::from_code(target_code, fallback_target);
        if target_lang == source_lang {
            target_lang = fallback_target;
        }
        Self {
            source_lang,
            target_lang,
            text: TextBuffer::new(""),
            picking: None,
            status: None,
            failed: false,
            live_translation: String::new(),
            last_source: String::new(),
            request_seq: 0,
            pending_send_at_ms: None,
            drawn_start: 0,
            drawn_left: 0.0,
            active_pointer: None,
        }
    }

    pub fn trimmed_source(&self) -> &str {
        self.text.as_str().trim()
    }

    /// 原文变化后刷新防抖计划；返回 `true` 表示原文已清空需要立即取消在途请求并清除译文。
    pub fn on_source_edited(&mut self, now_ms: u64) -> bool {
        let trimmed = self.trimmed_source().to_owned();
        if trimmed == self.last_source {
            return false;
        }
        self.last_source = trimmed.clone();
        self.status = None;
        self.failed = false;
        if trimmed.is_empty() {
            self.pending_send_at_ms = None;
            self.live_translation.clear();
            self.request_seq = self.request_seq.wrapping_add(1);
            true
        } else {
            self.pending_send_at_ms = Some(now_ms.saturating_add(TRANSLATE_DEBOUNCE_MS));
            false
        }
    }

    /// 语种变化后：若原文非空，立即排一条即将到期的翻译请求。
    pub fn schedule_immediate(&mut self, now_ms: u64) {
        self.status = None;
        self.failed = false;
        if !self.trimmed_source().is_empty() {
            self.pending_send_at_ms = Some(now_ms);
        }
    }

    /// 距下一次防抖触发的剩余毫秒数。
    pub fn next_tick_ms(&self, now_ms: u64) -> Option<u64> {
        self.pending_send_at_ms
            .map(|due| due.saturating_sub(now_ms).max(1))
    }

    /// 检查防抖是否到期；到期时推进 `request_seq`、置为 `"翻译中…"` 并返回请求参数。
    pub fn take_due_request(
        &mut self,
        now_ms: u64,
    ) -> Option<(u64, String, &'static str, &'static str)> {
        let due = self.pending_send_at_ms?;
        if now_ms < due {
            return None;
        }
        self.pending_send_at_ms = None;
        let source = self.trimmed_source().to_owned();
        if source.is_empty() {
            return None;
        }
        self.request_seq = self.request_seq.wrapping_add(1);
        self.status = Some("翻译中…".to_owned());
        self.failed = false;
        Some((
            self.request_seq,
            source,
            self.source_lang.code(),
            self.target_lang.code(),
        ))
    }

    /// 接收宿主回传的翻译结果；序号过期时忽略，返回是否需要重绘/刷新预览。
    pub fn apply_result(&mut self, seq: u64, translated: &str) -> bool {
        if seq != self.request_seq {
            return false;
        }
        let cleaned = translated.trim();
        if cleaned.is_empty() {
            self.status = Some("翻译失败".to_owned());
            self.failed = true;
            return true;
        }
        self.status = None;
        self.failed = false;
        self.live_translation = cleaned.to_owned();
        true
    }

    /// 接收宿主回传的翻译失败；序号过期时忽略。
    pub fn apply_error(&mut self, seq: u64, message: &str) -> bool {
        if seq != self.request_seq {
            return false;
        }
        let shown = if message.trim().is_empty() {
            "翻译失败"
        } else {
            message.trim()
        };
        self.status = Some(shown.to_owned());
        self.failed = true;
        true
    }

    pub fn pick_language(&mut self, side: PickingSide, chosen: TranslateLanguage) -> bool {
        let old = (self.source_lang, self.target_lang);
        match side {
            PickingSide::Source => {
                if chosen == self.target_lang {
                    self.target_lang = self.source_lang;
                }
                self.source_lang = chosen;
            }
            PickingSide::Target => {
                if chosen == self.source_lang {
                    self.source_lang = self.target_lang;
                }
                self.target_lang = chosen;
            }
        }
        self.picking = None;
        (self.source_lang, self.target_lang) != old
    }

    pub fn swap_languages(&mut self) {
        std::mem::swap(&mut self.source_lang, &mut self.target_lang);
    }

    pub fn insert_text(&mut self, text: &str) -> bool {
        let cleaned: String = text.chars().filter(|&c| c != '\n' && c != '\r').collect();
        self.text.insert(&cleaned, MAX_TEXT_CHARS) > 0
    }

    pub fn insert_pair(&mut self, text: &str, back: usize) -> bool {
        let cleaned: String = text.chars().filter(|&c| c != '\n' && c != '\r').collect();
        self.text.insert_pair(&cleaned, back, MAX_TEXT_CHARS) > 0
    }

    pub fn skip_closer(&mut self, closer: &str) -> bool {
        self.text.skip_closer(closer, MAX_TEXT_CHARS)
    }

    pub fn delete_pair(&mut self, open: &str, close: &str) -> bool {
        self.text.delete_pair(open, close)
    }

    pub fn delete_backward(&mut self, count: usize) -> bool {
        !self.text.delete_backward(count).is_empty()
    }

    pub fn move_cursor(&mut self, delta: i32) -> bool {
        self.text.move_cursor(delta)
    }

    pub fn clear_before_cursor(&mut self) -> String {
        self.text.clear_before_cursor()
    }

    pub fn text_before_cursor(&self) -> String {
        self.text.text_before_cursor()
    }
}
