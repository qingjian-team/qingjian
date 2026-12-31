//! Linux 版本化显示初始化与实际呈现确认，Windows 协议保持不变。
mod annotation;

use self::annotation::annotate_frame;
use super::Router;
use qingjian_core::Translation;
use qingjian_platform::protocol::linux::{
    DisplayAcknowledged, DisplayIdentity, LINUX_UI_PROTOCOL, LinuxEvent, LinuxRequest,
};
use qingjian_platform::protocol::{ClientMessage, ServerMessage, SessionId};
use serde_json::{Value, json};

impl Router {
    pub fn display_settings(&self) -> Value {
        json!({"version": LINUX_UI_PROTOCOL, "preedit": self.config.preedit})
    }

    pub fn handle_linux(&mut self, value: Value) -> Option<Value> {
        if let Some(body) = value.get("DisplayReporting") {
            let session: SessionId = serde_json::from_value(body.get("session")?.clone()).ok()?;
            let identity: DisplayIdentity =
                serde_json::from_value(body.get("identity")?.clone()).ok()?;
            let info = self.sessions.get_mut(&session)?;
            info.display_identity = Some(identity);
            info.display_frame = None;
            info.last_frame = None;
            if self.focused == Some(session) {
                self.engine.note_displayed(std::iter::empty());
            }
            return None;
        }
        if let Some(body) = value.get("DisplayAcknowledged") {
            let ack: DisplayAcknowledged = serde_json::from_value(body.clone()).ok()?;
            self.acknowledge_display(ack);
            return None;
        }
        let response = if let Some(body) = value.get("LinuxEvent") {
            let request: LinuxRequest = serde_json::from_value(body.clone()).ok()?;
            if let LinuxEvent::Candidate { identity, .. } | LinuxEvent::Page { identity, .. } =
                &request.event
                && !self.valid_panel_event(request.session, identity)
            {
                // 旧鼠标事件不能改变其他会话的焦点、显示身份或学习回报。
                return Some(json!({"Ignored": {"session": request.session}}));
            }
            self.traced_linux(request)?
        } else {
            let message: ClientMessage = serde_json::from_value(value).ok()?;
            self.handle(message)?
        };
        let mut value = serde_json::to_value(&response).ok()?;
        let pending = self
            .translation
            .as_ref()
            .is_some_and(|job| job.result.is_none());
        match &response {
            ServerMessage::KeyResult { session, frame, .. } => {
                value["KeyResult"]["frame"]["translation_pending"] = json!(pending);
                annotate_frame(frame, &mut value["KeyResult"]["frame"]);
                self.annotate_render_settings(&mut value["KeyResult"]["frame"], *session);
            }
            ServerMessage::Update { session, frame, .. } => {
                value["Update"]["frame"]["translation_pending"] = json!(pending);
                annotate_frame(frame, &mut value["Update"]["frame"]);
                self.annotate_render_settings(&mut value["Update"]["frame"], *session);
            }
            _ => {}
        }
        match &response {
            ServerMessage::KeyResult { session, frame, .. }
            | ServerMessage::Update { session, frame, .. } => {
                let polled = matches!(response, ServerMessage::Update { .. });
                let info = self.sessions.get_mut(session)?;
                if let Some(identity) = &mut info.display_identity {
                    // 插件组句期间定时 Poll：帧没变就不是新的展示，身份沿用，已回报的曝光照算
                    if polled && info.last_frame.as_ref() == Some(frame) {
                        value.as_object_mut()?.values_mut().next()?["identity"] = json!(identity);
                        return Some(value);
                    }
                    self.display_revision += 1;
                    if self.focused == Some(*session) {
                        self.engine.note_displayed(std::iter::empty());
                    }
                    identity.revision = self.display_revision;
                    info.display_frame = (!info.private && info.active).then(|| frame.clone());
                    info.last_frame = Some(frame.clone());
                    value.as_object_mut()?.values_mut().next()?["identity"] = json!(identity);
                }
            }
            ServerMessage::Committed { session, .. } => {
                self.display_revision += 1;
                if let Some(info) = self.sessions.get_mut(session) {
                    info.display_frame = None;
                    info.last_frame = None;
                    if let Some(identity) = &mut info.display_identity {
                        identity.revision = self.display_revision;
                    }
                }
            }
            _ => {}
        }
        Some(value)
    }

    fn annotate_render_settings(&self, frame: &mut Value, session: SessionId) {
        let english = self.sessions.get(&session).is_some_and(|info| info.english);
        let full_width = self.full_width_for(english);
        let traditional = self.config.traditional;
        frame["theme_id"] = json!(self.config.theme_id);
        frame["renderer"] = json!(self.config.renderer.key());
        frame["mode"] = json!({
            "english": english,
            "input": qingjian_platform::input_indicator::input_indicator(english, false),
            "traditional": traditional != qingjian_core::TraditionalVariant::Off,
            "full_width": full_width,
            "scheme": self.scheme_slot.scheme_name(self.scheme),
            "locale": qingjian_platform::glyph_locale::TypedText::Chinese(traditional).glyph_locale(),
        });
        frame["display"] = json!({
            "candidate_font": self.config.candidate_font,
            "candidate_latin_font": self.config.candidate_latin_font,
            "preedit_font": self.config.preedit_font,
            "annotation_font": self.config.annotation_font,
            "annotation_latin_font": self.config.annotation_latin_font,
            "index_font": self.config.index_font,
            "candidate_size": self.config.candidate_font_size.get(),
            "preedit_size": self.config.preedit_font_size.get(),
            "annotation_size": self.config.annotation_font_size.get(),
            "index_size": self.config.index_font_size.get(),
            "candidate_weight": self.config.candidate_font_weight,
            "preedit_weight": self.config.preedit_font_weight,
            "annotation_weight": self.config.annotation_font_weight,
            "index_weight": self.config.index_font_weight,
            "window_scale": qingjian_platform::candidate_window_scale(self.config.candidate_window_size),
        });
    }

    fn acknowledge_display(&mut self, ack: DisplayAcknowledged) {
        if self.focused != Some(ack.session) || ack.senses.len() > 128 {
            return;
        }
        let Some(info) = self.sessions.get(&ack.session) else {
            return;
        };
        if info.private || !info.active || info.display_identity.as_ref() != Some(&ack.identity) {
            return;
        }
        let Some(frame) = &info.display_frame else {
            return;
        };
        // 所有索引先校验，坏回报不能产生半份记录。
        if ack.senses.iter().any(|(row, sense)| {
            frame
                .candidates
                .items
                .get(*row)
                .filter(|c| !c.text.is_empty())
                .and_then(|c| c.translation.as_ref())
                .is_none_or(|t| *sense >= t.senses().len())
        }) {
            return;
        }
        let candidates: Vec<_> = frame
            .candidates
            .items
            .iter()
            .enumerate()
            .filter_map(|(row, candidate)| {
                let translation = candidate.translation.as_ref()?;
                let senses = translation
                    .senses()
                    .iter()
                    .enumerate()
                    .filter(|(i, _)| ack.senses.contains(&(row, *i)))
                    .map(|(_, s)| s.clone())
                    .collect::<Vec<_>>();
                if senses.is_empty() {
                    return None;
                }
                let mut candidate = candidate.clone();
                candidate.translation = Some(Translation::new(translation.language, senses));
                Some(candidate)
            })
            .collect();
        self.engine.note_displayed(candidates.iter());
    }
}
