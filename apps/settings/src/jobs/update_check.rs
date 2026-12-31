//! 「立即检查」更新：在自己的线程里查（下载索引、验签、写 `update.json`），查完叫醒窗口。
//! 自动检查由输入法每天做，结果也在 `update.json`，这里打开时读一次。

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use bamboo_slip::Waker;
use qingjian_platform::UpdateConfig;
use qingjian_update::{Available, Checker, UpdateError, UpdateState};

use crate::i18n::{tr, tr_args};

/// 本程序与输入法同一个版本号，按它判断有没有新版。
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// 关于页与诊断信息里写的版本：开发版与测试版接上打包脚本编译时塞进来的构建标识（`QINGJIAN_BUILD`，git 短哈希与日期），
/// 与安装包文件名一样是 `0.3.6-dev-1a2b3c4`、`0.3.6-beta.1-1a2b3c4`，看得出装的是哪个提交；正式版只写版本号。
pub fn version_label() -> String {
    match option_env!("QINGJIAN_BUILD") {
        Some(build) if VERSION.contains('-') => format!("{VERSION}-{build}"),
        _ => VERSION.to_owned(),
    }
}

/// `None` 是本地开发版，不查。
type Outcome = Option<Result<UpdateState, UpdateError>>;

pub struct UpdateCheck {
    path: Option<PathBuf>,

    /// 上次（输入法或这里）查到的结果。
    pub state: UpdateState,

    result: Arc<Mutex<Option<Outcome>>>,

    running: bool,
}

impl UpdateCheck {
    pub fn load() -> Self {
        let path = crate::system::paths::user_dirs().map(|dirs| dirs.cache().join("update.json"));
        let state = path.as_deref().map(UpdateState::load).unwrap_or_default();
        Self {
            path,
            state,
            result: Arc::default(),
            running: false,
        }
    }

    /// 测试用：结果写到别处，当作还没查过。
    #[cfg(test)]
    pub fn redirect(&mut self, path: PathBuf) {
        self.path = Some(path);
        self.state = UpdateState::default();
    }

    pub fn running(&self) -> bool {
        self.running
    }

    /// 要提示的新版本。手动检查的结果不看自动检查开关。
    pub fn available(&self, config: &UpdateConfig) -> Option<Available> {
        Checker::available_in_manual(&self.state, VERSION, config)
    }

    pub fn start(&mut self, config: &UpdateConfig, waker: Option<Waker>) -> Result<(), String> {
        if Checker::is_dev_version(VERSION) {
            return Err(tr("update.dev").to_owned());
        }
        let path = self.path.clone().ok_or(tr("common.no_data_dir"))?;
        self.running = true;
        let config = config.clone();
        let result = Arc::clone(&self.result);
        std::thread::spawn(move || {
            let outcome = Checker::check_blocking(&path, VERSION, &config);
            if let Ok(mut slot) = result.lock() {
                *slot = Some(outcome);
            }
            if let Some(waker) = waker {
                waker.wake();
            }
        });
        Ok(())
    }

    /// 结果到了就收下，说成一句话。
    pub fn finish(&mut self, config: &UpdateConfig) -> Option<String> {
        let outcome = self.result.lock().ok()?.take()?;
        self.running = false;
        Some(match outcome {
            None => tr("update.dev").to_owned(),
            Some(Err(error)) => {
                tracing::warn!(%error, "检查更新失败");
                tr_args("update.failed", &[("error", &error)])
            }
            Some(Ok(state)) => {
                self.state = state;
                match self.available(config) {
                    Some(found) => tr_args("update.available", &[("version", &found.version)]),
                    None => tr("update.latest").to_owned(),
                }
            }
        })
    }
}
