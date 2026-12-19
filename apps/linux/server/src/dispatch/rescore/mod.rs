//! 本地模型（与 Windows Server 的 `dispatch/rescore` 对齐）：后台加载含章·通变或知意、停键后请求重排、结果到了重建当前布局。
//!
//! 按键回调里永远只跑词级模型；模型的意见在停键防抖后请求、后台算完直接唤醒主循环，只换第一页候选，
//! 用户翻过页或动过高亮就不打扰。前文优先用应用里光标前的文字（Fcitx 插件随 `LinuxEvent::Key` 送来），
//! 应用给不出时由 Core 退回本会话历史（`context_memory_seconds`）。
//! 节拍由主循环驱动：[`Router::next_tick`] 说下次多久来一次 [`Router::tick`]；插件组句期间的 `Poll` 也顺带 tick。
//! 模型在后台接上时用户正在组句，这一轮也补一次重排。找模型在 [`models`]，加载在 [`loader`]，进行态在 [`state`]。

mod loader;
mod models;
mod state;

use std::sync::Arc;
use std::time::Duration;

use qingjian_core::sentence::SentenceScorer;
use qingjian_core::{CandidateLayout, ChoiceModel, ChoiceTier};
use qingjian_platform::{LocalModelConfig, ModelFilesStamp};

pub(crate) use self::loader::ModelLoader;
use self::loader::{Loaded, LoadedModel};
pub(in crate::dispatch) use self::models::ModelFiles;
pub use self::models::{ModelDirs, find_model};
pub(crate) use self::state::RescoreState;
use super::Router;
use super::composed::{Composed, marked_parts};
use super::reload::RESULT_POLL_INTERVAL;

/// 空闲时主循环多久醒一次：到点落盘学习数据。
const IDLE_TICK: Duration = Duration::from_secs(1);

impl Router {
    /// 启动时：记下去哪找模型，按 `[model] enabled` 决定要不要加载。
    pub fn configure_local_model(&mut self, dirs: ModelDirs, config: &LocalModelConfig) {
        self.model_dirs = dirs;
        self.applied_model = config.clone();
        self.applied_model_stamp = self.model_dirs.stamp(config);
        self.apply_choice_tier();
        if config.enabled {
            self.load_local_model();
        } else {
            tracing::info!("local model disabled ([model] enabled = false)");
        }
    }

    /// 热加载：开关、选的模型、知意版本或模型目录文件快照变了就重载 / 卸载，档位每次都套。
    /// 目录扫描与路径解析已在后台热加载线程完成，这里不碰文件系统。
    pub(super) fn apply_model_config(
        &mut self,
        config: &LocalModelConfig,
        files: Option<ModelFiles>,
        stamp: ModelFilesStamp,
    ) {
        let changed =
            !config.loads_same_model(&self.applied_model) || stamp != self.applied_model_stamp;
        self.applied_model = config.clone();
        self.applied_model_stamp = stamp;
        self.apply_choice_tier();
        if !changed {
            return;
        }
        self.unload_local_model();
        if config.enabled {
            self.spawn_model_loader(files);
        } else {
            tracing::info!("local model unloaded ([model] enabled = false)");
        }
    }

    pub(super) fn apply_choice_tier(&mut self) {
        self.engine
            .set_choice_tier(self.applied_model.zhiyi_tier.choice_tier());
    }

    /// 启动时在后台线程加载选的模型；没有模型文件就什么都不做。
    fn load_local_model(&mut self) {
        if self.model_loader.is_some()
            || self.engine.has_sentence_scorer()
            || self.engine.has_choice_model()
        {
            return;
        }
        let files = self.model_dirs.resolve(&self.applied_model);
        self.spawn_model_loader(files);
    }

