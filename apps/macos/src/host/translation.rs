//! 本机翻译提供方：把 Apple Translation 框架的 Swift 桥包装成 Core 的 `Predictor`。
//!
//! 只有 build.rs 检测到「macOS 打包 + SDK>=15 + 显式启用」时才编这个模块（cfg gated）。
//! 未启用时整个模块不存在，Rust 侧不引用任何 Swift 符号，输入法照常构建运行。
//!
//! submit 非阻塞：把请求交给 Swift 桥的异步翻译，结果从 C 回调进 mpsc 队列；poll 非阻塞取结果，
//! 填进 `Prediction.sentence`。上屏、选区替换、候选窗呈现全走 Core 现有链路。

use std::ffi::{CStr, CString, c_char, c_void};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};

use qingjian_core::{Prediction, PredictionPolicy, PredictionRequest, Predictor};

#[cfg(qingjian_native_translate)]
unsafe extern "C" {
    fn qj_tr_available() -> i32;
    fn qj_tr_prefetch_status(source: *const c_char, target: *const c_char);
    fn qj_tr_translate(
        sequence: u64,
        text: *const c_char,
        source: *const c_char,
        target: *const c_char,
        callback: unsafe extern "C" fn(u64, *const c_char, *const c_char, *mut c_void),
        context: *mut c_void,
    );
    fn qj_tr_free(s: *const c_char);
}

/// C 回调：把 Swift 侧结果读成 Rust 字符串，经 channel 送回 poll 线程。context 是一次性 Box 的 Sender。
#[cfg(qingjian_native_translate)]
unsafe extern "C" fn on_translated(
    sequence: u64,
    text: *const c_char,
    error: *const c_char,
    context: *mut c_void,
) {
    let sender = unsafe { Box::from_raw(context.cast::<Sender<TranslationResult>>()) };
    let result = if !text.is_null() {
        let value = unsafe { CStr::from_ptr(text) }
            .to_string_lossy()
            .into_owned();
        unsafe { qj_tr_free(text) };
        TranslationResult {
            sequence,
            text: Some(value),
            error: None,
        }
    } else {
        let message = if !error.is_null() {
            let value = unsafe { CStr::from_ptr(error) }
                .to_string_lossy()
                .into_owned();
            unsafe { qj_tr_free(error) };
            Some(value)
        } else {
            None
        };
        TranslationResult {
            sequence,
            text: None,
            error: message,
        }
    };
    let _ = sender.send(result);
}

#[cfg(qingjian_native_translate)]
struct TranslationResult {
    sequence: u64,
    text: Option<String>,
    error: Option<String>,
}

/// 翻译失败的错误槽：provider 写入，Host 在轮询无结果时读出显示。
#[cfg(qingjian_native_translate)]
pub(super) type ErrorSlot = Arc<Mutex<Option<String>>>;

/// 本机翻译提供方。Core 只非阻塞地 submit / poll，线程安全由 mpsc 保证。
#[cfg(qingjian_native_translate)]
pub(super) struct LocalTranslationPredictor {
    tx: Sender<TranslationResult>,
    rx: Receiver<TranslationResult>,
    /// 进程内预取过的语言对，避免每次装配重复请求。
    prefetched: std::collections::HashSet<String>,
    /// 翻译失败时写入，Host 轮询时读出给用户提示。
    error: ErrorSlot,
}

#[cfg(qingjian_native_translate)]
impl LocalTranslationPredictor {
    pub(super) fn new(error: ErrorSlot) -> Self {
        let (tx, rx) = channel();
        Self {
            tx,
            rx,
            prefetched: std::collections::HashSet::new(),
            error,
        }
    }

    /// 系统能力：Swift 桥报告可用（macOS 15+）。语言包逐对预取、由翻译时的 installed 检查保证。
    pub(super) fn system_available() -> bool {
        unsafe { qj_tr_available() == 1 }
    }

    /// 预取常用语言对的状态（异步、不阻塞），供设置页/诊断显示。
    pub(super) fn prefetch(&mut self, source: &str, target: &str) {
        let key = format!("{source}|{target}");
        if !self.prefetched.insert(key) {
            return;
        }
        let Ok(s) = CString::new(source) else { return };
        let Ok(t) = CString::new(target) else { return };
        unsafe { qj_tr_prefetch_status(s.as_ptr(), t.as_ptr()) };
    }
}

#[cfg(qingjian_native_translate)]
impl Predictor for LocalTranslationPredictor {
    fn policy(&self) -> PredictionPolicy {
        // 翻译不依赖观察窗口；词位给 1 即可，整句补全这一路由 sentence 承载。
        PredictionPolicy {
            automatic: false,
            before: 0,
            after: 0,
            slots: 0,
            max_items: 1,
            sentence: true,
        }
    }

    fn submit(&mut self, request: PredictionRequest) {
        // source 必须显式（Swift 侧实测 source=nil 会永久挂起）；请求没给 source 时从文本判定。
        let source_code = if request.source_language.is_empty() {
            detect_source(&request.text)
        } else {
            request.source_language.as_str()
        };
        let (Ok(text), Ok(source), Ok(target)) = (
            CString::new(request.text.as_str()),
            CString::new(source_code),
            CString::new(request.target_language.as_str()),
        ) else {
            return;
        };
        let context = Box::into_raw(Box::new(self.tx.clone())).cast::<c_void>();
        unsafe {
            qj_tr_translate(
                request.sequence,
                text.as_ptr(),
                source.as_ptr(),
                target.as_ptr(),
                on_translated,
                context,
            );
        }
    }

    fn cancel(&mut self) {
        // Swift 侧的翻译 Task 无法从 C ABI 中断；按 sequence 在 poll 侧过滤过期结果即可。
    }

    fn poll(&mut self) -> Option<Prediction> {
        match self.rx.try_recv() {
            Ok(result) => {
                // 失败结果：错误文案放进槽供候选窗提示；同时返回带序号的空 Prediction，
                // 让 Core 走 answer_panel_translation → fail，符号面板的「翻译中…」能退出。
                if let Some(message) = result.error {
                    if let Ok(mut slot) = self.error.lock() {
                        *slot = Some(message);
                    }
                }
                Some(Prediction {
                    sequence: result.sequence,
                    sentence: result.text,
                    ..Prediction::default()
                })
            }
            Err(_) => None,
        }
    }

    fn is_enabled(&self) -> bool {
        unsafe { qj_tr_available() == 1 }
    }
}

/// 按书写系统判定源语言（与参考 repo 一致：汉字→zh、假名→ja、其余→en）。
/// Unicode 范围直接比较，不引额外依赖。
#[cfg(qingjian_native_translate)]
fn detect_source(text: &str) -> &'static str {
    let mut has_han = false;
    let mut has_kana = false;
    for ch in text.chars() {
        let v = ch as u32;
        if (0x3040..=0x30FF).contains(&v) {
            has_kana = true;
        } else if (0x4E00..=0x9FFF).contains(&v)
            || (0x3400..=0x4DBF).contains(&v)
            || (0xF900..=0xFAFF).contains(&v)
        {
            has_han = true;
        }
    }
    if has_kana {
        "ja"
    } else if has_han {
        "zh"
    } else {
        "en"
    }
}
