//! 随包语言模型文件的定位与打开。

use std::path::{Path, PathBuf};
use std::sync::Arc;

use super::{BIGRAM_FILE, LoadedLanguageModel, ZHANGJU_FULL_FILE, ZHANGJU_LITE_FILE};
use crate::{BigramModel, LmError, TrigramModel};

/// 定位到的语言模型文件。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LanguageModelFiles {
    /// 词级三元语言模型（`.qjm` 容器或裸 `.ngram`）。
    Trigram(PathBuf),

    /// 旧版二元语言模型 `.qj` 容器。
    Bigram(PathBuf),

    /// 开发期导出的二元语言模型两张 TSV。
    BigramTsv { unigram: PathBuf, bigram: PathBuf },
}

impl LanguageModelFiles {
    /// 桌面端与 CLI 默认查找：`zhangju-full.qjm` → `zhangju-lite.qjm` → `lm.qj` → 两张 TSV。
    pub fn find(dir: &Path) -> Option<Self> {
        Self::find_with_order(dir, &[ZHANGJU_FULL_FILE, ZHANGJU_LITE_FILE])
    }

    /// 移动端查找：`zhangju-lite.qjm` → `zhangju-full.qjm` → `lm.qj` → 两张 TSV。
    pub fn find_lite(dir: &Path) -> Option<Self> {
        Self::find_with_order(dir, &[ZHANGJU_LITE_FILE, ZHANGJU_FULL_FILE])
    }

    /// 只找旧版二元模型（`lm.qj` → 两张 TSV），供 CLI 显式指定 `--ngram` 且目录里仍有旧二元模型时插值。
    pub fn find_bigram(dir: &Path) -> Option<Self> {
        let packed = dir.join(BIGRAM_FILE);
        if packed.is_file() {
            return Some(Self::Bigram(packed));
        }
        let unigram = dir.join("lm-unigram.tsv");
        let bigram = dir.join("lm-bigram.tsv");
        (unigram.is_file() && bigram.is_file()).then_some(Self::BigramTsv { unigram, bigram })
    }

    fn find_with_order(dir: &Path, trigram_names: &[&str]) -> Option<Self> {
        for name in trigram_names {
            let path = dir.join(name);
            if path.is_file() {
                return Some(Self::Trigram(path));
            }
        }
        Self::find_bigram(dir)
    }

    /// 按文件类型打开模型（`.qjm` / `.qj` 零拷贝映射，TSV 现场解析）。
    pub fn load(&self) -> Result<LoadedLanguageModel, LmError> {
        match self {
            Self::Trigram(path) => Ok(LoadedLanguageModel::Trigram(Arc::new(TrigramModel::open(
                path,
            )?))),
            Self::Bigram(path) => Ok(LoadedLanguageModel::Bigram(Box::new(
                BigramModel::from_path(path)?,
            ))),
            Self::BigramTsv { unigram, bigram } => Ok(LoadedLanguageModel::Bigram(Box::new(
                BigramModel::from_paths(unigram, bigram)?,
            ))),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct TempDir(PathBuf);

    impl TempDir {
        fn new(name: &str) -> Self {
            let path = std::env::temp_dir().join(format!(
                "qingjian-lm-bundled-{name}-{}-{:?}",
                std::process::id(),
                std::thread::current().id()
            ));
            let _ = std::fs::remove_dir_all(&path);
            std::fs::create_dir_all(&path).unwrap();
            Self(path)
        }

        fn touch(&self, name: &str) -> PathBuf {
            let path = self.0.join(name);
            std::fs::write(&path, b"").unwrap();
            path
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn desktop_find_prefers_full_then_lite_then_bigram() {
        let dir = TempDir::new("desktop");
        assert_eq!(LanguageModelFiles::find(&dir.0), None);

        let u = dir.touch("lm-unigram.tsv");
        let b = dir.touch("lm-bigram.tsv");
        assert_eq!(
            LanguageModelFiles::find(&dir.0),
            Some(LanguageModelFiles::BigramTsv {
                unigram: u,
                bigram: b
            })
        );

        let lm = dir.touch(BIGRAM_FILE);
        assert_eq!(
            LanguageModelFiles::find(&dir.0),
            Some(LanguageModelFiles::Bigram(lm))
        );

        let lite = dir.touch(ZHANGJU_LITE_FILE);
        assert_eq!(
            LanguageModelFiles::find(&dir.0),
            Some(LanguageModelFiles::Trigram(lite))
        );

        let full = dir.touch(ZHANGJU_FULL_FILE);
        assert_eq!(
            LanguageModelFiles::find(&dir.0),
            Some(LanguageModelFiles::Trigram(full))
        );
    }

    #[test]
    fn mobile_find_prefers_lite_over_full() {
        let dir = TempDir::new("mobile");
        let full = dir.touch(ZHANGJU_FULL_FILE);
        assert_eq!(
            LanguageModelFiles::find_lite(&dir.0),
            Some(LanguageModelFiles::Trigram(full))
        );

        let lite = dir.touch(ZHANGJU_LITE_FILE);
        assert_eq!(
            LanguageModelFiles::find_lite(&dir.0),
            Some(LanguageModelFiles::Trigram(lite))
        );
    }
}