    fn spawn_model_loader(&mut self, files: Option<ModelFiles>) {
        if self.model_loader.is_some()
            || self.engine.has_sentence_scorer()
            || self.engine.has_choice_model()
        {
            return;
        }
        let Some(files) = files else {
            tracing::info!("local model files unavailable; running without rescoring");
            return;
        };
        self.model_loader = ModelLoader::spawn(files);
    }

    /// 卸掉模型（配置关掉或换了模型）。
    fn unload_local_model(&mut self) {
        self.model_loader = None;
        self.engine.set_async_sentence_scorer(None);
        self.engine.set_choice_model(None);
        self.rescore.stop();
    }

    /// 加载线程有结果了就接到 Engine 上；每次按键 / tick 顺手看一眼，不阻塞。
    pub(super) fn attach_loaded_model(&mut self) {
        let Some(loader) = &self.model_loader else {
            return;
        };
        match loader.poll() {
            Loaded::Pending => {}
            Loaded::Done(result) => {
                match result {
                    Ok(LoadedModel::Sentence(scorer)) => self.attach_sentence_scorer(scorer),
                    Ok(LoadedModel::Choice(model)) => self.attach_choice_model(model),
                    Err(error) => {
                        tracing::warn!(%error, "failed to load local model; running without rescoring");
                    }
                }
                self.model_loader = None;
            }
            Loaded::Gone => self.model_loader = None,
        }
    }

    /// 打分器接到 Engine 上（后台加载完成，或测试直接注入）：日志补一条会话信息，正在组句就补这一轮的重排。
    pub fn attach_sentence_scorer(&mut self, scorer: Box<dyn SentenceScorer>) {
        self.engine.set_async_sentence_scorer(Some(scorer));
        // 模型上线了：日志里补一条会话信息，之后的条目知道重排开着
        self.engine.log_session(env!("CARGO_PKG_VERSION"), "linux");
        self.rescore_current_round();
    }

    /// 选词模型接到 Engine 上（后台加载完成，或测试直接注入）：日志补一条会话信息，正在组句就补这一轮的重排。
    pub fn attach_choice_model(&mut self, model: Arc<dyn ChoiceModel>) {
        self.engine.set_choice_model(Some(model));
        // 模型上线了：日志里补一条会话信息，之后的条目知道重排开着
        self.engine.log_session(env!("CARGO_PKG_VERSION"), "linux");
        self.rescore_current_round();
    }

    /// 当前是否已接入本地整句打分器（含章·通变）。
    pub fn has_sentence_scorer(&self) -> bool {
        self.engine.has_sentence_scorer()
    }

    /// 当前是否已接入本地选词模型（知意）。
    pub fn has_choice_model(&self) -> bool {
        self.engine.has_choice_model()
    }

    /// 当前生效的知意档位。
    pub fn choice_tier(&self) -> ChoiceTier {
        self.applied_model.zhiyi_tier.choice_tier()
    }

    /// 模型接上时用户正在组句：这一轮的查询从没见过模型，不补查一次就永远错过重排。
    /// 补查只为攒下待打分请求、起防抖，不动画面；用户已翻页或动过高亮就不打扰。
    fn rescore_current_round(&mut self) {
        if !matches!(self.composed, Some(Composed::Candidates { .. })) || !self.on_first_page() {
            return;
        }
        if self.engine.query().is_ok() {
            tracing::info!("local model attached during composition, scheduling rescoring");
            self.schedule_rescoring();
        }
    }

    /// 后台模型算完结果时的唤醒回调：往主循环投一条 `Work::Wake`，省掉轮询等待。
    pub fn set_rescoring_wake(&self, wake: qingjian_core::Wake) {
        self.engine.set_rescoring_wake(Some(wake));
    }

    /// 更新当前会话的应用光标前文：为空或未提供时清掉，让 Core 退回会话历史（`context_memory_seconds`）。
    pub(super) fn set_surrounding_before(&mut self, before: Option<&str>) {
        let next = before.filter(|text| !text.is_empty()).map(str::to_owned);
        if self.surrounding_before != next {
            self.surrounding_before = next.clone();
            self.engine.set_rescoring_context(next);
        }
    }

