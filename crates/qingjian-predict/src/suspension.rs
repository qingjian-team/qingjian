//! 账户层面失败（余额不足、密钥无效）后的暂停：充值或换密钥之前每次请求都必然失败，
//! 照发只会刷日志、白跑网络，所以停一段时间再试；改配置时壳会重建发请求的一方，暂停随之清零。

use std::fmt::Display;
use std::time::{Duration, Instant};

/// 暂停多久再试一次。
pub const ACCOUNT_PAUSE: Duration = Duration::from_secs(10 * 60);

/// 一路请求的暂停状态。
#[derive(Debug, Default)]
pub struct Suspension {
    /// 暂停到什么时候；`None` 表示没在暂停。
    until: Option<Instant>,
}

impl Suspension {
    /// 现在是否还在暂停中；暂停到期时记一条日志并恢复。
    pub fn active(&mut self, now: Instant) -> bool {
        match self.until {
            Some(until) if now < until => true,
            Some(_) => {
                self.until = None;
                tracing::info!("Cloud request pause expired; trying again");
                false
            }
            None => false,
        }
    }

    /// 按这次失败决定要不要暂停：`account_failure` 是账户层面的失败（401–403）时暂停，返回 `true`
    /// （调用方就不必再为这次失败记日志）。`what` 是哪一路请求，进日志。
    pub fn record(
        &mut self,
        account_failure: bool,
        error: &dyn Display,
        now: Instant,
        what: &str,
    ) -> bool {
        if !account_failure {
            return false;
        }
        self.until = Some(now + ACCOUNT_PAUSE);
        tracing::warn!(
            %error,
            pause_minutes = ACCOUNT_PAUSE.as_secs() / 60,
            "{what} failed: account unusable (no balance or invalid key); pausing cloud requests until the config changes or the pause expires"
        );
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn account_failures_pause_until_the_deadline() {
        let now = Instant::now();
        let mut suspension = Suspension::default();
        assert!(!suspension.active(now));
        assert!(suspension.record(true, &"402", now, "prediction"));
        assert!(suspension.active(now + Duration::from_secs(60)));
        assert!(!suspension.active(now + ACCOUNT_PAUSE));
        assert!(!suspension.active(now + ACCOUNT_PAUSE));
    }

    #[test]
    fn transient_failures_do_not_pause() {
        let now = Instant::now();
        let mut suspension = Suspension::default();
        assert!(!suspension.record(false, &"timeout", now, "prediction"));
        assert!(!suspension.active(now));
    }
}
