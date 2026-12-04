//! `index.json` 本身：清单格式版本与各个模型。

use qingjian_download::DownloadError;
use serde::Deserialize;

use super::ModelEntry;

/// 这一版输入法读得懂的清单格式；模型仓库改了清单的写法就加一，旧输入法提示更新。
const INDEX_FORMAT: u32 = 1;

#[derive(Debug, Deserialize)]
pub(super) struct IndexFile {
    format: u32,

    models: Vec<ModelEntry>,
}

impl IndexFile {
    pub(super) fn parse(bytes: &[u8]) -> Result<Vec<ModelEntry>, DownloadError> {
        let file: Self = serde_json::from_slice(bytes)
            .map_err(|error| DownloadError::BadIndex(error.to_string()))?;
        if file.format != INDEX_FORMAT {
            return Err(DownloadError::IndexTooNew);
        }
        Ok(file.models.into_iter().filter(ModelEntry::listed).collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use qingjian_download::Install;

    const TEXT: &str = r#"{
  "format": 1,
  "models": [
    {"id": "zhiyi", "name": "知意 1.4V2-Long-L12", "engine": "zhiyi", "engine_format": 1, "version": "1.0.0",
     "license": "Apache-2.0", "recommended": true,
     "variants": [{"runtime": "candle", "tag": "zhiyi-v1.0.0", "archive_dir": "zhiyi", "bytes": 10},
                  {"runtime": "onnx", "tag": "zhiyi-onnx-v1.0.0", "archive_dir": "zhiyi-onnx", "bytes": 5}]},
    {"id": "zhiyi-next", "name": "以后的结构", "engine": "zhiyi", "engine_format": 99, "version": "1.0.0",
     "license": "Apache-2.0", "deprecated": false, "unknown_field": 1,
     "variants": [{"runtime": "candle", "tag": "t", "archive_dir": "a", "bytes": 1},
                  {"runtime": "onnx", "tag": "t", "archive_dir": "a", "bytes": 1}]},
    {"id": "later", "name": "以后的引擎", "engine": "something", "engine_format": 1, "version": "1.0.0",
     "license": "MIT", "variants": [{"runtime": "candle", "tag": "t", "archive_dir": "a", "bytes": 1}]},
    {"id": "gpu-only", "name": "只有别的运行方式", "engine": "zhiyi", "engine_format": 1, "version": "1.0.0",
     "license": "MIT", "variants": [{"runtime": "tensorrt", "tag": "t", "archive_dir": "a", "bytes": 1}]},
    {"id": "../escape", "name": "坏 id", "engine": "zhiyi", "engine_format": 1, "version": "1.0.0",
     "license": "MIT", "variants": [{"runtime": "candle", "tag": "t", "archive_dir": "a", "bytes": 1},
                                    {"runtime": "onnx", "tag": "t", "archive_dir": "a", "bytes": 1}]}
  ]
}"#;

    #[test]
    fn keeps_models_this_app_can_list() {
        let models = IndexFile::parse(TEXT.as_bytes()).unwrap();
        let ids: Vec<&str> = models.iter().map(|entry| entry.id.as_str()).collect();
        assert_eq!(ids, ["zhiyi", "zhiyi-next"]);
        assert!(models[0].recommended && !models[0].needs_newer_app());
        assert!(models[1].needs_newer_app());
    }

    #[test]
    fn picks_the_package_for_this_platform_and_installs_under_the_id() {
        let models = IndexFile::parse(TEXT.as_bytes()).unwrap();
        let target = models[0].target().unwrap();
        let (tag, archive_dir, bytes) = if cfg!(windows) {
            ("zhiyi-onnx-v1.0.0", "zhiyi-onnx", 5)
        } else {
            ("zhiyi-v1.0.0", "zhiyi", 10)
        };
        assert_eq!(target.tag, tag);
        assert_eq!(models[0].bytes(), bytes);
        assert_eq!(
            target.install,
            Install::Archive {
                archive_dir: archive_dir.to_owned(),
                install_dir: "models/zhiyi".to_owned(),
            }
        );
    }

    #[test]
    fn refuses_a_newer_index_format() {
        assert!(IndexFile::parse(br#"{"format": 2, "models": []}"#).is_err());
    }

    #[test]
    fn lists_safetensors_only_v3_zhiyi_models_on_every_platform() {
        let json = r#"{
  "format": 1,
  "models": [
    {"id": "zhiyi-flash", "name": "知意 ml-flash", "engine": "zhiyi", "engine_format": 3, "version": "1.0.0",
     "license": "Apache-2.0",
     "variants": [{"runtime": "candle", "tag": "zhiyi-flash-v1.0.0", "archive_dir": "zhiyi-flash", "bytes": 42}]}
  ]
}"#;
        let models = IndexFile::parse(json.as_bytes()).unwrap();
        assert_eq!(models.len(), 1);
        assert!(!models[0].needs_newer_app());
        assert_eq!(models[0].bytes(), 42);
    }

    #[test]
    fn lists_future_format_even_with_unrecognized_runtime() {
        let json = r#"{
  "format": 1,
  "models": [
    {"id": "zhiyi-future", "name": "下一代知意", "engine": "zhiyi", "engine_format": 99, "version": "2027-01-01",
     "license": "Apache-2.0",
     "variants": [{"runtime": "future_rt", "tag": "zhiyi-future-2027-01-01", "archive_dir": "zhiyi/future", "bytes": 123}]}
  ]
}"#;
        let models = IndexFile::parse(json.as_bytes()).unwrap();
        assert_eq!(models.len(), 1);
        assert!(models[0].needs_newer_app());
        assert_eq!(models[0].bytes(), 123);
    }

    #[test]
    fn detects_outdated_models_by_release_tag() {
        let json = r#"{
  "format": 1,
  "models": [
    {"id": "hanzhang-tongbian", "name": "含章 通变", "engine": "hanzhang", "engine_format": 2, "version": "2026-11-20",
     "license": "GPL-3.0-or-later",
     "variants": [{"runtime": "candle", "tag": "hanzhang-tongbian-2026-11-20", "archive_dir": "hanzhang/tongbian", "bytes": 42}]},
    {"id": "zhiyi", "name": "旧知意", "engine": "zhiyi", "engine_format": 1, "version": "1.0.0",
     "license": "Apache-2.0", "deprecated": true,
     "variants": [{"runtime": "candle", "tag": "zhiyi-v1.0.0", "archive_dir": "zhiyi", "bytes": 10},
                  {"runtime": "onnx", "tag": "zhiyi-onnx-v1.0.0", "archive_dir": "zhiyi-onnx", "bytes": 5}]}
  ]
}"#;
        let models = IndexFile::parse(json.as_bytes()).unwrap();
        let root = std::env::temp_dir().join(format!(
            "qingjian-settings-model-outdated-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&root);

        let tongbian = &models[0];
        let legacy = &models[1];

        // 未安装时不算过期
        assert!(!tongbian.outdated_in(&root));

        // 模拟老版本已装（无 .release-tag）
        let tb_dir = tongbian.install_path(&root);
        std::fs::create_dir_all(&tb_dir).unwrap();
        assert!(tongbian.outdated_in(&root));

        // 弃用模型即使无 .release-tag 也不提示更新
        let legacy_dir = legacy.install_path(&root);
        std::fs::create_dir_all(&legacy_dir).unwrap();
        assert!(!legacy.outdated_in(&root));

        // 写入旧 tag 仍提示更新
        let tag_file = tb_dir.join(qingjian_download::RELEASE_TAG_FILE);
        std::fs::write(&tag_file, "hanzhang-tongbian-v1.0.0").unwrap();
        assert!(tongbian.outdated_in(&root));

        // 写入匹配当前清单的 tag 后不再提示更新
        std::fs::write(&tag_file, "hanzhang-tongbian-2026-11-20\n").unwrap();
        assert!(!tongbian.outdated_in(&root));

        let _ = std::fs::remove_dir_all(&root);
    }
}
