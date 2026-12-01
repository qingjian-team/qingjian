//! 按消息类型分派：会话开关、按键、轮询、失焦上屏、选区 / 光标矩形 / 中英模式的通知。

use qingjian_platform::protocol::{
    CandidateHit, ClientMessage, Frame, KeyEvent, KeyOutcome, PROTOCOL_VERSION,
    SESSION_OPENED_SINCE, ServerMessage, SessionId,
};

use std::time::Instant;

use super::Router;
use super::key::Effect;
use super::session::SessionInfo;

impl Router {
    pub(super) fn dispatch(&mut self, message: ClientMessage) -> Option<ServerMessage> {
        match message {
            ClientMessage::OpenSession {
                session,
                app,
                protocol,
            } => {
                tracing::debug!(?session, app, protocol, "会话打开");
                if protocol != PROTOCOL_VERSION {
                    tracing::warn!(
                        ?session,
                        app,
                        dll = protocol,
                        server = PROTOCOL_VERSION,
                        "DLL 与 Server 的协议版本不同（应用还没重启、用着旧 DLL？），照常服务"
                    );
                }
                // 同一会话重开（DLL 断线重连）：从干净状态起。
                if self.focused == Some(session) {
                    self.reset_composition();
                    self.focused = None;
                }
                self.sessions.insert(
                    session,
                    SessionInfo {
                        app,
                        private: false,
                        english: None,
                        vietnamese: None,
                        protocol,
                    },
                );
                // 按键行为设置回一次，让 DLL 不必自己读配置文件。**只回给会读这条回包的 DLL**：
                // 更老的 DLL 的 `open` 是只写不读，多回一条会被它当成下一次 `Poll` 的应答而报错，
                // 那条连接就废了（老 DLL 在没重启的应用里还会活很久）。它们从 `ModeSync` 那一拍
                // 也能拿到同一份（新字段它直接忽略），只是慢一拍。
                (protocol >= SESSION_OPENED_SINCE).then(|| ServerMessage::SessionOpened {
                    session,
                    input: self.input_settings(session),
                })
            }
            ClientMessage::Key { session, event } => Some(self.handle_key(session, event)),
            ClientMessage::Poll { session } => Some(self.handle_poll(session)),
            ClientMessage::Commit { session } => {
                let text = self.commit_raw_for(session);
                tracing::debug!(?session, ?text, "焦点离开，结束组句");
                Some(ServerMessage::Committed { session, text })
            }
            ClientMessage::Surrounding { session, text } => {
                tracing::trace!(?session, chars = text.chars().count(), "收到光标前文");
                self.set_surrounding(session, text);
                None
            }
            ClientMessage::Privacy { session, private } => {
                tracing::debug!(?session, private, "输入框私密状态");
                self.set_privacy(session, private);
                None
            }
            ClientMessage::Selection {
                session,
                request,
                text,
                rect,
            } => Some(self.handle_selection(session, request, text, rect)),
            ClientMessage::PositionCandidates { session, rect } => {
                self.position_candidates(session, rect);
                None
            }
            ClientMessage::CandidateHit { session, hit } => {
                // 系统界面宿主里那扇窗在 DLL 进程里，点它 Server 的候选窗口看不到：
                // 换成与自绘窗点击同一个目标，走同一条选词 / 翻页链路。
                tracing::debug!(?session, ?hit, "进程内候选窗点击");
                if self.focused == Some(session) {
                    match hit {
                        CandidateHit::AssociationCandidate {
                            batch,
                            page,
                            offset,
                        } => self.handle_association_click(batch, page, offset),
                        _ => self
                            .handle_candidate_mouse(super::CandidateMouse::Click(hit_target(hit))),
                    }
                }
                None
            }
            ClientMessage::HideCandidates { session } => {
                // 组句在 DLL 侧结束（应用终止组句 / 翻译评审失焦）：只收窗口；缓冲留给下一键的 Commit 清。
                if self.focused == Some(session) {
                    self.pending_association = None;
                    if self.has_follow_ups() {
                        self.engine.break_chain();
                    }
                    self.end_translation();
                    self.cancel_prediction();
                    self.hide_candidate_window();
                }
                None
            }
            ClientMessage::AssociationApplied {
                session,
                request,
                anchored,
            } => {
                self.finish_association(session, request, anchored);
                None
            }
            ClientMessage::ModeChanged {
                session,
                english,
                vietnamese,
            } => {
                tracing::debug!(?session, english, vietnamese, "输入模式");
                self.handle_mode_changed(session, english, vietnamese);
                None
            }
            ClientMessage::SyncMode { session } => {
                self.activate_mode(session);
                self.handle_ime_active();
                Some(ServerMessage::ModeSync {
                    session,
                    english: Some(self.english),
                    vietnamese: Some(self.vietnamese_mode),
                    input: self.input_settings(session),
                    indicator: self.indicator_state(),
                })
            }
            ClientMessage::ImeSwitched { session } => {
                tracing::debug!(?session, "切成了别的输入法");
                self.handle_ime_switched();
                None
            }
            ClientMessage::Indicator { session, command } => {
                tracing::debug!(?session, ?command, "任务栏图标菜单");
                self.activate_mode(session);
                self.handle_indicator(command);
                None
            }
            ClientMessage::CloseSession { session } => {
                self.sessions.remove(&session);
                if self.mode_session == Some(session) {
                    self.mode_session = None;
                }
                if self.focused == Some(session) {
                    self.reset_composition();
                    self.focused = None;
                }
                self.flush_learning();
                tracing::debug!(?session, "会话关闭");
                None
            }
        }
    }

