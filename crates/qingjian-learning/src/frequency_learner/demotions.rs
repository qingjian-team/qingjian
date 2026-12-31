//! 降权表：用户在候选菜单里对某个输入串下的某个词点「降权」，之后这个输入串下它往后挪几格。

use super::*;

impl FrequencyLearner {
    /// 降权表与词频文件同目录。
    pub(super) fn demoted_path(frequency_path: &Path) -> PathBuf {
        frequency_path.with_file_name(USER_DEMOTED_FILE)
    }

    /// 降权表记录日期侧车文件与词频文件同目录。
    pub(super) fn demoted_days_path(frequency_path: &Path) -> PathBuf {
        frequency_path.with_file_name(USER_DEMOTED_DAYS_FILE)
    }

    /// 从侧车文件 `输入串\t词\t天数` 读最近一次降权日期。
    pub(super) fn load_demoted_days(&mut self, source: &str) {
        for line in data_lines(source) {
            let mut fields = line.split('\t');
            let (Some(input), Some(text), Some(day)) =
                (fields.next(), fields.next(), fields.next())
            else {
                continue;
            };
            let Ok(day) = day.trim().parse::<u64>() else {
                continue;
            };
            if self
                .demoted
                .get(input)
                .is_some_and(|texts| texts.contains_key(text))
            {
                self.demoted_days
                    .insert((input.to_owned(), text.to_owned()), day);
            }
        }
    }

    /// 从 `输入串\t词\t次数` 读降权表，返回跳过的坏行数。
    pub(super) fn load_demoted(&mut self, source: &str) -> usize {
        let mut skipped = 0;
        for line in data_lines(source) {
            let Some((input, text, count)) = parse_counted_pair(line) else {
                skipped += 1;
                continue;
            };
            if count > 0 {
                self.demoted
                    .entry(input.to_owned())
                    .or_default()
                    .insert(text.to_owned(), count.min(MAX_DEMOTION));
            }
        }
        skipped
    }

    pub(super) fn save_demoted_to(
        &mut self,
        path: &Path,
        out: &mut Output,
    ) -> Result<(), LearningError> {
        let mut rows: Vec<(&String, &String, &u32)> = self
            .demoted
            .iter()
            .flat_map(|(input, texts)| texts.iter().map(move |(text, count)| (input, text, count)))
            .collect();
        rows.sort();
        out.write(path, |file| {
            writeln!(file, "# 青简候选降权：输入串\t词\t降了几次")?;
            for (input, text, count) in rows {
                writeln!(file, "{input}\t{text}\t{count}")?;
            }
            Ok(())
        })?;
        let mut day_rows: Vec<(&String, &String, u64)> = self
            .demoted_days
            .iter()
            .filter(|((input, text), _)| {
                self.demoted
                    .get(input)
                    .is_some_and(|texts| texts.contains_key(text))
            })
            .map(|((input, text), &day)| (input, text, day))
            .collect();
        day_rows.sort();
        let days_path = Self::demoted_days_path(path);
        out.write(&days_path, |file| {
            writeln!(file, "# 青简候选降权日期：输入串\t词\t天数（unix 天）")?;
            for (input, text, day) in day_rows {
                writeln!(file, "{input}\t{text}\t{day}")?;
            }
            Ok(())
        })?;
        self.demoted_dirty = false;
        Ok(())
    }

    /// 降权表里有几条 (输入串, 词)。
    pub fn demoted_count(&self) -> usize {
        self.demoted.values().map(HashMap::len).sum()
    }
}
