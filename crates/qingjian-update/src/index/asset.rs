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
}