    /// 部分上屏且组句尚未结束时，把刚上屏的字补进缓存的应用光标前文。
    pub(super) fn append_surrounding_before(&mut self, committed: &str) {
        if committed.is_empty() {
            return;
        }
        if let Some(before) = &mut self.surrounding_before {
            before.push_str(committed);
            self.engine.set_rescoring_context(Some(before.clone()));
        }
    }

    /// 组句结束 / 失焦 / 换会话：什么都不等了；应用前文也作废（下一段组句由插件重新送来）。
    pub(super) fn stop_rescoring(&mut self) {
        self.rescore.stop();
        self.surrounding_before = None;
        self.engine.set_rescoring_context(None);
    }

    /// 缓冲变化之后：有整句路径或选词候选等着打分就起防抖计时，否则停下。
    pub(super) fn schedule_rescoring(&mut self) {
        if self.engine.rescoring_pending() {
            self.rescore.schedule();
        } else {
            self.rescore.stop();
        }
    }

    /// 等待重排或配置加载时按较短节拍轮询，空闲时一秒检查一次。
    pub fn next_tick(&self) -> Duration {
        let idle = if self.reload_task.is_some() {
            RESULT_POLL_INTERVAL
        } else {
            IDLE_TICK
        };
        self.rescore
            .next_deadline()
            .map_or(idle, |deadline| deadline.min(idle))
    }

    /// 防抖到点就发请求；在等结果就收一次，收到了重查并重建当前布局。
    pub(super) fn advance_rescoring(&mut self) {
        if self.engine.composition().is_empty() || self.translation.is_some() {
            self.rescore.stop();
            return;
        }
        if self.rescore.debounce_elapsed() {
            if self.engine.request_rescoring() {
                self.rescore.start_polling();
            } else {
                self.rescore.stop();
            }
        }
        if !self.rescore.polling() {
            return;
        }
        if !self.engine.poll_rescoring() {
            // 等太久多半是前文变了（上屏后接着打下一段）、结果作废；真卡住也只是这轮不重排
            if self.rescore.expired() {
                tracing::debug!("local model rescoring timed out, skipping this round");
                self.rescore.stop();
            }
            return;
        }
        self.rescore.stop();
        if self.on_first_page() {
            self.requery_rescored();
        }
    }

    /// 用户还看着第一页、没动过高亮：模型的结果才换正在看的这页。
    fn on_first_page(&self) -> bool {
        self.highlight < self.config.page_size && !self.navigated
    }

    /// 分回来了：按重排后的顺序重建候选布局，下一次 `Poll` 回的帧就是新顺序。
    fn requery_rescored(&mut self) {
        let Ok(mut query) = self.engine.query() else {
            return;
        };
        let Some(Composed::Candidates {
            preedit,
            cursor,
            layout,
            spelling,
            ..
        }) = self.composed.as_mut()
        else {
            return;
        };
        let cloud = layout.cloud().to_vec();
        let cloud_first = layout.cloud_first();
        *layout = CandidateLayout::new(
            std::mem::take(&mut query.candidates.items),
            self.config.page_size,
            self.config.cloud_slots,
        );
        if !cloud.is_empty() {
            if cloud_first {
                layout.set_cloud_first(cloud);
            } else {
                layout.set_cloud(cloud);
            }
        }
        (*preedit, *cursor) = marked_parts(&query);
        **spelling = query;
        // 这次查询又记下了一批要算的（字分布回来后整句变了，或前文在结果回来前换过）：
        // 用户还停着，不再白等第二轮防抖，直接发起下一轮请求（与 Windows / macOS 对齐）
        if self.engine.rescoring_pending() && self.engine.request_rescoring() {
            self.rescore.start_polling();
        } else {
            self.schedule_rescoring();
        }
    }
}
