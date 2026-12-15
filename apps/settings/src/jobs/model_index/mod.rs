//! 模型仓库的清单 `index.json`，缓存成 `model-index.json`；怎么取见 [`qingjian_download::RemoteIndex`]。
//! 从没取到过、也没有缓存时（第一次打开就没网）用随程序带的 `builtin.json`：模型仓库清单的一份拷贝，装过的模型照样列得出来、能开关。

mod entry;
mod index_file;

pub use entry::{Engine, ModelEntry};

use qingjian_download::{DownloadError, Listing, RemoteIndex, Repo};

pub type ModelIndex = RemoteIndex<ModelEntry>;

impl Listing for ModelEntry {
    const REPO: Repo = Repo::Models;

    const CACHE_FILE: &'static str = "model-index.json";

    const WHAT: &'static str = "models";

    fn parse(bytes: &[u8]) -> Result<Vec<Self>, DownloadError> {
        index_file::IndexFile::parse(bytes)
    }

    fn id(&self) -> &str {
        &self.id
    }

    fn fallback() -> Vec<Self> {
        Self::parse(include_bytes!("builtin.json")).unwrap_or_default()
    }

    /// 缓存若缺少随包兜底中的非弃用模型，或同名模型的格式/版本落后于随包兜底，升级后离线时先用随包兜底。
    fn prefer_cache(cached: &[Self], fallback: &[Self]) -> bool {
        for expected in fallback.iter().filter(|entry| !entry.deprecated) {
            let Some(found) = cached.iter().find(|entry| entry.id == expected.id) else {
                return false;
            };
            if found.engine_format() < expected.engine_format() {
                return false;
            }
            if found.engine_format() == expected.engine_format()
                && version_lt(&found.version, &expected.version)
            {
                return false;
            }
        }
        true
    }
}

/// 按数字段比较版本号（兼容 `1.0.0` 与 `2026-11-20`）；前者严格小于后者返回 `true`。
fn version_lt(a: &str, b: &str) -> bool {
    let parse = |s: &str| -> Vec<u32> {
        s.split(|c: char| !c.is_ascii_digit())
            .filter(|part| !part.is_empty())
            .filter_map(|part| part.parse::<u32>().ok())
            .collect()
    };
    let pa = parse(a);
    let pb = parse(b);
    if !pa.is_empty() && !pb.is_empty() {
        pa < pb
    } else {
        a < b
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builtin_copy_lists_every_model_the_page_offers() {
        let ids: Vec<String> = ModelEntry::fallback()
            .into_iter()
            .map(|entry| entry.id)
            .collect();
        assert_eq!(
            ids,
            [
                "zhiyi-flash",
                "zhiyi-feather",
                "zhiyi-pumpkin",
                "zhiyi",
                "hanzhang-tongbian",
            ]
        );
    }

    #[test]
    fn stale_cache_yields_to_newer_builtin_and_newer_cache_wins() {
        let fallback = ModelEntry::fallback();

        // 模拟老版本只缓存了旧 zhiyi + 旧通变 v1.0.0：应回退用新版 builtin.json
        let old_cache = ModelEntry::parse(
            r#"{
  "format": 1,
  "models": [
    {"id": "zhiyi", "name": "知意 1.4V2-Long-L12", "engine": "zhiyi", "engine_format": 1, "version": "1.0.0",
     "license": "Apache-2.0",
     "variants": [{"runtime": "candle", "tag": "zhiyi-v1.0.0", "archive_dir": "zhiyi", "bytes": 10},
                  {"runtime": "onnx", "tag": "zhiyi-onnx-v1.0.0", "archive_dir": "zhiyi-onnx", "bytes": 5}]},
    {"id": "hanzhang-tongbian", "name": "含章 通变", "engine": "hanzhang", "engine_format": 1, "version": "1.0.0",
     "license": "GPL-3.0-or-later",
     "variants": [{"runtime": "candle", "tag": "hanzhang-tongbian-v1.0.0", "archive_dir": "hanzhang/tongbian", "bytes": 10}]}
  ]
}"#
            .as_bytes(),
        )
        .unwrap();
        assert!(!ModelEntry::prefer_cache(&old_cache, &fallback));

        // 与 builtin 同版或更新的在线缓存应保留
        assert!(ModelEntry::prefer_cache(&fallback, &fallback));
        let mut newer_cache = fallback.clone();
        newer_cache[0].version = "2027-01-15".to_owned();
        assert!(ModelEntry::prefer_cache(&newer_cache, &fallback));

        // 缓存里某个模型版本号落后于 builtin 时也应回退用 builtin
        let mut lagging_cache = fallback.clone();
        lagging_cache[0].version = "2026-11-01".to_owned();
        assert!(!ModelEntry::prefer_cache(&lagging_cache, &fallback));
    }
}
