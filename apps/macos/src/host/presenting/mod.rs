//! 呈现：候选右键菜单、按应用关英文候选、翻译选区的起止、提示气泡、会话重置与候选窗口绘制。

mod candidate_translation;
mod highlight_translation;
mod key_hint;
mod notice;
mod panel;
mod translation_job;

pub use candidate_translation::CandidateTranslation;
pub(super) use highlight_translation::HighlightTranslationJob;
pub(super) use key_hint::KeyHintState;
pub(super) use notice::Notice;
pub use translation_job::TranslationJob;

use super::cloud::cloud_candidate;
use super::*;
use qingjian_core::TraditionalVariant;
use qingjian_core::candidate::arrows::Focus;
use qingjian_platform::candidate_menu::{
    self, CandidateAction, IndependentActionOutcome, IndependentInputContext,
};
use qingjian_platform::glyph_locale::TypedText;
use qingjian_platform::input_indicator::input_indicator;

/// 右键菜单一项做完：给用户看的一句话，以及「只上屏某个字」时要上屏的那个单字候选。
pub struct CandidateActionDone {
    pub notice: String,
    pub picked: Option<Candidate>,
}

impl Host {
    pub fn vietnamese_candidate_actions(&self, offset: usize) -> Vec<CandidateAction> {
        let Some(candidate) = self
            .session
            .index_in_view(offset)
            .and_then(|index| self.session.candidate(index))
        else {
            return Vec::new();
        };
        candidate_menu::independent_actions(
            &self.engine,
            &candidate,
            self.vietnamese_candidate_context(),
        )
    }

    /// 越南语候选不经过中文 Composition，权重使用带 `vi:` 前缀的独立学习键。
    /// 返回提示与模型翻译需要的候选。
    pub fn perform_vietnamese_candidate_action(
        &mut self,
        offset: usize,
        action: CandidateAction,
    ) -> Option<(IndependentActionOutcome, Candidate)> {
        let index = self.session.index_in_view(offset)?;
        let candidate = self.session.candidate(index)?;
        let input = self.vietnamese.raw().to_owned();
        let context = IndependentInputContext {
            namespace: "vi",
            input: &input,
            translation_language: qingjian_core::Language::Chinese,
        };
        let outcome =
            candidate_menu::perform_independent(action, &mut self.engine, &candidate, context)?;
        Some((outcome, candidate))
    }

