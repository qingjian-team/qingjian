//! 本地整句模型：后台加载、停顿后请求重排、结果到了重画当前页。
//!
//! 按键回调里永远只跑词级模型；模型的意见在停键防抖后请求、后台算完直接唤醒主线程重画当前页，
//! 用户翻过页或动过高亮就不打扰。前文优先用应用里光标前的文字（`refresh` 每次查询前给 Engine），应用给不出退回本会话历史。

use std::sync::Arc;
use std::sync::mpsc::{TryRecvError, channel};

use block2::RcBlock;
use objc2_foundation::NSOperationQueue;
use qingjian_core::Wake;
use qingjian_core::sentence::SentenceScorer;
use qingjian_neural::zhiyi::ChoiceScorer;
use qingjian_neural::{CharScorer, NeuralError, P2cScorer};
use qingjian_platform::{LocalModel, LocalModelConfig, ZhiyiTier};

mod loaded;
mod power;
mod rescore_monitor;

pub use loaded::LoadedModel;
pub(super) use power::PowerObserver;
pub(super) use rescore_monitor::RescoreMonitor;

use super::*;

impl Host {
    /// 在后台线程加载选的模型并预热（第一次前向要编译 Metal 内核，几百毫秒），加载完由 [`Self::attach_loaded_model`] 接上。
    /// 选的模型还没下载就不用模型，不换成另一个。
    pub(super) fn load_local_model(&mut self, wanted: &LocalModelConfig) {
        if self.model_loader.is_some()
            || self.engine.has_sentence_scorer()
            || self.engine.has_choice_model()
        {
            return;
        }
        match wanted.name {
            LocalModel::Zhiyi => match paths::zhiyi_model_dir(wanted) {
                Some(dir) => self.load_zhiyi_model(dir),
                None => tracing::warn!("选了知意但没下载，不用模型"),
            },
            LocalModel::Tongbian => match paths::p2c_model_path() {
                Some(path) => self.load_tongbian_model(path),
                None => tracing::warn!("选了含章·通变但没下载，不用模型"),
            },
        }
    }

    /// 含章·通变（P2C）：预热走一次真正的打分，第一次前向要编译 Metal 内核，几百毫秒。
    fn load_tongbian_model(&mut self, path: std::path::PathBuf) {
        let (tx, rx) = channel::<Result<LoadedModel, NeuralError>>();
        let spawned = std::thread::Builder::new()
            .name("qingjian-model-load".to_owned())
            .spawn(move || {
                let started = std::time::Instant::now();
                let loaded = CharScorer::load(&path).and_then(|scorer| {
                    let scorer = P2cScorer::new(scorer)
                        .ok_or(NeuralError::Corrupt("含章·通变模型缺少 <sep> 分隔符"))?;
                    scorer.0.score_p2c("ni", &["你"])?;
                    Ok(Box::new(scorer) as Box<dyn SentenceScorer>)
                });
                if loaded.is_ok() {
                    tracing::info!(
                        path = %path.display(),
                        total_ms = started.elapsed().as_millis(),
                        "含章·通变已加载并预热"
                    );
                }
                let _ = tx.send(loaded.map(LoadedModel::Sentence));
            });
        self.watch_model_loading(spawned.map(|_| rx));
    }

    /// 知意选词模型（试验）：加载时把线性层量化成 Q8_0，要一两秒。
    fn load_zhiyi_model(&mut self, dir: std::path::PathBuf) {
        let (tx, rx) = channel::<Result<LoadedModel, NeuralError>>();
        let spawned = std::thread::Builder::new()
            .name("qingjian-model-load".to_owned())
            .spawn(move || {
                let started = std::time::Instant::now();
                let loaded = ChoiceScorer::load(&dir).and_then(|scorer| {
                    let typed = scorer.letter_units("ni");
                    scorer.score("", &typed, &["ni", "nin"])?;
                    Ok(LoadedModel::Choice(Arc::new(scorer)))
                });
                if loaded.is_ok() {
                    tracing::info!(
                        path = %dir.display(),
                        total_ms = started.elapsed().as_millis(),
                        "知意选词模型已加载并预热"
                    );
                }
                let _ = tx.send(loaded);
            });
        self.watch_model_loading(spawned.map(|_| rx));
    }

    fn watch_model_loading(
        &mut self,
        spawned: std::io::Result<std::sync::mpsc::Receiver<Result<LoadedModel, NeuralError>>>,
    ) {
        match spawned {
            Ok(rx) => {
                self.model_loader = Some(rx);
                self.rescore.watch_loading();
            }
            Err(error) => tracing::warn!(%error, "起不了模型加载线程，本地整句模型不用"),
        }
    }