    /// 英文音标表里 `word` 的音标（大小写共用一份数据）；表没装或查不到就是 `None`。
    /// 这里不看 `[general] show_english_pronunciation`：那个只管候选框画不画，不影响发音。
    fn pronunciation(&self, word: &str) -> Option<&str> {
        let lowered = word.trim().to_ascii_lowercase();
        self.engine
            .english_pronunciations()
            .and_then(|table| table.pronunciation(&lowered))
    }

    fn handle_key(&mut self, session: SessionId, event: KeyEvent) -> ServerMessage {
        self.ensure_focus(session);
        if self
            .pending_association
            .as_ref()
            .is_some_and(|pending| pending.anchor.is_some())
        {
            self.clicked = None;
        }
        self.pending_association = None;
        self.pending_caret = None;
        self.notice = None;
        self.candidates.close_menu();
        if self.translation.is_some() {
            return self.handle_translation_review(session, &event);
        }
        // 发音快捷键（`[shortcut] pronounce`，缺省不绑定）取当前高亮的候选词。只在组句且有候选时
        // 接管，其余时候照常往下分派（没在组句的键归应用）。译文是英文词且能查到音标就按译文发音，
        // 否则按候选自己的音标发音；都没有只记日志，不改组句。
        if let Some(combo) = self.config.pronounce.filter(|combo| combo.matches(&event))
            && self.composing()
            && let Some(candidate) = self.layout_candidate(self.highlight)
        {
            let name = combo.label();
            let translation = self.engine.candidate_translation(&candidate.text);
            let translated = translation
                .as_ref()
                .and_then(|translation| translation.senses().first())
                .map(|sense| sense.text.trim());
            let translated_ipa = translated.and_then(|word| self.pronunciation(word));
            let own_ipa = self.pronunciation(&candidate.text);
            tracing::info!(
                word = candidate.text,
                ?translated,
                ?translated_ipa,
                ?own_ipa,
                "pronounce shortcut {name}: candidate translation and IPA"
            );
            // 有音标的优先：译文是英文词就读译文，否则读候选自己（英文候选）
            let word = translated
                .filter(|_| translated_ipa.is_some())
                .or_else(|| own_ipa.is_some().then_some(candidate.text.as_str()));
            if let Some(word) = word {
                crate::speech::speak(word);
            } else {
                tracing::info!("pronounce shortcut {name}: no IPA, not speaking");
            }
            return ServerMessage::KeyResult {
                session,
                outcome: KeyOutcome::Consumed,
                commit: None,
                frame: self.current_frame(),
                english: None,
                caret: None,
            };
        }
        let follow_up_effect = self.apply_follow_up_key(&event);
        if self.engine.composition().is_empty()
            && !self.panel_open()
            && self.matches_translate_panel_combo(&event)
            && self.open_translate_panel()
        {
            tracing::debug!(?session, "translate panel opened by shortcut");
            let shown = self.self_drawn_frame();
            self.reconcile_candidates(&shown);
            return ServerMessage::KeyResult {
                session,
                outcome: KeyOutcome::Consumed,
                commit: None,
                frame: self.current_frame(),
                english: None,
                caret: None,
            };
        }
        if self.config.cloud_enabled
            && self.engine.composition().is_empty()
            && !self.panel_open()
            && self.engine.prediction_enabled()
            && self.matches_translate_combo(&event)
        {
            self.selection_seq += 1;
            self.pending_selection = Some(self.selection_seq);
            tracing::debug!(
                ?session,
                request = self.selection_seq,
                "翻译选中文字：请 DLL 读选区"
            );
            return ServerMessage::RequestSelection {
                session,
                request: self.selection_seq,
            };
        }
        let (commit, outcome) = match follow_up_effect.unwrap_or_else(|| self.apply_key(&event)) {
            Effect::Changed(commit) => {
                if !event.modifiers.vietnamese_mode {
                    self.recompose(commit.as_deref());
                }
                (commit, KeyOutcome::Consumed)
            }
            Effect::Navigated => (None, KeyOutcome::Consumed),
            Effect::Passthrough => (None, KeyOutcome::Passthrough),
        };
        // 点击上屏的字还没等到轮询就来了键：接在这次结果前面，免得丢
        let commit = match (self.take_clicked(session), commit) {
            (Some(clicked), commit) => Some(clicked + commit.as_deref().unwrap_or_default()),
            (None, commit) => commit,
        };
        // 选词没选完一段拼音时 Core 把词留在组句里、上屏文本是空串：不让 DLL 结束组句
        let commit = commit.filter(|text| !text.is_empty());
        self.poll_prediction();
        self.engine.tick_panel_translation(Instant::now());
        // 自绘窗吃未降级的帧；发给 DLL 的那份按老协议降级（见 composed 的 current_frame）
        let shown = self.self_drawn_frame();
        self.reconcile_candidates(&shown);
        ServerMessage::KeyResult {
            session,
            outcome,
            commit,
            frame: self.current_frame(),
            english: None,
            caret: self.pending_caret.take(),
        }
    }

