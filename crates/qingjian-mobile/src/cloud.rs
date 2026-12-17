//! 手机上的云服务参数，安卓与 iOS 共用。发不发、什么时候发、被拒了怎么办的规则都在 `qingjian-predict`，
//! 这里只给手机这一档的数。

use std::time::Duration;

use qingjian_predict::Pacing;

/// 云端词最多几个（同 PC 缺省）。
pub const SLOTS: usize = 2;

/// 开着云联想时的节奏：手机打字比电脑慢、停顿多，停键 500 ms 才发（PC 300 ms）；
/// 停键已经滤掉多数半截请求，再隔 1 秒省流量和费用（PC 3 秒）。
pub const PREDICT_PACING: Pacing = Pacing {
    debounce: Duration::from_millis(500),
    min_interval: Duration::from_millis(1_000),
};

/// 只翻译时两次请求起始的最短间隔。
pub const TRANSLATE_MIN_INTERVAL: Duration = Duration::from_millis(300);

/// 单次请求超时：翻译一句话比联想长，句子长的模型要多想一会儿。
pub const TIMEOUT: Duration = Duration::from_millis(10_000);
