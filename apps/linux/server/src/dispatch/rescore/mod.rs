//! 本地整句模型（与 Windows Server 的 `dispatch/rescore` 对齐）：后台加载、停键后请求重排、结果到了重建当前布局。
//!
//! 按键回调里永远只跑词级模型；模型的意见在停键防抖后请求、后台算完直接唤醒主循环，只换候选里的整句候选，
//! 用户翻过页或动过高亮就不打扰。前文用本会话最近上屏的字（首版不读应用里光标前的文字）。
//! 节拍由主循环驱动：[`Router::next_tick`] 说下次多久来一次 [`Router::tick`]；插件组句期间的 `Poll` 也顺带 tick。
//! 模型在后台接上时用户正在组句，这一轮也补一次重排。加载在 [`loader`]，进行态在 [`state`]。

mod loader;
mod state;

use std::path::{Path, PathBuf};
use std::time::Duration;

use qingjian_core::CandidateLayout;
use qingjian_core::sentence::SentenceScorer;
use qingjian_platform::LocalModelConfig;

use self::loader::Loaded;
pub(crate) use self::loader::ModelLoader;
pub(crate) use self::state::RescoreState;
use super::Router;
use super::composed::{Composed, marked_parts};
use super::reload::RESULT_POLL_INTERVAL;

/// 空闲时主循环多久醒一次：到点落盘学习数据。
const IDLE_TICK: Duration = Duration::from_secs(1);

/// 含章·通变：下载的（`downloads/models/`，或自己放的）优先于随包的。含章·知微已下线，它的目录不再找。
pub fn find_model(downloaded: Option<&Path>, bundled_root: &Path) -> Option<PathBuf> {
    let candidates = [
        downloaded.map(|dir| dir.join("hanzhang-tongbian")),
        Some(bundled_root.join("data/models/hanzhang-tongbian")),
    ];
    candidates
        .into_iter()
        .flatten()
        .find_map(|dir| qingjian_neural::find_model(&dir))
}

impl Router {
    /// 启动时：记下模型文件，按 `[model] enabled` 决定要不要加载。
    pub fn configure_local_model(
        &mut self,
        model_path: Option<PathBuf>,
        config: &LocalModelConfig,
    ) {
        self.model_path = model_path;
        if config.enabled {
            self.load_local_model();
        } else {
            tracing::info!("本地整句模型已关（[model] enabled = false）");
        }
    }

    /// 热加载时 `[model]` 或模型目录文件变了：先卸掉旧模型，再按新配置和最新路径加载。
    pub(super) fn apply_model_config(
        &mut self,
        config: &LocalModelConfig,
        model_path: Option<PathBuf>,
    ) {
        self.model_path = model_path;
        self.model_loader = None;
        self.engine.set_async_sentence_scorer(None);
        self.rescore.stop();
        if config.enabled {
            self.load_local_model();
        } else {
            tracing::info!("本地整句模型已卸载（[model] enabled = false）");
        }
    }

    /// 在后台线程加载模型；没有模型文件就什么都不做。
    fn load_local_model(&mut self) {
        if self.model_loader.is_some() || self.engine.has_sentence_scorer() {
            return;
        }
        let Some(path) = &self.model_path else {
            tracing::info!("没有本地整句模型文件，不重排");
            return;
        };
        self.model_loader = ModelLoader::spawn(path);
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
                    Ok(scorer) => self.attach_sentence_scorer(scorer),
                    Err(error) => tracing::warn!(%error, "本地整句模型加载失败，不重排"),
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

    /// 模型接上时用户正在组句：这一轮的查询从没见过打分器，不补查一次就永远错过重排。
    /// 补查只为攒下整句路径、起防抖，不动画面；用户已翻页或动过高亮就不打扰。
    fn rescore_current_round(&mut self) {
        if !matches!(self.composed, Some(Composed::Candidates { .. })) || !self.on_first_page() {
            return;
        }
        if self.engine.query().is_ok() {
            tracing::info!("模型接上时正在组句，补一轮重排");
            self.schedule_rescoring();
        }
    }

    /// 后台模型算完结果时的唤醒回调：往主循环投一条 `Work::Wake`，省掉轮询等待。
    pub fn set_rescoring_wake(&self, wake: qingjian_core::Wake) {
        self.engine.set_rescoring_wake(Some(wake));
    }

    /// 组句结束 / 换会话：什么都不等了。
    pub(super) fn stop_rescoring(&mut self) {
        self.rescore.stop();
    }

    /// 缓冲变化之后：有整句路径等着打分就起防抖计时，否则停下。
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
        if self.engine.composition().is_empty() {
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
                tracing::debug!("等本地整句模型超时，本轮不重排");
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
        *layout = CandidateLayout::new(
            std::mem::take(&mut query.candidates.items),
            self.config.page_size,
            self.config.cloud_slots,
        );
        layout.set_cloud(cloud);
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

#[cfg(test)]
mod tests {
    use super::find_model;

    #[test]
    fn user_tongbian_precedes_bundled_and_zhiwei_is_ignored() {
        let root =
            std::env::temp_dir().join(format!("qingjian-model-choice-{}", std::process::id()));
        let user = root.join("user");
        let bundled = root.join("bundled");
        let _ = std::fs::remove_dir_all(&root);

        // 含章·知微已下线：只有它的时候什么都不加载
        let zhiwei = user.join("hanzhang-zhiwei/model.qjm");
        std::fs::create_dir_all(zhiwei.parent().unwrap()).unwrap();
        std::fs::write(&zhiwei, b"").unwrap();
        assert_eq!(find_model(Some(&user), &bundled), None);

        let bundled_p2c = bundled.join("data/models/hanzhang-tongbian/model.qjm");
        std::fs::create_dir_all(bundled_p2c.parent().unwrap()).unwrap();
        std::fs::write(&bundled_p2c, b"").unwrap();
        assert_eq!(find_model(Some(&user), &bundled), Some(bundled_p2c));

        let user_p2c = user.join("hanzhang-tongbian/model.qjm");
        std::fs::create_dir_all(user_p2c.parent().unwrap()).unwrap();
        std::fs::write(&user_p2c, b"").unwrap();
        assert_eq!(find_model(Some(&user), &bundled), Some(user_p2c));
        std::fs::remove_dir_all(&root).unwrap();
    }
}
