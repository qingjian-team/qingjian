//! 去哪找本地模型：设置里下载的在 `%LOCALAPPDATA%\Qingjian\downloads\models`，随包的在安装目录。每次加载时现找，下载完不用重启。

use std::path::{Path, PathBuf};

use qingjian_platform::{LocalModel, LocalModelConfig, ModelFilesStamp, model_dir_stamp};

/// 下载的模型目录与随包根。
#[derive(Debug, Clone, Default)]
pub struct ModelDirs {
    /// 下载的模型，一个模型一个子目录。
    pub downloaded: Option<PathBuf>,

    pub bundled_root: PathBuf,
}

/// 这次要加载的模型。
pub(super) enum ModelFiles {
    /// 含章：`.qjm` 或三件套目录。
    Sentence(PathBuf),

    /// 知意 safetensors 版：纯 Rust SIMD 推理（不依赖 `onnxruntime.dll`）。
    Zhiyi { dir: PathBuf },

    /// 知意的 int8 ONNX 旧版：模型目录与 ONNX Runtime 动态库。
    ZhiyiOnnx { dir: PathBuf, runtime: PathBuf },
}

impl ModelDirs {
    /// 选的模型还没下载（或旧 ONNX 版缺运行库）为 `None`：不用模型，不再换成另一个。
    pub(super) fn resolve(&self, wanted: &LocalModelConfig) -> Option<ModelFiles> {
        match wanted.name {
            LocalModel::Zhiyi => self.resolve_zhiyi(wanted),
            LocalModel::Tongbian => {
                let found = find_model(self.downloaded.as_deref(), &self.bundled_root);
                if found.is_none() {
                    tracing::warn!("选了含章·通变但没下载，不用模型");
                }
                found.map(ModelFiles::Sentence)
            }
        }
    }

    /// 配置里选的那一版知意，`models/<id>/`：优先走纯 Rust safetensors，旧包兼容 ONNX。
    fn resolve_zhiyi(&self, wanted: &LocalModelConfig) -> Option<ModelFiles> {
        let Some(downloaded) = self.downloaded.as_deref() else {
            tracing::warn!("zhiyi selected but not downloaded; running without the model");
            return None;
        };
        let dir = wanted.zhiyi_dir(downloaded);
        if dir.join("model.safetensors").is_file() {
            return Some(ModelFiles::Zhiyi { dir });
        }
        if dir.join("laya.int8g.onnx").is_file() {
            return match self.onnx_runtime() {
                Some(runtime) => Some(ModelFiles::ZhiyiOnnx { dir, runtime }),
                None => {
                    tracing::warn!(
                        "onnxruntime.dll not found; legacy ONNX zhiyi unavailable, running without the model"
                    );
                    None
                }
            };
        }
        tracing::warn!("zhiyi selected but not downloaded; running without the model");
        None
    }

    /// 当前启用模型目录的一级文件快照（静默检查，不打日志），用于检测原地更新。
    pub(super) fn stamp(&self, wanted: &LocalModelConfig) -> ModelFilesStamp {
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

    /// 装机时与 exe 同级，开发时是 `build.ps1` 取下来的那份。
    fn onnx_runtime(&self) -> Option<PathBuf> {
        [
            self.bundled_root.join("onnxruntime.dll"),
            self.bundled_root
                .join("target/installer/onnxruntime/onnxruntime.dll"),
        ]
        .into_iter()
        .find(|path| path.is_file())
    }
}

/// 含章·通变：下载的（或自己放的）优先于随包的。含章·知微已下线，它的目录不再找。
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

    #[test]
    fn resolves_safetensors_without_onnx_runtime_and_keeps_onnx_fallback() {
        let root =
            std::env::temp_dir().join(format!("qingjian-win-models-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let downloaded = root.join("models");
        let bundled = root.join("bundled");
        fs::create_dir_all(&bundled).unwrap();

        let st_dir = downloaded.join("zhiyi-flash");
        fs::create_dir_all(&st_dir).unwrap();
        fs::write(st_dir.join("model.safetensors"), b"").unwrap();

        let onnx_dir = downloaded.join("zhiyi-legacy");
        fs::create_dir_all(&onnx_dir).unwrap();
        fs::write(onnx_dir.join("laya.int8g.onnx"), b"").unwrap();

        let dirs = ModelDirs {
            downloaded: Some(downloaded),
            bundled_root: bundled.clone(),
        };

        // 1. safetensors 模型不依赖 onnxruntime.dll
        let mut cfg = LocalModelConfig {
            name: LocalModel::Zhiyi,
            zhiyi_model: "zhiyi-flash".to_owned(),
            ..LocalModelConfig::default()
        };
        assert!(matches!(
            dirs.resolve(&cfg),
            Some(ModelFiles::Zhiyi { ref dir }) if dir == &st_dir
        ));

        // 2. 旧 ONNX 模型缺少 onnxruntime.dll 时返回 None
        cfg.zhiyi_model = "zhiyi-legacy".to_owned();
        assert!(dirs.resolve(&cfg).is_none());

        // 3. 补上 onnxruntime.dll 后旧 ONNX 模型正常走 ZhiyiOnnx
        let dll = bundled.join("onnxruntime.dll");
        fs::write(&dll, b"").unwrap();
        assert!(matches!(
            dirs.resolve(&cfg),
            Some(ModelFiles::ZhiyiOnnx { ref dir, ref runtime }) if dir == &onnx_dir && runtime == &dll
        ));

        let _ = fs::remove_dir_all(&root);
    }
}
