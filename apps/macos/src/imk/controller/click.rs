//! 鼠标点候选窗口：点候选与按它的数字键一样上屏，点译词与按译词键一样上屏它的那条译词；右键候选弹菜单。
//!
//! 候选窗口不知道是哪个会话，所以在 `activateServer:` 时记下当前控制器，点击时用它的客户端上屏。

use std::cell::RefCell;

use objc2::Message;
use qingjian_platform::candidate_menu::CandidateAction;
use qingjian_render::HitTarget;

use crate::candidates::PanelMouse;

use super::*;

thread_local! {
    /// 最近激活的会话；`deactivateServer:` 时清掉。
    static ACTIVE: RefCell<Option<Retained<QingjianInputController>>> = const { RefCell::new(None) };

    /// 最近激活的会话。右键菜单会让应用先 deactivate、再询问菜单项，`ACTIVE` 此时已空；
    /// 仍需保留最近控制器直到下一次 activate，用于完成这次菜单操作。
    static LAST_ACTIVE: RefCell<Option<Retained<QingjianInputController>>> = const { RefCell::new(None) };

    /// 打开右键菜单时的控制器。点菜单会让输入法短暂 deactivate，不能只依赖 `ACTIVE`。
    static MENU_CONTROLLER: RefCell<Option<Retained<QingjianInputController>>> = const { RefCell::new(None) };
}

/// 候选窗口的点击回调（host 建窗口时注册）。
pub fn click(target: HitTarget) {
    let Some(controller) = ACTIVE.with(|active| active.borrow().clone()) else {
        tracing::debug!("没有激活的会话，点击不处理");
        return;
    };
    if catch_panic("click", || controller.click(target)).is_none() {
        recover_from_panic(None);
    }
}

/// 单击 Shift 切到英文之后：组句中的拼音原样当英文上屏（像搜狗），候选窗口一并收掉。
///
/// 修饰键事件回调里调（`imk/controller/mod.rs` 的 `handle_shift_event`），要借文本客户端，所以放在 Host 借用之外；
/// 没在组句、或不在英文模式时什么都不做。
pub fn commit_raw_after_switch() {
    let commit = crate::host::with(|h| h.english_mode() && !h.engine.composition().is_empty())
        .unwrap_or(false);
    if !commit {
        return;
    }
    tracing::debug!("切到英文：拼音原样上屏");
    with_active(|controller, client| {
        controller.commit_raw(client);
    });
}

/// 只在确实要显示提示时跨进程取光标。等待客户端期间可能失焦，回来再检查待显示的提示。
pub fn show_pending_hint() {
    if !host::with(|h| h.osd.pending.is_some()).unwrap_or(false) {
        return;
    }
    let mut anchor = None;
    with_active(|_, client| anchor = Some(client.caret_rect()));
    host::with(|h| {
        // Caps Lock 轮询可能晚于首个候选。先消费提示，避免收窗后再补弹。
        if let Some(text) = h.osd.pending.take()
            && !h.window.is_visible()
        {
            h.osd.show(text, Some((&h.window, anchor)));
        }
    });
}

/// 延迟确认的 Shift 单击落实后，结束切换前遗留的中文 / 越南语 composition。
pub fn commit_pending_after_switch() {
    with_active(|controller, client| {
        controller.commit_vietnamese(client);
        controller.commit_raw(client);
    });
}

/// 符号面板翻译框的译文到了或没翻出来（联想定时器回调）：重画面板，译文写进应用的 preedit。
pub fn panel_translation_changed() {
    with_active(|controller, client| controller.render(client));
}

/// 符号面板的点击回调（host 建窗口时注册）。
pub fn panel_mouse(hit: PanelMouse) {
    let Some(controller) = ACTIVE.with(|active| active.borrow().clone()) else {
        return;
    };
    // SAFETY: IMKInputController 的 `client` 返回当前会话的文本客户端（实现 IMKTextInput 的代理），可能为 nil
    let client: Option<Retained<AnyObject>> = unsafe { msg_send![&*controller, client] };
    let Some(client) = client else {
        return;
    };
    if catch_panic("panel_click", || {
        controller.panel_mouse_event(hit, TextClient::new(&client))
    })
    .is_none()
    {
        recover_from_panic(None);
    }
}