    fn vietnamese_candidate_context(&self) -> IndependentInputContext<'_> {
        IndependentInputContext {
            namespace: "vi",
            input: self.vietnamese.raw(),
            translation_language: qingjian_core::Language::Chinese,
        }
    }

    /// 右键菜单：视图里第 `offset` 格的候选能做哪几件事；那格没有候选给空。
    pub fn candidate_actions(&self, offset: usize) -> Vec<CandidateAction> {
        let Some(candidate) = self
            .session
            .index_in_view(offset)
            .and_then(|index| self.session.candidate(index))
        else {
            return Vec::new();
        };
        candidate_menu::actions(
            &self.engine,
            &candidate,
            &self.settings.config().custom_phrases,
        )
    }

    /// 做右键菜单里的一项，返回给用户看的一句话与可能的上屏候选；那格没有候选返回 `None`。
    /// 置顶 / 取消置顶改了配置里的短语，重读配置推给 Engine。
    pub fn perform_candidate_action(
        &mut self,
        offset: usize,
        action: CandidateAction,
    ) -> Option<CandidateActionDone> {
        let index = self.session.index_in_view(offset)?;
        let candidate = self.session.candidate(index)?;
        let phrases = self.settings.config().custom_phrases.clone();
        let path = self.settings.path().map(|path| path.to_path_buf());
        let outcome = candidate_menu::perform(
            action,
            &mut self.engine,
            &candidate,
            path.as_deref(),
            &phrases,
        );
        if outcome.phrases_changed {
            self.settings.reload();
            self.apply_config(false);
        }
        Some(CandidateActionDone {
            notice: outcome.notice,
            picked: outcome.picked,
        })
    }

    /// 把用户手工输入的译文保存到个人释义表。
    pub fn set_candidate_translation(&mut self, word: &str, display: &str, text: &str) -> String {
        if self.engine.set_translation(word, text) {
            tracing::info!(word, language = %self.engine.learning_language().code(), "候选译文已保存");
            format!("已更新「{display}」的译文")
        } else {
            "译文不能为空，或当前未启用学习语言".to_owned()
        }
    }

    pub fn begin_candidate_translation(&mut self, sequence: u64, candidate: Candidate) {
        self.candidate_translation = Some(CandidateTranslation {
            sequence,
            candidate,
            independent_translation: None,
        });
        self.status = Some("模型正在重新生成译文…".to_owned());
        self.await_prediction(None);
    }

    pub fn begin_independent_candidate_translation(
        &mut self,
        sequence: u64,
        candidate: Candidate,
        language: qingjian_core::Language,
    ) {
        self.candidate_translation = Some(CandidateTranslation {
            sequence,
            candidate,
            independent_translation: Some(language),
        });
        self.status = Some("模型正在重新生成中文译词…".to_owned());
        self.await_prediction(None);
    }

    /// 这个应用里英文模式给不给候选：全局开关开着，且应用在 `[apps] english_candidates_on` 白名单里。
    pub fn english_candidates_in(&self, bundle: Option<&str>) -> bool {
        self.english_candidates && self.apps.english_candidates_on(bundle)
    }

    /// 组句中翻译高亮候选：发出请求并记下 scope 快照，译文回来后插到候选首位。
    /// 调用方已确认组句中、有高亮候选、且翻译可用。
    pub fn begin_highlight_translation(&mut self, sequence: u64, source_text: String) {
        self.highlight_translation = Some(HighlightTranslationJob {
            sequence,
            scope: self.engine.composition().scope().to_owned(),
            source_text,
        });
        self.monitor.start();
    }

    /// 开始一次翻译：记下选区，窗口先显示「翻译中…」。调用方已发出请求。
    pub fn begin_translation(&mut self, range: objc2_foundation::NSRange) {
        self.translation = Some(TranslationJob {
            range,
            result: None,
        });
        self.reset_session(None, vec![cloud_candidate("翻译中…".to_owned())]);
        self.await_prediction(None);
        self.render();
    }

    /// 在候选窗口里显示一行提示，几秒后自动收起（敲键也收）。
    pub fn show_notice(&mut self, text: &str, anchor: NSRect) {
        self.anchor = anchor;
        self.reset_session(None, vec![cloud_candidate(text.to_owned())]);
        self.render();
        let mtm = MainThreadMarker::new().expect("Host 只在主线程用");
        self.notice = Some(Notice::schedule(mtm));
    }

    /// 收起提示；没在显示就什么都不做。
    pub fn clear_notice(&mut self) {
        if self.notice.take().is_some() && self.translation.is_none() {
            self.reset_session(None, Vec::new());
            self.window.hide();
        }
    }

    /// 翻译结束（接受、放弃或失败）：收窗、停轮询。
    pub fn end_translation(&mut self) {
        if self.translation.take().is_some() {
            self.cancel_prediction();
            self.reset_session(None, Vec::new());
            self.window.hide();
        }
    }

    /// 横排矩阵这套按键是否生效：开关开着（`[general] horizontal_grid`）、排布是横排；或者矩阵已经展开着
    /// （翻页键展开的也算，不然展开后方向键会按单行移、走出视口）。
    pub fn grid_keys(&self) -> bool {
        (self.horizontal_grid && self.layout == LayoutMode::Horizontal)
            || self.session.grid.is_some()
    }

    /// 翻页键展开矩阵是否生效：开关开着（`[general] grid_page_keys`）、排布是横排。
    pub fn page_keys_expand(&self) -> bool {
        self.grid_page_keys && self.layout == LayoutMode::Horizontal
    }

    /// `←` / `→` 归候选：横排矩阵开着，或高亮移动键选了 `←` / `→`。
    pub fn arrows_move_cells(&self) -> bool {
        self.grid_keys() || self.highlight_keys == HighlightKeys::LeftRight
    }

    /// 方向键分拼音行与候选两区（Core 的 `arrows::route`）：横排，而且高亮移动键选了 `←` / `→`。
    pub fn two_area_arrows(&self) -> bool {
        self.layout == LayoutMode::Horizontal && self.highlight_keys == HighlightKeys::LeftRight
    }

    /// 候选窗口当前在光标上方倒着排（1 号在最底）：`↑` 往序号大的方向走、`↓` 往序号小的方向走。
    pub fn candidates_reversed(&self) -> bool {
        self.reverse_above && self.layout == LayoutMode::Vertical && self.window.reversed()
    }

    /// 新一轮候选：每页格数取配置与窗口能画的行数中较小者，云端槽位数取配置。
    pub fn reset_session(&mut self, preedit: Option<Preedit>, candidates: Vec<Candidate>) {
        self.status = None;
        let page_size = self.page_size.min(self.window.max_rows()).max(1);
        self.session
            .reset(preedit, candidates, page_size, self.cloud_slots);
    }

    /// 拼音行跟着高亮候选：按它的读音重切（`ganga` 高亮 尴尬 是 `gan'ga`），带调拼音开着时窗口里标声调。
    /// 切法变了返回应用里 marked text（不带调）的新文本与光标。
    pub fn follow_highlight(&mut self) -> Option<(String, usize)> {
        if self.engine.symbol_panel().is_some() {
            return None;
        }
        let Session {
            layout,
            highlighted,
            spelling,
            preedit,
            ..
        } = &mut self.session;
        let query = spelling.as_mut()?;
        let candidate = layout.candidate(*highlighted);
        let before = query.spelled;
        query.follow(candidate);
        let toned = candidate.and_then(|c| self.engine.toned_syllables(c));
        let (segments, cursor) = query.window_segments(toned.as_deref());
        *preedit = Preedit::from_marked(&segments, cursor);
        (query.spelled != before).then(|| (query.marked_text(), query.marked_cursor()))
    }

    /// 按会话状态画候选窗口。候选为空且没有 preedit 时收窗。
    pub fn render(&mut self) {
        if self.engine.symbol_panel().is_some() {
            self.render_panel();
            return;
        }
        let keyboard = self.key_hint_keyboard();
        let size = self.session.layout.page_size();
        let page = self.session.page;
        // 横排展开成矩阵时画视口里的几行，序号只标在高亮所在那一行（数字键选的就是它）；单行时只画当前页
        let grid = self.session.grid_cells();
        let first = self.session.grid.map_or(page, |grid| grid.top()) * size;
        let (cells, columns) = match &grid {
            Some((cells, columns)) => (cells.clone(), *columns),
            None => (self.session.page_cells(), 0),
        };
        let rows: Vec<Row> = cells
            .iter()
            .enumerate()
            .map(|(i, cell)| {
                let offset = i % size;
                let labelled = columns == 0 || (first + i) / size == page;
                let index = if labelled {
                    qingjian_platform::slot_label(offset)
                } else {
                    String::new()
                };
                let Some(candidate) = cell.candidate() else {
                    return Row {
                        // 矩阵里的空位什么都不画；单行里的空位留着序号
                        index: if columns == 0 { index } else { String::new() },
                        text: String::new(),
                        diff: Vec::new(),
                        code: None,
                        annotation: Vec::new(),
                        cloud: false,
                    };
                };
                let mut row = Row::from_candidate(
                    offset,
                    candidate,
                    self.translation_pos,
                    self.aux_code_show,
                    self.show_english_pronunciation,
                );
                row.index = index;
                row.cloud = candidate.kind == CandidateKind::Cloud;
                if self.candidate_diff_highlight
                    && let Some(lead) = self.session.layout.candidate(0)
                {
                    row.diff = qingjian_core::differs_from_lead(lead, candidate);
                }
                row
            })
            .collect();
        // 页上的译词告诉 Engine：用户上屏那一刻它们在屏幕上，算「见过」（词汇记录）；窗口收起时传空
        self.engine
            .note_displayed(cells.iter().copied().filter_map(Cell::candidate));
        // 配置成只在行内显示时，窗口顶部不画拼音行
        let preedit = self
            .preedit_mode
            .in_window()
            .then(|| self.session.preedit.clone())
            .flatten();
        if rows.is_empty() && self.session.preedit.is_none() {
            self.window.hide();
            return;
        }
        let pages = self.session.pages();
        let footer = (pages > 1).then(|| format!("{}/{pages}", page + 1));
        // 方向键在拼音行里时候选不画高亮，空格照样上屏原来高亮的那个
        let in_pinyin = self.two_area_arrows() && self.session.focus == Focus::Pinyin;
        let frame = Frame {
            preedit,
            rows,
            highlighted: if in_pinyin {
                usize::MAX
            } else {
                self.session.highlighted.saturating_sub(first)
            },
            columns,
            column_ems: if columns > 0 {
                qingjian_core::Grid::column_ems(&self.session.layout)
            } else {
                Vec::new()
            },
            footer,
            pages_around: (page > 0, page + 1 < pages),
            sentence: self.sentence.clone(),
            status: self.status.clone(),
            mode: self.input_mode(),
            panel: None,
            keyboard,
            reversed: false,
            keep_annotation_line: self.engine.learning_language()
                != qingjian_core::Language::Chinese,
        };
        self.window.show(frame, self.anchor);
    }

    /// 给候选窗口主题显示的输入状态：中英跟菜单栏一致（Caps Lock 或单击 Shift），其余看配置；英文模式标点是半角。
    pub(super) fn input_mode(&self) -> qingjian_render::Mode {
        let general = &self.settings.config().general;
        let english = self.english_mode();
        qingjian_render::Mode {
            english,
            input: input_indicator(english, self.vietnamese_mode()).to_owned(),
            traditional: general.traditional() != TraditionalVariant::Off,
            full_width: !english && general.full_width_punctuation,
            scheme: self.scheme_slot.scheme_name(general.scheme()),
            locale: self.glyph_locale(),
        }
    }

    /// 显示面上汉字的地区字形，跟简繁输出走（英文、越南语也是：画的汉字只有状态字与中文译文）。
    pub(super) fn glyph_locale(&self) -> String {
        TypedText::Chinese(self.settings.config().general.traditional())
            .glyph_locale()
            .to_owned()
    }
}
