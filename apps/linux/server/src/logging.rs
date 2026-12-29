//! Linux Server 文件日志与级别热切换：缺省按 `[general] log_level`，设了 `RUST_LOG` 时以环境变量为准。

use qingjian_platform::LogLevel;

#[cfg(any(target_os = "linux", target_os = "freebsd"))]
mod imp {
    use std::path::Path;
    use std::sync::OnceLock;
    use std::sync::atomic::{AtomicBool, Ordering};

    use qingjian_platform::LogLevel;
    use tracing_appender::non_blocking::WorkerGuard;
    use tracing_subscriber::layer::SubscriberExt;
    use tracing_subscriber::util::SubscriberInitExt;
    use tracing_subscriber::{EnvFilter, Registry, reload};

    static FILTER: OnceLock<reload::Handle<EnvFilter, Registry>> = OnceLock::new();
    static ENV_OVERRIDE: AtomicBool = AtomicBool::new(false);

    pub fn init(
        log_dir: &Path,
        level: LogLevel,
    ) -> Result<WorkerGuard, Box<dyn std::error::Error>> {
        std::fs::create_dir_all(log_dir)?;
        let appender = tracing_appender::rolling::RollingFileAppender::builder()
            .rotation(tracing_appender::rolling::Rotation::DAILY)
            .filename_prefix("server")
            .filename_suffix("log")
            .max_log_files(7)
            .build(log_dir)?;
        let (writer, guard) = tracing_appender::non_blocking(appender);
        let from_env = EnvFilter::try_from_default_env().ok();
        ENV_OVERRIDE.store(from_env.is_some(), Ordering::Relaxed);
        let (filter, handle) = reload::Layer::new(from_env.unwrap_or_else(|| filter_for(level)));
        tracing_subscriber::registry()
            .with(filter)
            .with(
                tracing_subscriber::fmt::layer()
                    .with_writer(writer)
                    .with_ansi(false),
            )
            .init();
        let _ = FILTER.set(handle);
        Ok(guard)
    }

    pub fn set_level(level: LogLevel) {
        if ENV_OVERRIDE.load(Ordering::Relaxed) {
            return;
        }
        if let Some(handle) = FILTER.get()
            && let Err(error) = handle.reload(filter_for(level))
        {
            tracing::warn!(%error, "failed to reload log level");
        }
    }

    /// 各级别的过滤器：debug 下网络库仍只记 info，避免一次云联想刷几十行。
    pub(super) fn filter_for(level: LogLevel) -> EnvFilter {
        match level {
            LogLevel::Info => EnvFilter::new("info"),
            LogLevel::Debug => {
                EnvFilter::new("debug,hyper=info,hyper_util=info,reqwest=info,h2=info,rustls=info")
            }
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn filter_matches_configured_level_and_quiets_http_crates_in_debug() {
            let info = filter_for(LogLevel::Info).to_string();
            assert_eq!(info, "info");

            let debug = filter_for(LogLevel::Debug).to_string();
            assert!(debug.contains("debug"));
            assert!(debug.contains("reqwest=info"));
            assert!(debug.contains("rustls=info"));
        }
    }
}

#[cfg(any(target_os = "linux", target_os = "freebsd"))]
pub use imp::init;

/// 运行中按 `[general] log_level` 热切换日志级别；`RUST_LOG` 生效时保持不变。
pub fn set_level(level: LogLevel) {
    #[cfg(any(target_os = "linux", target_os = "freebsd"))]
    imp::set_level(level);
    #[cfg(not(any(target_os = "linux", target_os = "freebsd")))]
    let _ = level;
}
