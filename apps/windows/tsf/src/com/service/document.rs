//! 往文档写字：按键结果经异步编辑会话写上屏文本 + 组句拼音行；失焦 / 停用 / 切模式时让 Server 交出缓冲区原样落定；
//! 翻译选中文字时起只读会话读选区。

use qingjian_platform::protocol::CaretEdit;
use windows::Win32::UI::TextServices::{ITfContext, TF_E_EMPTYCONTEXT, TF_SD_READONLY};
use windows::core::{Interface, Ref};

use super::TextService_Impl;
use crate::com::edit::{request_selection, request_update};
use crate::com::log::log;

impl TextService_Impl {
    pub(super) fn read_selection(&self, pic: Ref<ITfContext>, request: u64) {
        let Ok(context) = pic.ok() else {
            log("翻译选中文字：无上下文，取消读选区");
            return;
        };
        if let Err(error) = request_selection(
            context,
            self.client_id.get(),
            self.engine.clone(),
            self.shared.clone(),
            request,
        ) {
            log(&format!("请求读选区会话失败: {error}"));
        }
    }

    /// 失焦 / 停用 / 切模式：让 Server 交出缓冲区，原样落进最近收键的文档并收掉组句。
    /// 组句已被应用终止的（拼音已是普通文本）只清 Server 不再插。
    pub(super) fn commit_pending(&self) {
        let context = self.shared.last_context();
        self.commit_pending_to(context);
    }

    /// 同上，但把上屏文本落进指定的旧上下文：同线程切标签页 / 点地址栏时，
    /// 当前上下文已经换成新的，旧组句仍要落回它原来的文档。
    pub(super) fn commit_pending_to(&self, context: Option<ITfContext>) {
        if self.shared.translating() {
            self.shared.set_translating(false);
            self.shared.hide_candidates();
        }
        let stale = self.shared.take_server_stale();
        if !self.shared.composing() && !stale {
            return;
        }
        let text = {
            let mut guard = self.engine.borrow_mut();
            let Some(client) = guard.as_mut() else {
                self.shared.reset();
                return;
            };
            match client.commit() {
                Ok(text) => text,
                Err(error) => {
                    log(&format!(
                        "commit on focus loss failed, reconnecting on the next key: {error}"
                    ));
                    drop(guard);
                    self.disconnect();
                    return;
                }
            }
        };
        if stale {
            return;
        }
        self.shared.end_composing();
        let Some(context) = context else {
            if !self.shared.is_private() {
                log(&format!(
                    "commit on focus loss has no context, dropped {} chars",
                    text.as_deref().map_or(0, |text| text.chars().count())
                ));
            }
            self.shared.reset();
            return;
        };
        if !self.shared.is_private() {
            log(&format!(
                "commit on focus loss: {} chars",
                text.as_deref().map_or(0, |text| text.chars().count())
            ));
        }
        let requested = request_update(
            &context,
            self.client_id.get(),
            self.engine.clone(),
            self.shared.clone(),
            text.filter(|t| !t.is_empty()),
            String::new(),
            None,
        );
        if let Err(error) = requested {
            log(&format!(
                "edit session for the focus-loss commit was rejected: {error}"
            ));
            self.shared.reset();
        }
    }

    /// 新聚焦上下文是不是可编辑输入。Chromium 系在没有输入框时也会建只读 / 空上下文，
    /// 页面脚本的短暂 blur 也会先切到它：不能把这种焦点变化当成换了输入框。
    fn context_is_editable(context: &ITfContext) -> bool {
        match unsafe { context.GetStatus() } {
            Ok(status) => status.dwDynamicFlags & TF_SD_READONLY == 0,
            Err(error) if error.code() == TF_E_EMPTYCONTEXT => false,
            Err(_) => true,
        }
    }

    /// 真正离开旧上下文：把旧组句落回旧文档、摘掉共享的旧组句句柄、更新当前上下文并收窗。
    fn leave_context(&self, old_context: Option<ITfContext>, new_context: Option<ITfContext>) {
        // 先处理旧上下文：此时 last_context 仍是旧的，落定文本不会写进新输入框。
        self.commit_pending_to(old_context);
        // 迟到的旧提交已在请求时捕获自己的组句句柄；共享状态摘掉旧句柄，
        // 新上下文从干净状态起组句，不会误改旧文档。
        self.shared.detach_composition();
        self.shared.set_last_context(new_context);
        self.shared.hide_remote_candidates();
        self.shared.hide_candidates();
    }

    /// 同线程内文档 / 上下文焦点变了（切标签页、点地址栏等）：旧上下文的候选窗不能继续挂着。
    /// 新上下文可编辑时按失焦上屏落回旧文档并切换；
    /// 新上下文只读 / 为空（切到没有输入框的标签页、页面脚本短暂 blur）时先立即收窗，
    /// 保留旧组句等焦点回来继续用——只有新上下文真的收到按键才强制切换。
    pub(super) fn context_focus_changed(&self, new_context: Option<ITfContext>) {
        let old_context = self.shared.last_context();
        let same = match (&old_context, &new_context) {
            (Some(old), Some(new)) => old.as_raw() == new.as_raw(),
            (None, None) => true,
            _ => false,
        };
        if same {
            return;
        }
        let pending =
            self.shared.composing() || self.shared.translating() || self.shared.has_composition();
        if new_context.as_ref().is_some_and(Self::context_is_editable) {
            if pending {
                log("context focus changed: committed pending input and hid candidates");
            }
            self.leave_context(old_context, new_context);
        } else if pending {
            // 只读 / 空上下文：先收候选窗（页面内短暂失焦会遮挡输入行），不终止旧组句。
            self.shared.hide_remote_candidates();
            self.shared.hide_candidates();
            log("context focus left editable input: hid candidates and kept pending composition");
        }
    }

    /// 新上下文真的收到按键：不管 OnSetFocus 有没有把新上下文判为只读，
    /// 都必须先把旧组句落回旧文档再切换，不能让新按键接进旧缓冲。
    pub(super) fn ensure_context_for_key(&self, context: &ITfContext) {
        let same = self
            .shared
            .last_context()
            .is_some_and(|old| old.as_raw() == context.as_raw());
        if same {
            return;
        }
        let old_context = self.shared.last_context();
        let pending =
            self.shared.composing() || self.shared.translating() || self.shared.has_composition();
        self.leave_context(old_context, Some(context.clone()));
        if pending {
            log("key arrived in a new context: committed pending input and switched context");
        }
    }

    /// 经异步编辑会话把上屏文本 + 组句拼音行写进文档；`caret` 是成对符号要做的光标编辑。
    pub(super) fn update_document(
        &self,
        pic: &Ref<ITfContext>,
        commit: Option<String>,
        preedit: String,
        caret: Option<CaretEdit>,
    ) {
        // 退到最后一个字母时帧已空但组句句柄还在，得跑一次把它收掉。
        if commit.is_none()
            && caret.is_none()
            && preedit.is_empty()
            && !self.shared.composing()
            && !self.shared.has_composition()
        {
            return;
        }
        if let Some(text) = commit.as_deref() {
            self.shared.note_committed(text);
        }
        let Ok(context) = pic.ok() else {
            log(&format!(
                "no context, update dropped: commit_len={} preedit_len={}",
                commit.as_deref().map_or(0, |text| text.chars().count()),
                preedit.chars().count()
            ));
            return;
        };
        if let Err(error) = request_update(
            context,
            self.client_id.get(),
            self.engine.clone(),
            self.shared.clone(),
            commit,
            preedit,
            caret,
        ) {
            log(&format!(
                "requesting the composition update failed: {error}"
            ));
        }
    }
}
