//! Android 宿主 App 的检查更新：复用 `qingjian-update` 下载并验签 `releases.json`，
//! 状态落在学习数据目录下的 `update.json`；只在宿主 App 调用，输入法服务进程不查更新。

use std::path::{Path, PathBuf};

use qingjian_update::{
    Available, Channel, CheckConfig, Checker, DOWNLOAD_URL, Mirror, UpdateState,
};
use serde::Serialize;

const STATE_FILE: &str = "update.json";

#[derive(Debug, Clone, Serialize)]
pub struct UpdateMirror {
    pub name: String,
    pub url: String,
}

impl From<Mirror> for UpdateMirror {
    fn from(mirror: Mirror) -> Self {
        Self {
            name: mirror.name,
            url: mirror.url,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct UpdateInfo {
    pub version: String,
    pub channel: String,
    pub date: String,
    pub notes: Vec<String>,
    /// 优先用 `releases.json` 里匹配当前设备的 APK 下载链接；空时回退官网下载页。
    pub url: String,
    pub mirrors: Vec<UpdateMirror>,
}

impl From<Available> for UpdateInfo {
    fn from(found: Available) -> Self {
        let url = if found.url.starts_with("https://") {
            found.url
        } else {
            DOWNLOAD_URL.to_owned()
        };
        let notes = phone_notes(&found.notes);
        let mirrors = found
            .mirrors
            .into_iter()
            .filter(|mirror| mirror.url.starts_with("https://"))
            .map(UpdateMirror::from)
            .collect();
        Self {
            version: found.version,
            channel: found.channel,
            date: found.date,
            notes,
            url,
            mirrors,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct UpdateStatus {
    pub dev: bool,
    pub due: bool,
    pub checked_at: u64,
    pub available: Option<UpdateInfo>,
    pub passive_available: Option<UpdateInfo>,
}

#[derive(Debug, Clone, Serialize)]
pub struct UpdateCheckResult {
    /// `"dev"` / `"available"` / `"latest"` / `"error"`
    pub status: &'static str,
    pub available: Option<UpdateInfo>,
    pub error: Option<String>,
}

fn state_path(user_dir: &Path) -> PathBuf {
    user_dir.join(STATE_FILE)
}

/// 读取本地缓存的检查状态（不联网，主线程可安全调用）。
pub fn update_status(
    user_dir: &Path,
    current_version: &str,
    auto_check: bool,
    channel: &str,
) -> UpdateStatus {
    let channel = Channel::parse(channel);
    let config = CheckConfig {
        check: auto_check,
        channel,
    };
    let dev = Checker::is_dev_version(current_version);
    let state = UpdateState::load(&state_path(user_dir));
    let due = auto_check && !dev && state.is_due(channel);
    let available = Checker::available_in_manual(&state, current_version, config).map(Into::into);
    let passive_available = Checker::available_in(&state, current_version, config).map(Into::into);
    UpdateStatus {
        dev,
        due,
        checked_at: state.checked_at,
        available,
        passive_available,
    }
}

pub fn update_status_json(
    user_dir: &Path,
    current_version: &str,
    auto_check: bool,
    channel: &str,
) -> String {
    serde_json::to_string(&update_status(
        user_dir,
        current_version,
        auto_check,
        channel,
    ))
    .unwrap_or_default()
}

/// 阻塞检查一次更新并落盘，只能在后台线程调用。
pub fn check_update(user_dir: &Path, current_version: &str, channel: &str) -> UpdateCheckResult {
    let config = CheckConfig {
        check: true,
        channel: Channel::parse(channel),
    };
    match Checker::check_blocking(&state_path(user_dir), current_version, config) {
        None => UpdateCheckResult {
            status: "dev",
            available: None,
            error: None,
        },
        Some(Err(error)) => {
            tracing::warn!(%error, "update check failed");
            UpdateCheckResult {
                status: "error",
                available: None,
                error: Some(error.to_string()),
            }
        }
        Some(Ok(state)) => match Checker::available_in_manual(&state, current_version, config) {
            Some(found) => UpdateCheckResult {
                status: "available",
                available: Some(found.into()),
                error: None,
            },
            None => UpdateCheckResult {
                status: "latest",
                available: None,
                error: None,
            },
        },
    }
}

pub fn check_update_json(user_dir: &Path, current_version: &str, channel: &str) -> String {
    serde_json::to_string(&check_update(user_dir, current_version, channel)).unwrap_or_default()
}

/// 「关于」页最多列几条更新日志。
const NOTES: usize = 3;

/// 一条更新日志在手机上最多留多少字：正式版的条目常有上百字。
const NOTE_CHARS: usize = 60;

/// 更新日志里致谢那条的开头，写法见更新日志的格式约定。
const CREDITS: &str = "本版社区贡献";

/// 挑给手机看的几条：提到 Android 的在前，不分平台的其次，只说桌面平台的最后；同类保持原来的先后，致谢那条不列。
fn phone_notes(notes: &[String]) -> Vec<String> {
    let mut order: Vec<&String> = notes
        .iter()
        .filter(|line| !line.starts_with(CREDITS))
        .collect();
    order.sort_by_key(|line| {
        if line.contains("Android") {
            0
        } else if ["Windows", "macOS", "Linux"]
            .iter()
            .any(|platform| line.contains(platform))
        {
            2
        } else {
            1
        }
    });
    order
        .into_iter()
        .take(NOTES)
        .map(|line| plain_note(line))
        .collect()
}

/// 去掉 CHANGELOG 条目里的 Markdown 粗体与行内代码标记，太长的截短，只留纯文本给界面展示。
fn plain_note(line: &str) -> String {
    let plain = line.replace("**", "").replace('`', "");
    if plain.chars().count() <= NOTE_CHARS {
        return plain;
    }
    let mut short: String = plain.chars().take(NOTE_CHARS).collect();
    short.push('…');
    short
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "qingjian-android-update-{name}-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn notes_about_the_phone_come_first() {
        let notes = [
            "Windows：一",
            "本版社区贡献：某人（Android 某项）",
            "二",
            "三（macOS）",
            "Android：四",
            "五",
            "六",
        ]
        .map(str::to_owned);
        assert_eq!(phone_notes(&notes), ["Android：四", "二", "五"]);
    }

    #[test]
    fn long_notes_are_cut_on_the_phone() {
        assert_eq!(plain_note("**修**：`v` 模式"), "修：v 模式");
        let long = plain_note(&"字".repeat(200));
        assert_eq!(long.chars().count(), NOTE_CHARS + 1);
        assert!(long.ends_with('…'));
    }

    #[test]
    fn status_filters_channel_auto_check_and_dev_builds() {
        let dir = temp_dir("filters");
        let saved = UpdateState {
            checked_at: u64::MAX / 2,
            channel: Some(Channel::Beta),
            available: Some(Available {
                version: "0.4.3-beta.1".to_owned(),
                channel: "beta".to_owned(),
                date: "2026-12-24".to_owned(),
                notes: vec!["**Android**：支持检查更新".to_owned()],
                url: "https://github.com/qingjian-team/qingjian/releases/download/android-v0.4.3-beta.1/qingjian-0.4.3-beta.1-android-arm64.apk".to_owned(),
                mirrors: vec![Mirror {
                    name: "夸克网盘".to_owned(),
                    url: "https://pan.quark.cn/s/demo".to_owned(),
                }],
            }),
        };
        saved.save(&state_path(&dir)).unwrap();

        // 正式版渠道隐藏测试版，且因上次查的是 beta 需要重查
        let stable = update_status(&dir, "0.4.2", true, "stable");
        assert!(!stable.dev);
        assert!(stable.due);
        assert!(stable.available.is_none());
        assert!(stable.passive_available.is_none());

        // 测试版渠道可见，且去掉 Markdown 粗体标记
        let beta = update_status(&dir, "0.4.2", true, "beta");
        assert!(!beta.due);
        let info = beta.available.as_ref().unwrap();
        assert_eq!(info.version, "0.4.3-beta.1");
        assert_eq!(info.notes, ["Android：支持检查更新"]);
        assert!(info.url.ends_with(".apk"));
        assert_eq!(info.mirrors.len(), 1);
        assert!(beta.passive_available.is_some());

        // 关闭自动检查：首页被动提示消失，关于页手动结果仍保留
        let manual_only = update_status(&dir, "0.4.2", false, "beta");
        assert!(!manual_only.due);
        assert!(manual_only.available.is_some());
        assert!(manual_only.passive_available.is_none());

        // 升到新版后旧提示自动消失
        let upgraded = update_status(&dir, "0.4.3", true, "beta");
        assert!(upgraded.available.is_none());

        // 开发版不提示也不触发自动检查
        let dev = update_status(&dir, "0.4.2-dev-1a2b3c4", true, "beta");
        assert!(dev.dev);
        assert!(!dev.due);
        assert!(dev.available.is_none());

        let _ = std::fs::remove_dir_all(&dir);
    }
}
