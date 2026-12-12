//! 翻译选中文字与译词键。

use qingjian_core::Language;

use super::*;

impl QingjianInputController {
    /// Option+数字：上屏当前页第几个候选的译文（学习和拼音消耗与选那个候选一样）。
    /// 不在组句中时不管；候选没有译文就吞掉按键不动，免得 ¡™£ 进应用。
    /// 翻译应用里选中的文字：没有任何翻译提供方（云关着且本机翻译没开）、密码框、没有选区都不动（键交回应用）。
    pub(super) fn translate_selection(&self, client: TextClient<'_>) -> bool {
        if !host::with(|h| h.engine.translation_enabled()).unwrap_or(false) {
            tracing::info!("没有可用的翻译提供方，翻译快捷键不生效");
            return false;
        }
        if secure_input::enabled() {
            tracing::debug!("Secure Input 中，不翻译");
            return false;
        }
        let Some((text, range)) = client.selected_text(MAX_TRANSLATE_CHARS) else {
            // 分不清是没选还是应用不给读（不少 Electron 应用不支持），两种情况都提示一下，键吞掉
            tracing::debug!("没有选中的文字，或应用不支持读选区");
            let anchor = client.caret_rect();
            host::with(|h| {
                h.show_notice(
                    "没有选中的文字，或这个应用不支持读取选区（最多 500 字）",
                    anchor,
                )
            });
            return true;
        };
        // 光标位置先在借用之外取好：取的过程会等应用回话，期间别的 IMK 回调可能重入
        let anchor = client.caret_rect();
        let sent = host::with(|h| {
            h.anchor = anchor;
            h.engine.request_translation(&text).is_some()
        })
        .unwrap_or(false);
        if !sent {
            return false;
        }
        tracing::debug!(chars = text.chars().count(), "翻译选中文字");
        host::with(|h| h.begin_translation(range));
        true
    }

    /// 组句中翻译当前高亮候选：译文作为一条候选插到首位，原文保留。
    /// 由触发键（单按 Option / Control / 符号）调用；不在组句、没有翻译提供方或缺语言包时不做事。
    pub(super) fn translate_highlighted(&self) -> bool {
        let Some(candidate) = host::with(|h| {
            if h.engine.composition().is_empty()
                || h.engine.symbol_panel().is_some()
                || !h.engine.translation_enabled()
            {
                return None;
            }
            h.session.candidate(h.session.highlighted)
        })
        .flatten()
        else {
            return false;
        };
        let text = candidate.text.trim();
        if text.is_empty() || text.chars().count() > 500 {
            return false;
        }
        // 方向：中文原文 → 配置里的目标语言（不受释义表约束，de 等也能翻）；外文原文 → 中文。
        // 用 translation_target 而非 engine.learning_language()：后者绑定释义表翻译器，de 无释义表会回落 en。
        let learning = host::with(|h| h.translation_target).unwrap_or(Language::English);
        let han = |c: char| {
            let v = c as u32;
            (0x4E00..=0x9FFF).contains(&v)
                || (0x3400..=0x4DBF).contains(&v)
                || (0xF900..=0xFAFF).contains(&v)
        };
        let (source, target) = if text.chars().any(han) {
            if learning == Language::Chinese {
                return false;
            }
            (Language::Chinese, learning)
        } else {
            (Language::English, Language::Chinese)
        };
        let Some(Some(sequence)) =
            host::with(|h| h.engine.request_translation_between(text, source, target))
        else {
            return false;
        };
        host::with(|h| h.begin_highlight_translation(sequence, candidate.text.clone()));
        tracing::debug!(%text, target = target.code(), "翻译高亮候选");
        true
    }

    /// 翻译窗口开着时的按键：回车 / 空格 / 1 用译文替换选区，Esc 放弃；其他键放弃并交回应用。
    pub(super) fn handle_translation_review(&self, key: u16, client: TextClient<'_>) -> bool {
        let job = host::with(|h| h.translation.clone()).flatten();
        let Some(job) = job else {
            return false;
        };
        match key {
            // 回车 / 小键盘回车 / 空格 / 1：接受（译文还没到时先等）
            36 | 76 | 49 | 18 => {
                if let Some(result) = job.result {
                    tracing::debug!("接受译文");
                    client.replace_range(&result, job.range);
                    host::with(|h| h.end_translation());
                }
                true
            }
            // Esc：放弃
            53 => {
                host::with(|h| h.end_translation());
                true
            }
            _ => {
                host::with(|h| h.end_translation());
                false
            }
        }
    }

    pub(super) fn handle_translation_key(
        &self,
        digit: usize,
        sense: usize,
        client: TextClient<'_>,
    ) -> bool {
        let index = host::with(|h| h.session.index_on_page(digit - 1)).flatten();
        self.commit_translation_at(index, sense, client)
    }

    /// 上屏排布里第 `index` 格候选的第 `sense` 条译词；数字键与点击共用。不在组句中返回 `false`。
    pub(super) fn commit_translation_at(
        &self,
        index: Option<usize>,
        sense: usize,
        client: TextClient<'_>,
    ) -> bool {
        let (composing, vietnamese) = host::with(|h| {
            (
                !h.engine.composition().is_empty()
                    || (h.vietnamese_mode() && !h.vietnamese.is_empty()),
                h.vietnamese_mode() && !h.vietnamese.is_empty(),
            )
        })
        .unwrap_or((false, false));
        if !composing {
            return false;
        }
        let candidate =
            index.and_then(|index| host::with(|h| h.session.candidate(index)).flatten());
        if vietnamese {
            let text = candidate
                .as_ref()
                .and_then(|candidate| candidate.translation.as_ref())
                .and_then(|translation| translation.senses().get(sense))
                .map(|sense| sense.text.clone());
            match text {
                Some(text) => {
                    host::with(|h| {
                        h.vietnamese.clear();
                        h.reset_session(None, Vec::new());
                        h.window.hide();
                    });
                    client.set_marked_text("", 0);
                    client.insert_text(&text);
                    tracing::info!(%text, sense, "独立输入法译词快捷键上屏");
                }
                None => tracing::info!(?index, sense, "这个独立输入法候选没有这条译文"),
            }
            return true;
        }
        let text = candidate
            .and_then(|c| host::with(|h| h.engine.commit_translation(&c, sense)).flatten());
        match text {
            Some(text) => {
                tracing::info!(%text, sense, "译词快捷键上屏");
                client.insert_text(&text);
                self.refresh(client);
            }
            None => tracing::info!(?index, sense, "这个候选没有这条译文"),
        }
        true
    }
}
