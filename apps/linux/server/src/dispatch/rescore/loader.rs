//! 模型的后台加载：加载并预热要几百毫秒到几秒，不能挡住按键；加载完由 Router 在下一次消息或 tick 时接上。

use std::path::Path;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, TryRecvError, channel};

use qingjian_core::ChoiceModel;
use qingjian_core::sentence::SentenceScorer;
use qingjian_neural::zhiyi::ChoiceScorer;
use qingjian_neural::{CharScorer, NeuralError, P2cScorer};

use super::models::ModelFiles;

/// 加载线程送回来的模型。
pub(super) enum LoadedModel {
    /// 含章：整句重打分。
    Sentence(Box<dyn SentenceScorer>),

    /// 知意：选词重排。
    Choice(Arc<dyn ChoiceModel>),
}

/// 一次进行中的加载。
pub(crate) struct ModelLoader {
    result: Receiver<Result<LoadedModel, NeuralError>>,
}

/// 一次加载的结局。
pub(super) enum Loaded {
    /// 还在加载。
    Pending,

    /// 加载好了（或失败了）。
    Done(Result<LoadedModel, NeuralError>),

    /// 加载线程没了（起不来 / panic）。
    Gone,
}

impl ModelLoader {
    /// 起线程加载并预热一次；线程起不来返回 `None`。
    pub(super) fn spawn(files: ModelFiles) -> Option<Self> {
        let (tx, result) = channel();
        let spawned = std::thread::Builder::new()
            .name("qingjian-model-load".to_owned())
            .spawn(move || {
                let started = std::time::Instant::now();
                let loaded = match &files {
                    ModelFiles::Sentence(path) => load_sentence(path),
                    ModelFiles::Zhiyi { dir } => load_zhiyi_safetensors(dir),
                };
                if let Ok((_, kind)) = &loaded {
                    let path = match &files {
                        ModelFiles::Sentence(path) | ModelFiles::Zhiyi { dir: path } => path,
                    };
                    tracing::info!(
                        path = %path.display(),
                        kind,
                        total_ms = started.elapsed().as_millis(),
                        "local model loaded and warmed up"
                    );
                }
                let _ = tx.send(loaded.map(|(model, _)| model));
            });
        match spawned {
            Ok(_) => Some(Self { result }),
            Err(error) => {
                tracing::warn!(%error, "failed to spawn model loader thread; running without local model");
                None
            }
        }
    }

    /// 看一眼有没有结果，不阻塞。
    pub(super) fn poll(&self) -> Loaded {
        match self.result.try_recv() {
            Ok(result) => Loaded::Done(result),
            Err(TryRecvError::Empty) => Loaded::Pending,
            Err(TryRecvError::Disconnected) => Loaded::Gone,
        }
    }
}

fn load_sentence(path: &Path) -> Result<(LoadedModel, &'static str), NeuralError> {
    let scorer = CharScorer::load(path)?;
    if scorer.vocab().sep().is_some() {
        let p2c = P2cScorer::new(scorer).expect("P2C vocab checked above");
        p2c.0.score_p2c("ni", &["你"])?;
        Ok((LoadedModel::Sentence(Box::new(p2c)), "hanzhang-tongbian"))
    } else {
        scorer.score("", &["的"])?;
        Ok((LoadedModel::Sentence(Box::new(scorer)), "hanzhang-zhiwei"))
    }
}

/// 纯 Rust SIMD safetensors 版知意：加载并预热一次。
fn load_zhiyi_safetensors(dir: &Path) -> Result<(LoadedModel, &'static str), NeuralError> {
    let scorer = ChoiceScorer::load(dir)?;
    let typed = scorer.letter_units("ni");
    scorer.score("", &typed, &["ni", "nin"])?;
    Ok((LoadedModel::Choice(Arc::new(scorer)), "zhiyi"))
}