    /// 加载线程有结果了就接到 Engine 上；每次查询和加载定时器都会看一眼，不阻塞。
    pub fn attach_loaded_model(&mut self) {
        let Some(rx) = &self.model_loader else {
            self.rescore.stop_watching();
            return;
        };
        match rx.try_recv() {
            Ok(Ok(loaded)) => {
                match loaded {
                    LoadedModel::Sentence(scorer) => {
                        self.engine.set_async_sentence_scorer(Some(scorer))
                    }
                    LoadedModel::Choice(model) => self.engine.set_choice_model(Some(model)),
                }
                self.model_loader = None;
                self.rescore.stop_watching();
                // 模型上线了：日志里补一条会话信息，之后的条目知道重排开着
                let version = self.version.clone();
                self.engine.log_session(&version, "macos");
                self.rescore_current_round();
            }
            Ok(Err(error)) => {
                tracing::warn!(%error, "本地模型加载失败，不重排");
                self.model_loader = None;
                self.rescore.stop_watching();
            }
            Err(TryRecvError::Empty) => {}
            Err(TryRecvError::Disconnected) => {
                self.model_loader = None;
                self.rescore.stop_watching();
            }
        }
    }

    /// 模型接上时用户正在组句：这一轮的查询从没见过打分器，不补查一次就永远错过重排。
    /// 补查只为攒下整句路径、起防抖，不动画面；用户已翻页或动过高亮就不打扰。
    fn rescore_current_round(&mut self) {
        if self.engine.composition().is_empty()
            || self.translation.is_some()
            || self.session.page != 0
            || self.session.navigated
        {
            return;
        }
        if self.engine.query().is_ok() {
            tracing::info!("模型接上时正在组句，补一轮重排");
            self.schedule_rescoring();
        }
    }

    /// 模型还在后台加载。
    pub fn model_loading(&self) -> bool {
        self.model_loader.is_some()
    }

    /// 卸掉模型（配置关掉）。
    pub(super) fn unload_local_model(&mut self) {
        self.model_loader = None;
        self.engine.set_async_sentence_scorer(None);
        self.engine.set_choice_model(None);
        self.rescore.stop_watching();
        self.rescore.stop();
    }

    /// 每次查询之后：有整句路径等着打分就起防抖计时。
    pub fn schedule_rescoring(&mut self) {
        if self.engine.rescoring_pending() {
            self.rescore.schedule();
        }
    }

    /// 按当前配置与 macOS 电源 / 低电量状态刷新知意实际档位（启动、改配置或收到系统电源通知时调用，不重载模型）。
    pub fn refresh_choice_tier(&mut self) {
        let Some(model) = self.applied_model.as_ref() else {
            return;
        };
        if model.zhiyi_tier != ZhiyiTier::Auto {
            self.last_resolved_tier = None;
            self.engine.set_choice_tier(model.zhiyi_tier.choice_tier());
            return;
        }
        let on_battery = power::on_battery();
        let low_power = power::low_power_mode();
        let resolved = ZhiyiTier::Auto.resolve(on_battery, low_power);
        self.engine.set_choice_tier(resolved);
        if self.last_resolved_tier != Some(resolved) {
            self.last_resolved_tier = Some(resolved);
            tracing::info!(
                ?resolved,
                on_battery,
                low_power,
                "zhiyi auto tier updated from power state"
            );
        }
    }

    /// 防抖到点：把攒着的整句路径送去后台，开始轮询。
    pub fn start_rescoring(&mut self) {
        if self.engine.composition().is_empty() {
            self.rescore.stop();
            return;
        }
        if self.engine.request_rescoring() {
            self.rescore.start_polling();
        }
    }

    /// 轮询到点：分回来了就重查一次、重画当前页；用户已翻页或动过高亮就只留着分不动画面。
    pub fn poll_rescoring(&mut self) {
        if self.engine.composition().is_empty() || self.translation.is_some() {
            self.rescore.stop();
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
        // 符号面板开着时格子里是面板条目，不拿重排结果换掉
        if self.session.page != 0 || self.session.navigated || self.engine.symbol_panel().is_some()
        {
            return;
        }
        let Ok(mut query) = self.engine.query() else {
            return;
        };
        self.engine.annotate(&mut query.candidates);
        let preedit = Preedit::from_marked(&query.marked_segments(), query.segments_cursor());
        let cloud = self.session.layout.cloud().to_vec();
        let candidates = std::mem::take(&mut query.candidates.items);
        self.reset_session(preedit, candidates);
        self.session.spelling = Some(query);
        // 高亮回到首选，切法不变，应用里的 marked text 不用动；只换窗口拼音行（带调拼音）
        self.follow_highlight();
        if !cloud.is_empty() {
            self.session.layout.set_cloud(cloud);
        }
        self.render();
        // 这次查询又记下了一批要算的（知意出字回来后整句变了，新的一页还要选词打分；或前文在结果回来前换过）：
        // 用户还停着，不再白等第二轮防抖，直接发起下一轮请求（与 Windows / Linux 对齐）
        if self.engine.rescoring_pending() && self.engine.request_rescoring() {
            self.rescore.start_polling();
        } else {
            self.schedule_rescoring();
        }
    }
}

/// 后台模型线程算完结果时的唤醒回调：投递到主队列立刻收结果重画，省掉两轮轮询等待。
pub(super) fn rescoring_wake() -> Wake {
    Arc::new(|| {
        let block = RcBlock::new(|| {
            crate::host::with(|h| h.poll_rescoring());
        });
        unsafe {
            NSOperationQueue::mainQueue().addOperationWithBlock(&block);
        }
    })
}
