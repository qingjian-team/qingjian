//! 去哪找本地模型：设置里下载的在用户数据目录的 `downloads/models/`，随包的在资源目录。每次加载时现找，下载完不用重启。

use std::path::{Path, PathBuf};

use qingjian_platform::{LocalModel, LocalModelConfig, ModelFilesStamp, model_dir_stamp};

/// 下载的模型目录与随包根。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ModelDirs {
    /// 下载的模型，一个模型一个子目录。
    pub downloaded: Option<PathBuf>,

    /// 随包资源根目录（`data/models/` 在其下）。
    pub bundled_root: PathBuf,
}

/// 这次要加载的模型。
pub(in crate::dispatch) enum ModelFiles {
    /// 含章：`.qjm` 或三件套目录。
    Sentence(PathBuf),

    /// 知意 safetensors 版：纯 Rust SIMD 推理。
    Zhiyi { dir: PathBuf },
}

impl ModelDirs {
    /// 尚未配置过目录（测试里直接 `Router::new` 后再调 `watch_config` 时为真）。
    pub(in crate::dispatch) fn is_empty(&self) -> bool {
        self.downloaded.is_none() && self.bundled_root.as_os_str().is_empty()
    }

    /// 选的模型还没下载为 `None`：不用模型，不再换成另一个。
    pub(in crate::dispatch) fn resolve(&self, wanted: &LocalModelConfig) -> Option<ModelFiles> {
        match wanted.name {
            LocalModel::Zhiyi => self.resolve_zhiyi(wanted),
            LocalModel::Tongbian => {
                let found = find_model(self.downloaded.as_deref(), &self.bundled_root);
                if found.is_none() {
                    tracing::warn!(
                        "hanzhang-tongbian selected but not found; running without local model"
                    );
                }
                found.map(ModelFiles::Sentence)
            }
        }
    }

    /// 配置里选的那一版知意，`models/<id>/`：Linux 仅走纯 Rust safetensors 快路径。
    fn resolve_zhiyi(&self, wanted: &LocalModelConfig) -> Option<ModelFiles> {
        let Some(downloaded) = self.downloaded.as_deref() else {
            tracing::warn!(
                model = %wanted.zhiyi_model,
                "zhiyi selected but downloads dir unavailable; running without local model"
            );
            return None;
        };
        let dir = wanted.zhiyi_dir(downloaded);
        if dir.join("model.safetensors").is_file() {
            return Some(ModelFiles::Zhiyi { dir });
        }
        tracing::warn!(
            model = %wanted.zhiyi_model,
            dir = %dir.display(),
            "zhiyi selected but not downloaded; running without local model"
        );
        None
    }

    /// 当前启用模型目录的一级文件快照（静默检查，不打日志），用于检测原地更新。
    pub(in crate::dispatch) fn stamp(&self, wanted: &LocalModelConfig) -> ModelFilesStamp {
        if !wanted.enabled {
            return Vec::new();
        }
        match wanted.name {
            LocalModel::Zhiyi => self
                .downloaded
                .as_deref()
                .map(|downloaded| model_dir_stamp(&wanted.zhiyi_dir(downloaded)))
                .unwrap_or_default(),
            LocalModel::Tongbian => find_model(self.downloaded.as_deref(), &self.bundled_root)
                .map(|path| model_dir_stamp(&path))
                .unwrap_or_default(),
        }
    }
}

/// 含章·通变：下载的（`downloads/models/`，或自己放的）优先于随包的。含章·知微已下线，它的目录不再找。
pub fn find_model(downloaded: Option<&Path>, bundled_root: &Path) -> Option<PathBuf> {
    let candidates = [
        downloaded.map(|dir| dir.join("hanzhang-tongbian")),
        Some(bundled_root.join("data/models/hanzhang-tongbian")),
    ];
    candidates
        .into_iter()
        .flatten()
        .find_map(|dir| qingjian_neural::find_model(&dir))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn temp_root(tag: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!(
            "qingjian-linux-models-{tag}-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        root
    }

    #[test]
    fn user_tongbian_precedes_bundled_and_zhiwei_is_ignored() {
        let root = temp_root("tongbian");
        let user = root.join("user");
        let bundled = root.join("bundled");

        // 含章·知微已下线：只有它的时候什么都不加载
        let zhiwei = user.join("hanzhang-zhiwei/model.qjm");
        fs::create_dir_all(zhiwei.parent().unwrap()).unwrap();
        fs::write(&zhiwei, b"").unwrap();
        assert_eq!(find_model(Some(&user), &bundled), None);

        let bundled_p2c = bundled.join("data/models/hanzhang-tongbian/model.qjm");
        fs::create_dir_all(bundled_p2c.parent().unwrap()).unwrap();
        fs::write(&bundled_p2c, b"").unwrap();
        assert_eq!(find_model(Some(&user), &bundled), Some(bundled_p2c));

        let user_p2c = user.join("hanzhang-tongbian/model.qjm");
        fs::create_dir_all(user_p2c.parent().unwrap()).unwrap();
        fs::write(&user_p2c, b"").unwrap();
        assert_eq!(find_model(Some(&user), &bundled), Some(user_p2c));
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn resolves_zhiyi_safetensors_and_falls_back_to_none_when_missing() {
        let root = temp_root("zhiyi");
        let downloaded = root.join("models");
        let bundled = root.join("bundled");
        fs::create_dir_all(&bundled).unwrap();

        let flash_dir = downloaded.join("zhiyi-flash");
        fs::create_dir_all(&flash_dir).unwrap();
        fs::write(flash_dir.join("model.safetensors"), b"").unwrap();

        // 仅有 ONNX 文件时 Linux 不加载
        let onnx_dir = downloaded.join("zhiyi-legacy");
        fs::create_dir_all(&onnx_dir).unwrap();
        fs::write(onnx_dir.join("laya.int8g.onnx"), b"").unwrap();

        // 随包通变存在时，选了未下载的知意也不会静默切回通变
        let bundled_p2c = bundled.join("data/models/hanzhang-tongbian/model.qjm");
        fs::create_dir_all(bundled_p2c.parent().unwrap()).unwrap();
        fs::write(&bundled_p2c, b"").unwrap();

        let dirs = ModelDirs {
            downloaded: Some(downloaded),
            bundled_root: bundled,
        };

        let mut cfg = LocalModelConfig {
            enabled: true,
            name: LocalModel::Zhiyi,
            zhiyi_model: "zhiyi-flash".to_owned(),
            ..LocalModelConfig::default()
        };
        assert!(matches!(
            dirs.resolve(&cfg),
            Some(ModelFiles::Zhiyi { ref dir }) if dir == &flash_dir
        ));
        assert!(!dirs.stamp(&cfg).is_empty());

        cfg.zhiyi_model = "zhiyi-legacy".to_owned();
        assert!(dirs.resolve(&cfg).is_none());

        cfg.zhiyi_model = "zhiyi-missing".to_owned();
        assert!(dirs.resolve(&cfg).is_none());
        assert!(dirs.stamp(&cfg).is_empty());

        cfg.name = LocalModel::Tongbian;
        assert!(matches!(
            dirs.resolve(&cfg),
            Some(ModelFiles::Sentence(ref path)) if path == &bundled_p2c
        ));
        assert!(!dirs.stamp(&cfg).is_empty());

        cfg.enabled = false;
        assert!(dirs.stamp(&cfg).is_empty());

        fs::remove_dir_all(&root).unwrap();
    }
}
