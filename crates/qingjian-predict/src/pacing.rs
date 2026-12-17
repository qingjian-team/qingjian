//! 请求节奏：停键多久才发、两次请求起始最短隔多久。各端同一条规则，参数按平台给。

use std::time::Duration;

/// 请求节奏。桌面与安卓的后台线程、iOS 的桥接都按它算还要等多久。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pacing {
    /// 防抖：最后一次改动后等这么久才发；手动触发不等。
    pub debounce: Duration,

    /// 两次网络请求起始之间的最短间隔，失败的请求也计入；缓存命中不用等。
    pub min_interval: Duration,
}

impl Pacing {
    /// 一条待发请求还要等多久。`since_change` 是距最后一次改动，`since_sent` 是距上一次真发请求
    /// （没发过、或这条能用缓存时传 `None`）。
    pub fn delay(
        &self,
        manual: bool,
        since_change: Duration,
        since_sent: Option<Duration>,
    ) -> Duration {
        let debounce = if manual {
            Duration::ZERO
        } else {
            self.debounce.saturating_sub(since_change)
        };
        let interval = since_sent.map_or(Duration::ZERO, |sent| {
            self.min_interval.saturating_sub(sent)
        });
        debounce.max(interval)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PACING: Pacing = Pacing {
        debounce: Duration::from_millis(500),
        min_interval: Duration::from_millis(1000),
    };

    #[test]
    fn waits_for_the_longer_of_debounce_and_interval() {
        let ms = Duration::from_millis;
        assert_eq!(PACING.delay(false, ms(100), None), ms(400));
        assert_eq!(PACING.delay(false, ms(100), Some(ms(200))), ms(800));
        assert_eq!(PACING.delay(false, ms(900), Some(ms(1500))), Duration::ZERO);
    }

    #[test]
    fn manual_requests_skip_debounce_but_keep_the_interval() {
        let ms = Duration::from_millis;
        assert_eq!(PACING.delay(true, ms(0), None), Duration::ZERO);
        assert_eq!(PACING.delay(true, ms(0), Some(ms(700))), ms(300));
    }
}
