//! 随包语言模型文件的定位与打开。

use std::path::{Path, PathBuf};
use std::sync::Arc;

use super::{ZHANGJU_FULL_FILE, ZHANGJU_LITE_FILE};
use crate::{LmError, TrigramModel};

/// 定位到的三元语言模型文件（`.qjm` 容器或裸 `.ngram`）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LanguageModelFiles(PathBuf);

impl LanguageModelFiles {
    /// 桌面端与 CLI 默认查找：`zhangju-full.qjm` → `zhangju-lite.qjm`。
    pub fn find(dir: &Path) -> Option<Self> {
        Self::find_with_order(dir, &[ZHANGJU_FULL_FILE, ZHANGJU_LITE_FILE])
    }

    /// 移动端查找：`zhangju-lite.qjm` → `zhangju-full.qjm`。
    pub fn find_lite(dir: &Path) -> Option<Self> {
        Self::find_with_order(dir, &[ZHANGJU_LITE_FILE, ZHANGJU_FULL_FILE])
    }

    fn find_with_order(dir: &Path, names: &[&str]) -> Option<Self> {
        names
            .iter()
            .map(|name| dir.join(name))
            .find(|path| path.is_file())
            .map(Self)
    }

    /// 模型文件路径。
    pub fn path(&self) -> &Path {
        &self.0
    }

    /// 零拷贝映射打开模型；同一份既挂整句词图也挂选词重排，所以给 `Arc`。
    pub fn load(&self) -> Result<Arc<TrigramModel>, LmError> {
        TrigramModel::open(&self.0).map(Arc::new)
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

    /// 目录里只有旧二元模型（`lm.qj` 与两张 TSV）时算没有模型。
    #[test]
    fn desktop_find_prefers_full_then_lite() {
        let dir = TempDir::new("desktop");
        dir.touch("lm.qj");
        dir.touch("lm-unigram.tsv");
        dir.touch("lm-bigram.tsv");
        assert_eq!(LanguageModelFiles::find(&dir.0), None);

        let lite = dir.touch(ZHANGJU_LITE_FILE);
        assert_eq!(
            LanguageModelFiles::find(&dir.0),
            Some(LanguageModelFiles(lite))
        );

        let full = dir.touch(ZHANGJU_FULL_FILE);
        assert_eq!(
            LanguageModelFiles::find(&dir.0),
            Some(LanguageModelFiles(full))
        );
    }

    #[test]
    fn mobile_find_prefers_lite_over_full() {
        let dir = TempDir::new("mobile");
        let full = dir.touch(ZHANGJU_FULL_FILE);
        assert_eq!(
            LanguageModelFiles::find_lite(&dir.0),
            Some(LanguageModelFiles(full))
        );

        let lite = dir.touch(ZHANGJU_LITE_FILE);
        assert_eq!(
            LanguageModelFiles::find_lite(&dir.0),
            Some(LanguageModelFiles(lite))
        );
    }
}
