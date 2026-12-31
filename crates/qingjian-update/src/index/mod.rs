mod asset;
mod fetch;
mod release;
mod signature;

pub use asset::Asset;
pub(crate) use fetch::fetch_index;
pub use release::{Mirror, Release};
pub use signature::{PUBLIC_KEYS, verify};

use serde::Deserialize;

use crate::{Available, Channel, Target, UpdateError, Version};

/// 认得的索引格式版本；发版侧改了已有字段的含义才会加一，见到别的号就不读。
pub const SCHEMA_VERSION: u32 = 1;

/// 版本索引 `releases.json`，只取检查更新用得着的字段。
#[derive(Debug, Clone, Deserialize)]
pub struct Index {
    pub schema_version: u32,

    /// 从新到旧。
    pub releases: Vec<Release>,
}

impl Index {
    /// 解析已经验过签名的索引。
    pub fn parse(bytes: &[u8]) -> Result<Self, UpdateError> {
        let index: Self = serde_json::from_slice(bytes)?;
        if index.schema_version != SCHEMA_VERSION {
            return Err(UpdateError::UnsupportedSchema(index.schema_version));
        }
        Ok(index)
    }

    /// 比 `current` 新、渠道里看得到、有这台机器安装包的版本里最新的那个。
    pub fn newest(
        &self,
        current: &Version,
        target: Target,
        channel: impl Into<Channel>,
    ) -> Option<Available> {
        let channel = channel.into();
        self.releases
            .iter()
            .filter(|release| channel.includes(&release.channel))
            .filter_map(|release| {
                let asset = release
                    .assets
                    .iter()
                    .find(|asset| asset.platform == target.platform && asset.cpu == target.cpu)?;
                let version = Version::parse(&release.version)?;
                (version > *current).then_some((version, release, asset))
            })
            .max_by(|(left, ..), (right, ..)| left.cmp(right))
            .map(|(_, release, asset)| Available {
                version: release.version.clone(),
                channel: release.channel.clone(),
                date: release.date.clone(),
                notes: release.notes.clone(),
                url: asset.url.clone(),
                package: asset.package(),
                mirrors: release.mirrors.clone(),
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MAC: Target = Target {
        platform: "macos",
        cpu: "arm64",
    };
    const WINDOWS: Target = Target {
        platform: "windows",
        cpu: "x86_64",
    };

    fn index() -> Index {
        Index::parse(
            br#"{
              "schema_version": 1,
              "releases": [
                {"version": "0.1.5-beta.1", "channel": "beta", "assets": [{"platform": "macos", "cpu": "arm64"}]},
                {"version": "0.1.4", "channel": "stable", "date": "2026-10-01", "notes": ["a"],
                 "assets": [{"platform": "macos", "cpu": "arm64"}, {"platform": "macos", "cpu": "x86_64"}]},
                {"version": "0.1.4", "channel": "stable", "assets": [{"platform": "windows", "cpu": "x86_64"}]},
                {"version": "0.1.3", "channel": "stable", "assets": [{"platform": "macos", "cpu": "arm64"}]}
              ]
            }"#,
        )
        .unwrap()
    }

    fn newest(current: &str, target: Target, channel: Channel) -> Option<String> {
        index()
            .newest(&Version::parse(current).unwrap(), target, channel)
            .map(|available| available.version)
    }

    #[test]
    fn stable_channel_skips_prereleases() {
        assert_eq!(
            newest("0.1.3", MAC, Channel::Stable).as_deref(),
            Some("0.1.4")
        );
        assert_eq!(newest("0.1.4", MAC, Channel::Stable), None);
    }

    #[test]
    fn beta_channel_takes_the_newest_of_both() {
        assert_eq!(
            newest("0.1.3", MAC, Channel::Beta).as_deref(),
            Some("0.1.5-beta.1")
        );
        // 测试版用户在正式版出来后升到正式版
        assert_eq!(
            newest("0.1.4-beta.2", WINDOWS, Channel::Beta).as_deref(),
            Some("0.1.4")
        );
    }

    #[test]
    fn only_releases_with_a_package_for_this_machine_count() {
        // 0.1.5-beta.1 只发了 macOS
        assert_eq!(newest("0.1.4", WINDOWS, Channel::Beta), None);
    }

    #[test]
    fn android_release_carries_apk_url_and_mirrors() {
        let index = Index::parse(
            r#"{
              "schema_version": 1,
              "releases": [
                {
                  "version": "0.4.3-beta.1",
                  "channel": "beta",
                  "date": "2026-12-24",
                  "notes": ["Android：支持检查更新"],
                  "mirrors": [{"name": "夸克网盘", "url": "https://pan.quark.cn/s/demo"}],
                  "assets": [{"platform": "android", "cpu": "arm64", "url": "https://github.com/qingjian-team/qingjian/releases/download/android-v0.4.3-beta.1/qingjian-0.4.3-beta.1-android-arm64.apk"}]
                }
              ]
            }"#
            .as_bytes(),
        )
        .unwrap();
        let android = Target {
            platform: "android",
            cpu: "arm64",
        };
        assert_eq!(
            index.newest(&Version::parse("0.4.2").unwrap(), android, Channel::Stable),
            None
        );
        let found = index
            .newest(&Version::parse("0.4.2").unwrap(), android, Channel::Beta)
            .unwrap();
        assert_eq!(found.version, "0.4.3-beta.1");
        assert!(found.url.ends_with(".apk"));
        assert_eq!(found.mirrors.len(), 1);
        assert_eq!(found.mirrors[0].name, "夸克网盘");
    }

    #[test]
    fn a_complete_entry_can_be_downloaded_in_the_app() {
        let sha256 = "a".repeat(64);
        let index = |asset: &str| {
            Index::parse(
                format!(
                    r#"{{"schema_version": 1, "releases": [{{"version": "0.4.3", "channel": "stable",
                      "assets": [{{"platform": "macos", "cpu": "arm64", {asset}}}]}}]}}"#
                )
                .as_bytes(),
            )
            .unwrap()
            .newest(&Version::parse("0.4.2").unwrap(), MAC, Channel::Stable)
            .unwrap()
            .package
        };
        let full = format!(
            r#""file": "qingjian-0.4.3-macos-arm64.pkg", "size": 5, "sha256": "{sha256}",
               "url": "https://github.com/a.pkg", "mirror_urls": ["https://gitlab.com/a.pkg", "http://plain.example/a.pkg"]"#
        );
        // 明文地址不用
        assert_eq!(
            index(&full).unwrap().urls,
            ["https://github.com/a.pkg", "https://gitlab.com/a.pkg"]
        );
        // 没有校验值的旧条目只能去下载页
        assert!(
            index(r#""file": "a.pkg", "size": 5, "url": "https://github.com/a.pkg""#).is_none()
        );
    }

    #[test]
    fn unknown_schema_is_rejected() {
        let error = Index::parse(br#"{"schema_version": 2, "releases": []}"#).unwrap_err();
        assert!(matches!(error, UpdateError::UnsupportedSchema(2)));
    }
}
