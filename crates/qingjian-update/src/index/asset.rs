use qingjian_download::Package;
use serde::Deserialize;

/// 一个安装包：记录适用平台、CPU 与下载地址。
#[derive(Debug, Clone, Deserialize)]
pub struct Asset {
    pub platform: String,

    /// `arm64` / `x86_64`；0.1.3 之前的索引没有这个字段。
    #[serde(default)]
    pub cpu: String,

    /// 安装包的直接下载链接（GitHub Release 附件地址）；旧索引或测试里可能缺省为空。
    #[serde(default)]
    pub url: String,

    /// 内容相同的备用下载地址（GitLab 上的同一个包）。
    #[serde(default)]
    pub mirror_urls: Vec<String>,

    #[serde(default)]
    pub file: String,

    #[serde(default)]
    pub size: u64,

    #[serde(default)]
    pub sha256: String,
}

impl Asset {
    /// 能在程序里直接下的安装包；大小、校验值不全的旧条目为 `None`，只能去下载页。
    pub(super) fn package(&self) -> Option<Package> {
        let package = Package {
            file: self.file.clone(),
            size: self.size,
            sha256: self.sha256.clone(),
            urls: std::iter::once(&self.url)
                .chain(&self.mirror_urls)
                .filter(|url| url.starts_with("https://"))
                .cloned()
                .collect(),
        };
        package.usable().then_some(package)
    }
}
