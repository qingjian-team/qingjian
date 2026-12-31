//! 云联想屏蔽表：用户在候选条或菜单里主动删除的云端词句，后续云联想返回同文时直接过滤（issue #1331）。

use super::*;

impl FrequencyLearner {
    /// 云联想屏蔽表与词频文件同目录。
    pub(super) fn cloud_blocked_path(frequency_path: &Path) -> PathBuf {
        frequency_path.with_file_name(USER_CLOUD_BLOCKED_FILE)
    }

    /// 云联想屏蔽日期侧车文件与词频文件同目录。
    pub(super) fn cloud_blocked_days_path(frequency_path: &Path) -> PathBuf {
        frequency_path.with_file_name(USER_CLOUD_BLOCKED_DAYS_FILE)
    }

    /// 从侧车文件 `词句\t天数` 读删除日期。
    pub(super) fn load_cloud_blocked_days(&mut self, source: &str) {
        for line in data_lines(source) {
            if let Some((text, day)) = line.split_once('\t')
                && let Ok(day) = day.trim().parse::<u64>()
                && self.cloud_blocked.contains(text)
            {
                self.cloud_blocked_days.insert(text.to_owned(), day);
            }
        }
    }

    /// 逐行读取屏蔽词句，忽略空行与 `#` 注释。
    pub(super) fn load_cloud_blocked(&mut self, source: &str) {
        for line in data_lines(source) {
            self.cloud_blocked.insert(line.to_owned());
        }
    }

    pub(super) fn save_cloud_blocked_to(
        &mut self,
        path: &Path,
        out: &mut Output,
    ) -> Result<(), LearningError> {
        out.write(path, |file| {
            writeln!(file, "# 青简云联想屏蔽表：每行一条，后续云联想不再推荐")?;
            for text in &self.cloud_blocked {
                writeln!(file, "{text}")?;
            }
            Ok(())
        })?;
        let mut day_rows: Vec<(&String, u64)> = self
            .cloud_blocked_days
            .iter()
            .filter(|(text, _)| self.cloud_blocked.contains(*text))
            .map(|(text, &day)| (text, day))
            .collect();
        day_rows.sort();
        let days_path = Self::cloud_blocked_days_path(path);
        out.write(&days_path, |file| {
            writeln!(file, "# 青简云联想屏蔽日期：词句\t天数（unix 天）")?;
            for (text, day) in day_rows {
                writeln!(file, "{text}\t{day}")?;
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
