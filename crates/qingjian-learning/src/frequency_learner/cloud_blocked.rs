//! 云联想屏蔽表：用户在候选条或菜单里主动删除的云端词句，后续云联想返回同文时直接过滤（issue #1331）。

use super::*;

impl FrequencyLearner {
    /// 云联想屏蔽表与词频文件同目录。
    pub(super) fn cloud_blocked_path(frequency_path: &Path) -> PathBuf {
        frequency_path.with_file_name(USER_CLOUD_BLOCKED_FILE)
    }

    /// 逐行读取屏蔽词句，忽略空行与 `#` 注释。
    pub(super) fn load_cloud_blocked(&mut self, source: &str) {
        for line in data_lines(source) {
            self.cloud_blocked.insert(line.to_owned());
        }
    }

    pub(super) fn save_cloud_blocked_to(&mut self, path: &Path) -> Result<(), LearningError> {
        write_atomic(path, |file| {
            writeln!(file, "# 青简云联想屏蔽表：每行一条，后续云联想不再推荐")?;
            for text in &self.cloud_blocked {
                writeln!(file, "{text}")?;
            }
            Ok(())
        })?;
        self.cloud_blocked_dirty = false;
        Ok(())
    }

    /// 云联想屏蔽表里有几条。
    pub fn cloud_blocked_count(&self) -> usize {
        self.cloud_blocked.len()
    }
}