    /// 云联想轮询：聚焦会话拉一次异步结果回最新一帧，否则回空帧。释义兜底与本地整句模型也借这个节拍收。
    fn handle_poll(&mut self, session: SessionId) -> ServerMessage {
        self.tick();
        let learned = self.engine.poll_glosses();
        if learned > 0 {
            tracing::info!(learned, "释义兜底写入个人释义表");
        }
        let frame = if self.focused == Some(session) {
            self.poll_prediction();
            self.engine.tick_panel_translation(Instant::now());
            let shown = self.self_drawn_frame();
            self.reconcile_candidates(&shown);
            self.current_frame()
        } else {
            Frame::default()
        };
        ServerMessage::Update {
            session,
            frame,
            commit: self.take_clicked(session),
        }
    }
}

/// 协议里的点击目标换成渲染器的目标：两边值一一对应，选中后走同一条 `handle_click`。
fn hit_target(hit: CandidateHit) -> qingjian_render::HitTarget {
    match hit {
        CandidateHit::Candidate(offset) => qingjian_render::HitTarget::Candidate(offset),
        CandidateHit::AssociationCandidate { .. } => {
            unreachable!("association clicks are handled above")
        }
        CandidateHit::Translation { candidate, sense } => {
            qingjian_render::HitTarget::Translation { candidate, sense }
        }
        CandidateHit::Page(step) => qingjian_render::HitTarget::Page(step),
    }
}