/// 在当前激活的会话上执行一次「用客户端做事」的操作。
/// 没有激活的会话、或拿不到文本客户端时直接跳过。
fn with_active(f: impl FnOnce(&QingjianInputController, TextClient<'_>)) {
    let Some(controller) = ACTIVE.with(|active| active.borrow().clone()) else {
        tracing::debug!("没有激活的会话，跳过");
        return;
    };
    // SAFETY: 同 `click`：IMKInputController 的 `client` 返回当前会话的文本客户端，可能为 nil
    let client: Option<Retained<AnyObject>> = unsafe { msg_send![&*controller, client] };
    let Some(client) = client else {
        return;
    };
    f(&controller, TextClient::new(&client));
}

/// 候选右键菜单要的项：中文 Engine 组句或越南语组词中才给（编号, 标题）。
pub fn menu_items(offset: usize) -> Vec<(u32, &'static str)> {
    let composing = host::with(|h| {
        !h.engine.composition().is_empty() || (h.vietnamese_mode() && !h.vietnamese.is_empty())
    })
    .unwrap_or(false);
    if !composing {
        return Vec::new();
    }
    let controller = ACTIVE
        .with(|active| active.borrow().clone())
        .or_else(|| LAST_ACTIVE.with(|active| active.borrow().clone()));
    MENU_CONTROLLER.with(|saved| *saved.borrow_mut() = controller);
    host::with(|h| {
        if h.vietnamese_mode() && !h.vietnamese.is_empty() {
            h.vietnamese_candidate_actions(offset)
        } else {
            h.candidate_actions(offset)
        }
    })
    .unwrap_or_default()
    .into_iter()
    .map(|action| (action.id(), action.label()))
    .collect()
}

/// 候选右键菜单点中了一项。
pub fn menu_pick(offset: usize, id: u32) {
    let Some(action) = CandidateAction::from_id(id) else {
        return;
    };
    let controller = MENU_CONTROLLER
        .with(|saved| saved.borrow_mut().take())
        .or_else(|| ACTIVE.with(|active| active.borrow().clone()))
        .or_else(|| LAST_ACTIVE.with(|active| active.borrow().clone()));
    let Some(controller) = controller else {
        tracing::warn!(offset, id, "候选菜单点击时没有可用的输入会话");
        return;
    };
    tracing::info!(offset, ?action, "候选菜单已点击");
    if catch_panic("candidate_menu", || {
        controller.candidate_menu_pick(offset, action)
    })
    .is_none()
    {
        recover_from_panic(None);
    }
}

impl QingjianInputController {
    pub(super) fn set_active(&self) {
        let controller = self.retain();
        ACTIVE.with(|active| *active.borrow_mut() = Some(controller.clone()));
        LAST_ACTIVE.with(|active| *active.borrow_mut() = Some(controller));
    }

    /// 有些 IMK 客户端新建控制器后直接送 `handleEvent:`，不先回调 `activateServer:`。
    /// 每次实际收到事件都更新最近会话，保证候选点击和右键菜单能找到产生当前窗口的控制器。
    pub(super) fn note_event_controller(&self) {
        let controller = self.retain();
        ACTIVE.with(|active| *active.borrow_mut() = Some(controller.clone()));
        LAST_ACTIVE.with(|active| *active.borrow_mut() = Some(controller));
    }

    /// 判断本次 `deactivateServer:` 是否属于当前活跃会话：
    /// 当前活跃控制器就是自己时清空并返回 `true`；
    /// 尚无活跃控制器时无可清空项，同样返回 `true` 放行收尾；
    /// 若已有新会话接管则保持新会话不动并返回 `false`，供 `deactivateServer:` 忽略旧应用迟到的停用通知。
    pub(super) fn clear_active(&self) -> bool {
        ACTIVE.with(|active| {
            clear_active_slot(&mut active.borrow_mut(), |current| {
                std::ptr::eq(&**current, self)
            })
        })
    }

    /// 做右键菜单里的一项：重新查一遍（排序会变），结果那句话显示在拼音行右侧，敲下一键就没了。
    fn candidate_menu_pick(&self, offset: usize, action: CandidateAction) {
        // SAFETY: IMKInputController 的 `client` 返回当前会话的文本客户端（实现 IMKTextInput 的代理），可能为 nil
        let client: Option<Retained<AnyObject>> = unsafe { msg_send![self, client] };
        let Some(client) = client else {
            return;
        };
        let client = TextClient::new(&client);
        let vietnamese =
            host::with(|h| h.vietnamese_mode() && !h.vietnamese.is_empty()).unwrap_or(false);
        if vietnamese {
            let handled =
                host::with(|h| h.perform_vietnamese_candidate_action(offset, action)).flatten();
            let mut notice = handled.as_ref().map(|(outcome, _)| outcome.notice.clone());
            if let Some((outcome, candidate)) = handled
                && let Some(language) = outcome.translation_request
            {
                let sequence = host::with(|h| {
                    let sequence = h
                        .engine
                        .request_candidate_translation_to(&candidate.text, language);
                    if let Some(sequence) = sequence {
                        h.begin_independent_candidate_translation(sequence, candidate, language);
                    }
                    sequence
                })
                .flatten();
                if sequence.is_none() {
                    notice = Some("模型生成不可用".to_owned());
                }
            }
            self.show_vietnamese(client);
            if let Some(notice) = notice {
                host::with(|h| {
                    h.status = Some(notice);
                    h.render();
                });
            }
            return;
        }
        if action == CandidateAction::EditTranslation {
            let target = host::with(|h| {
                let candidate = h
                    .session
                    .index_in_view(offset)
                    .and_then(|index| h.session.candidate(index))?;
                let current = candidate
                    .translation
                    .as_ref()
                    .and_then(|translation| translation.senses().first())
                    .map_or(String::new(), |sense| sense.text.clone());
                let language = qingjian_core::learning_languages()
                    .iter()
                    .find(|(code, _)| *code == h.engine.learning_language().code())
                    .map_or("学习语言", |(_, name)| *name);
                let (word, _) = h.engine.translation_target(&candidate)?;
                Some((word, candidate.text, current, language.to_owned()))
            })
            .flatten();
            let Some((word, display, current, language)) = target else {
                return;
            };
            let Some(text) = super::candidate_editor::edit_translation(&current, &language) else {
                return;
            };
            let message = host::with(|h| h.set_candidate_translation(&word, &display, &text));
            if let Some(message) = message {
                host::with(|h| h.status = Some(message));
            }
            return;
        }
        if action == CandidateAction::RegenerateTranslation {
            let candidate = host::with(|h| {
                h.session
                    .index_in_view(offset)
                    .and_then(|index| h.session.candidate(index))
            })
            .flatten();
            let Some(candidate) = candidate else {
                return;
            };
            let sequence = host::with(|h| {
                let sequence = h.engine.request_candidate_translation(&candidate.text);
                if let Some(sequence) = sequence {
                    h.begin_candidate_translation(sequence, candidate);
                }
                sequence
            })
            .flatten();
            if sequence.is_none() {
                host::with(|h| h.status = Some("模型生成不可用".to_owned()));
            }
            self.render(client);
            return;
        }
        let Some(done) = host::with(|h| h.perform_candidate_action(offset, action)).flatten()
        else {
            return;
        };
        tracing::info!(?action, notice = %done.notice, "候选右键菜单");
        // 「只上屏第几个字」：那个单字当场走一遍正常上屏，后面的拼音接着组句
        if let Some(single) = done.picked {
            let committed = host::with(|h| h.engine.commit(&single)).unwrap_or_default();
            if !committed.is_empty() {
                client.insert_text(&committed);
            }
            host::with(|h| h.status = Some(done.notice));
            self.refresh(client);
            self.render(client);
            return;
        }
        self.refresh(client);
        host::with(|h| h.status = Some(done.notice));
        self.render(client);
    }

    fn click(&self, target: HitTarget) {
        // SAFETY: IMKInputController 的 `client` 返回当前会话的文本客户端（实现 IMKTextInput 的代理），可能为 nil
        let client: Option<Retained<AnyObject>> = unsafe { msg_send![self, client] };
        let Some(client) = client else {
            return;
        };
        let client = TextClient::new(&client);
        let composing = host::with(|h| {
            !h.engine.composition().is_empty() || (h.vietnamese_mode() && !h.vietnamese.is_empty())
        })
        .unwrap_or(false);
        if !composing {
            return;
        }
        match target {
            HitTarget::Candidate(offset) => {
                if let Some(index) = host::with(|h| h.session.index_in_view(offset)).flatten() {
                    self.commit_index(index, client);
                }
            }
            HitTarget::Translation { candidate, sense } => {
                let index = host::with(|h| h.session.index_in_view(candidate)).flatten();
                self.commit_translation_at(index, sense, client);
            }
            // 主题里的翻页箭头：和翻页键一样
            HitTarget::Page(step) => {
                self.turn_page(step, client);
            }
            // 菜单项在菜单自己的窗口里点，面板的点击走面板自己的回调，都不会到这里
            HitTarget::MenuItem(_) | HitTarget::Panel(_) => {}
        }
    }
}

/// 给定当前活跃会话槽位，判断是否属于本次停用的控制器：
/// 命中自己时清空并返回 `true`，已有其他会话接管时保留新会话并返回 `false`，空槽位直接返回 `true`。
fn clear_active_slot<T>(active: &mut Option<T>, is_self: impl FnOnce(&T) -> bool) -> bool {
    match active.as_ref() {
        Some(current) if is_self(current) => {
            *active = None;
            true
        }
        Some(_) => false,
        None => true,
    }
}

#[cfg(test)]
mod tests {
    use super::clear_active_slot;

    #[test]
    fn clear_active_slot_clears_matching_controller() {
        let mut active = Some(1_u8);
        assert!(clear_active_slot(&mut active, |current| *current == 1));
        assert_eq!(active, None);
    }

    #[test]
    fn clear_active_slot_keeps_newer_controller_on_stale_deactivate() {
        let mut active = Some(2_u8);
        assert!(!clear_active_slot(&mut active, |current| *current == 1));
        assert_eq!(active, Some(2));
    }

    #[test]
    fn clear_active_slot_allows_cleanup_when_no_controller_is_active() {
        let mut active: Option<u8> = None;
        assert!(clear_active_slot(&mut active, |current| *current == 1));
        assert_eq!(active, None);
    }
}
