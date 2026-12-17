//! 云端：测试连接的起停与轮询，联想的等待 / 取消 / 轮询与结果套用到当前页。

mod predict_monitor;
mod test_monitor;

pub(super) use predict_monitor::PredictMonitor;
pub(super) use test_monitor::CloudTestMonitor;

use std::time::Instant;

use super::*;

impl Host {
    /// 保存独立输入法的模型译词覆盖；目前 `vi → zh` 使用越南语个人释义层。
    /// 后续日语 / 韩语应按各自输入法命名空间持有独立的 LayeredTranslator。
    fn save_independent_candidate_translation(
        &mut self,
        word: &str,
        language: Language,
        text: &str,
    ) {
        let Some(glossary) = self.vietnamese_glossary.as_mut() else {
            return;
        };
        let (part_of_speech, text) = match text.trim().split_once('\t') {
            Some((part, text)) => (part.trim().parse().ok(), text.trim()),
            None => (None, text.trim()),
        };
        if text.is_empty() {
            return;
        }
        let translation = Translation::new(
            language,
            vec![Sense {
                part_of_speech,
                text: text.to_owned(),
                reading: None,
                pronunciation: None,
                fresh: false,
            }],
        );
        glossary.learn(word, translation);
        glossary.flush();
    }

    /// 清空输入日志文件；开着的话重新打开继续记。
    /// 「测试连接」：用当前配置发一条最小请求，结果回到偏好设置窗口底部的状态行。
    pub(super) fn start_cloud_test(&mut self) {
        let config = self.settings.config().predict.clone();
        let usage = paths::user_dirs().map(|dirs| dirs.records().join(API_USAGE_FILE));
        match ConnectionTest::start_with_usage(&config, usage) {
            Ok(test) => {
                self.cloud_test = Some(test);
                self.cloud_test_monitor.start();
                self.preferences.set_status(&format!(
                    "正在测试云服务连接：{} · {} …",
                    config.base_url, config.model
                ));
            }
            Err(error) => {
                self.preferences.set_status(&format!(
                    "云服务连接测试没能开始：{}",
                    describe_predict_error(&error)
                ));
            }
        }
    }

    /// 轮询定时器每 0.2 秒来一次：结果到了就显示并停表；等太久也停。
    pub fn poll_cloud_test(&mut self) {
        let Some(test) = &self.cloud_test else {
            self.cloud_test_monitor.stop();
            return;
        };
        let Some(outcome) = test.poll() else {
            if self.cloud_test_monitor.expired() {
                self.cloud_test = None;
                self.cloud_test_monitor.stop();
                self.preferences
                    .set_status("云服务连接测试：等了 30 秒没有结果，请检查网络或代理");
            }
            return;
        };
        self.cloud_test = None;
        self.cloud_test_monitor.stop();
        match outcome {
            Ok(report) => self.preferences.set_status(&format!(
                "云服务连接正常：{} 在 {} ms 内回复",
                report.model,
                report.elapsed.as_millis()
            )),
            Err(error) => self.preferences.set_status(&format!(
                "云服务连接失败：{}",
                describe_predict_error(&error)
            )),
        }
    }

    /// 已发出联想请求：清掉旧结果，开始轮询。`manual` 是按需联想的请求序号，自动联想传 `None`。
    pub fn await_prediction(&mut self, manual: Option<u64>) {
        self.sentence = None;
        self.manual_prediction = manual;
        self.monitor.start();
    }

    /// 作废联想：不再轮询，丢掉已到的整句。
    pub fn cancel_prediction(&mut self) {
        self.engine.cancel_prediction();
        self.monitor.stop();
        self.sentence = None;
        self.manual_prediction = None;
    }

    /// 定时器回调：结果到了就画上去。云端词补进第一页末尾，整句挂在 preedit 右侧。
    /// 符号面板的翻译框也借这个节拍防抖、收译文；返回翻译框有没有变化（变了要连 preedit 一起重画，得借文本客户端）。
    pub fn poll_prediction(&mut self) -> bool {
        let prediction = self.engine.poll_prediction();
        let translated = self.engine.tick_panel_translation(Instant::now());
        let waiting = self.engine.panel_translation_pending();
        // 本机翻译失败：provider 把错误写进槽（无论面板还是组句路径都会经过这里），转成提示。
        // 面板路径下空 Prediction 已被 answer_panel_translation 消费成 Failed，这里只负责提示文案。
        let failure = self
            .translation_error
            .lock()
            .ok()
            .and_then(|mut slot| slot.take());
        if let Some(message) = failure {
            tracing::info!(%message, "翻译失败提示已显示");
            self.status = Some(message);
            self.monitor.stop();
            self.render();
            return translated;
        }
        let Some(prediction) = prediction else {
            if self.monitor.expired() {
                if let Some(job) = self.candidate_translation.take() {
                    self.engine.cancel_candidate_translation(job.sequence);
                    self.status = Some("模型生成译文超时，请重试".to_owned());
                    self.render();
                }
                self.monitor.stop();
            }
            return translated;
        };
        self.apply_prediction(prediction);
        if self.candidate_translation.is_none() && !waiting {
            self.monitor.stop();
        }
        translated
    }

    /// 翻译框的原文或语言变了：开始轮询，停键够久就发。
    pub fn watch_panel_translation(&mut self) {
        if self.engine.panel_translation_pending() {
            self.monitor.start();
        }
    }

    pub(super) fn apply_prediction(&mut self, prediction: Prediction) {
        if self
            .candidate_translation
            .as_ref()
            .is_some_and(|job| job.sequence == prediction.sequence)
        {
            let job = self.candidate_translation.take().expect("刚检查过候选译文");
            self.monitor.stop();
            let generated = prediction.sentence.filter(|text| !text.trim().is_empty());
            if let (Some(language), Some(generated)) =
                (job.independent_translation, generated.as_deref())
            {
                self.save_independent_candidate_translation(
                    &job.candidate.text,
                    language,
                    generated,
                );
            }
            self.status = if job.independent_translation.is_some() {
                generated.as_ref().map_or_else(
                    || Some("模型没有生成可用译文".to_owned()),
                    |_| Some(format!("已更新「{}」的中文译词", job.candidate.text)),
                )
            } else {
                match generated.as_deref() {
                    Some(generated)
                        if self
                            .engine
                            .set_generated_candidate_translation(&job.candidate, generated) =>
                    {
                        Some(format!("已更新「{}」的译文", job.candidate.text))
                    }
                    _ => Some("模型没有生成可用译文".to_owned()),
                }
            };
            for candidate in self.session.layout.local_mut() {
                if candidate.text == job.candidate.text {
                    candidate.translation = if job.independent_translation.is_some() {
                        self.vietnamese_glossary
                            .as_ref()
                            .and_then(|glossary| glossary.translate(&candidate.text))
                    } else {
                        self.engine.candidate_translation(&candidate.text)
                    };
                }
            }
            for candidate in self.session.layout.cloud_mut() {
                if candidate.text == job.candidate.text {
                    candidate.translation = if job.independent_translation.is_some() {
                        self.vietnamese_glossary
                            .as_ref()
                            .and_then(|glossary| glossary.translate(&candidate.text))
                    } else {
                        self.engine.candidate_translation(&candidate.text)
                    };
                }
            }
            self.render();
            return;
        }
        // 组句中翻译高亮候选：译文作为一条 Cloud 候选置顶，原文候选保留。
        // 序号与作用域都对得上才插；用户又输入/翻页导致 scope 变了就丢掉这次迟到结果。
        if let Some(job) = self.highlight_translation.take() {
            self.monitor.stop();
            if job.sequence == prediction.sequence
                && job.scope == self.engine.composition().scope()
                && self.engine.symbol_panel().is_none()
            {
                if let Some(text) = prediction.sentence.filter(|t| !t.trim().is_empty()) {
                    let word = cloud_candidate(text);
                    self.session.page = 0;
                    self.session.highlighted = 0;
                    self.session.navigated = false;
                    self.session.layout.set_cloud_first(vec![word]);
                    tracing::debug!(source = %job.source_text, "高亮候选译文已置顶");
                }
                self.render();
            }
            return;
        }
        // 翻译选中文字：译文作为唯一候选摆进窗口，等用户回车替换或 Esc 放弃
        if let Some(job) = self.translation.as_mut() {
            match prediction.sentence {
                Some(text) => {
                    job.result = Some(text.clone());
                    self.reset_session(None, vec![cloud_candidate(text)]);
                    self.render();
                }
                None => {
                    tracing::info!("云端没有给出译文");
                    self.end_translation();
                }
            }
            return;
        }
        // 符号面板开着时格子里是面板条目，云端词不往里补
        if self.engine.composition().is_empty() || self.engine.symbol_panel().is_some() {
            return;
        }
        // 按需联想的结果排在第一页最前面，高亮回到第一个，与 Windows 一致
        let manual = self.manual_prediction.take() == Some(prediction.sequence);
        // 自动联想的云端词补进第一页末尾（前面的本地候选不动），整句挂在 preedit 右侧；云端词没有译文，先补上。
        // 用户已经翻到后面的页、或高亮已经移到会被挪走的那几格时不补：那几格正被他看着 / 要选
        let layout = &self.session.layout;
        let untouched = cloud_slots_untouched(
            self.session.page,
            self.session.highlighted,
            layout.local().is_empty(),
            layout.page_size(),
            layout.capacity(),
        );
        if (manual || untouched) && !prediction.words.is_empty() {
            let mut words = qingjian_core::CandidateList {
                items: prediction
                    .words
                    .into_iter()
                    .map(CloudWord::into_candidate)
                    .collect(),
            };
            self.engine.annotate(&mut words);
            let filled = if manual {
                self.session.page = 0;
                self.session.highlighted = 0;
                self.session.navigated = false;
                self.session.layout.set_cloud_first(words.items)
            } else {
                self.session.layout.set_cloud(words.items)
            };
            tracing::debug!(filled, manual, "云端词已补进候选");
        }
        self.sentence = prediction.sentence;
        self.render();
    }
}

/// 用系统的 `open` 打开文件或目录；输入法进程没有自己的文档窗口，交给访达 / 默认编辑器最省事。
/// 云端词到了还能不能补进第一页：用户还在第一页，且高亮没落在会被云端词顶掉的那几格上。
/// 没有本地候选（问字模式）时整页都是云端的，谈不上挪走谁，永远能补——
/// 之前没分这种情况，`page_size - capacity` 算出 0，问字的答案全被当成「会打扰用户」丢掉了。
pub(super) fn cloud_slots_untouched(
    page: usize,
    highlighted: usize,
    local_empty: bool,
    page_size: usize,
    capacity: usize,
) -> bool {
    page == 0 && (local_empty || highlighted < page_size.saturating_sub(capacity))
}

/// 连通性测试的错误换成给用户看的中文；接口返回的原话保留，方便对着服务商文档查。
pub(super) fn describe_predict_error(error: &PredictError) -> String {
    match error {
        PredictError::MissingApiKey(env) => {
            format!("没有 API 密钥。在上面填一个，或设置环境变量 {env}")
        }
        PredictError::Timeout(ms) => {
            format!("{ms} ms 内没有回复。检查网络或代理：输入法进程不读终端里的代理变量")
        }
        PredictError::EmptyReply => "接口通了但没有返回正文，检查模型名是否正确".to_owned(),
        PredictError::BudgetExhausted => {
            "接口通了但正文是空的：模型开着思考，把输出额度用光了".to_owned()
        }
        PredictError::Encode(error) => format!("请求编码失败：{error}"),
        PredictError::Runtime(error) => format!("起不了后台线程：{error}"),
        PredictError::Api(error) => format!("请求失败：{error}"),
    }
}

/// 翻译窗口里的一行：译文（或占位文字）当作云端来源的候选画出来。
pub(super) fn cloud_candidate(text: String) -> Candidate {
    Candidate {
        text,
        kind: CandidateKind::Cloud,
        syllables: Vec::new(),
        reading: None,
        translation: None,
        aux_code: None,
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn question_answers_fill_the_page_even_though_every_slot_is_cloud() {
        // 问字：没有本地候选，capacity == page_size
        assert!(super::cloud_slots_untouched(0, 0, true, 9, 9));
        // 组句：高亮在前面的本地格上能补，高亮已在末尾两格（云端要占的位置）不补，翻页后不补
        assert!(super::cloud_slots_untouched(0, 0, false, 9, 2));
        assert!(!super::cloud_slots_untouched(0, 7, false, 9, 2));
        assert!(!super::cloud_slots_untouched(1, 0, false, 9, 2));
    }
}
