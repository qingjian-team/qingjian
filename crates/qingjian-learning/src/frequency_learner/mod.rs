mod archive;
mod clear;
mod cloud_blocked;
mod code_words;
mod decay;
mod demotions;
mod habits;
mod learner_impl;
#[cfg(test)]
mod phrase_tests;
mod saving;
mod sync;
mod tables;

pub use archive::{ImportHabitsDelta, ImportHabitsReport};
pub use habits::{HabitEntry, HabitKey, HabitKind, HabitSnapshot};

use std::cell::Cell;
use std::collections::{BTreeMap, BTreeSet, HashSet};

use decay::{DEFAULT_HALF_LIFE_DAYS, Decay};
use foldhash::HashMap;
use std::path::{Path, PathBuf};

use qingjian_core::sentence::UserNgram;
use qingjian_core::storage::{Output, read_text_lossy};
#[cfg(test)]
use qingjian_core::{Candidate, Learner, sentence::Context};
use qingjian_dictionary::{Dictionary, WordList};

use crate::error::LearningError;

/// 用户词文件名，与词频文件放同一目录；格式与主词库 TSV 相同（`词\t拼音\t词频`）。
const USER_WORDS_FILE: &str = "user-words.tsv";

/// 高意图用户词（用户逐字拼出或显式选云端词）在小词库里的词频。
const USER_WORD_FREQUENCY: u32 = 100;

/// 低意图系统自动造词（整句顺带合成或跨段自动拼词）在小词库里的词频，明显低于高意图用户词与主词库常用词；
/// 落盘在 `user-words.tsv` 第 3 列保持向后兼容，读盘时据此还原层级。
const AUTO_USER_WORD_FREQUENCY: u32 = 20;

/// 低意图系统自动造词被用户显式复用满这么多次后自动转正为高意图用户词。
const AUTO_WORD_PROMOTE_COUNT: u32 = 3;

/// 低意图系统自动造词与偶发新学自造词（未满复用确认次数）的短衰减半衰期（天）：
/// 两周不用即减半，避免一次误学长期盘踞首位；复用确认后回落到 90 天常规半衰期。
const AUTO_WORD_HALF_LIFE_DAYS: f64 = 14.0;

/// 个人 n-gram 文件名，与词频文件同目录：`前词\t后词\t次数`，句首用 `<s>`。
const USER_NGRAM_FILE: &str = "user-ngram.tsv";

/// 按输入串记的选择文件名，与词频文件同目录：`输入串\t词\t次数`。
const USER_CHOICES_FILE: &str = "user-choices.tsv";

/// 候选菜单里降权的词，与词频文件同目录：`输入串\t词\t降了几次`。
const USER_DEMOTED_FILE: &str = "user-demoted.tsv";

/// 用户主动删除的云联想词句，与词频文件同目录：每行一条（issue #1331）。
const USER_CLOUD_BLOCKED_FILE: &str = "user-cloud-blocked.tsv";

/// 一个词在一个输入串下最多降几次。
const MAX_DEMOTION: u32 = 99;

/// 个人英文词表文件名，与词频文件同目录：`词\t次数`（词按最近一次敲的写法存）。
const USER_ENGLISH_FILE: &str = "user-english.tsv";

/// 个人敲错表文件名，与词频文件同目录：`敲的\t要的\t次数`（音节级，接受过的纠正）。
const USER_TYPOS_FILE: &str = "user-typos.tsv";

/// 三张带衰减的表（词频 / 个人英文词 / 敲错表）的最近使用日侧车文件：`词\t天数` 一类。
/// 主表保持旧格式两列 / 三列，旧版本读不到日期列也不会丢行；日期丢了就整份退回文件的修改日。
const USER_DAYS_FILE: &str = "user-days.tsv";
const USER_ENGLISH_DAYS_FILE: &str = "user-english-days.tsv";
const USER_TYPOS_DAYS_FILE: &str = "user-typos-days.tsv";

/// 降权词与已删除云联想的记录日期侧车文件（只用于设置页显示，不参与排序也不衰减；旧记录留空）。
const USER_DEMOTED_DAYS_FILE: &str = "user-demoted-days.tsv";
const USER_CLOUD_BLOCKED_DAYS_FILE: &str = "user-cloud-blocked-days.tsv";

/// 按输入串记的选择最多存多少条 (输入串, 词)，超过就整体减半（忘掉久远的偏好）。
const MAX_CHOICE_ENTRIES: usize = 50_000;

/// 「回车原样上屏过」在选择表里的记法：词那一列写这个标记（尖括号不可能是候选词）。
const RAW_MARK: &str = "<raw>";

/// 内存中的用户词频表。
///
/// 词频、个人英文词与个人敲错表三张表带时间衰减（`Decay`，牛顿冷却）：记录时刷新最近使用日，
/// 查询时按半衰期折算有效次数。衰减只用在排序权重上，记录本身留着——真要清等冷了一年
/// （`COLD_DAYS`），落盘时才连侧车一起清出。不改「一次误选翻不过静态证据」的封顶设计。
#[derive(Debug)]
pub struct FrequencyLearner {
    /// 按形码方案隔离的用户词与编码，独立保存到 `user-code-words.tsv`。
    code_words: code_words::CodeWords,
    /// 词 → 用户选择次数（带最近使用日）。
    counts: HashMap<String, Decay>,

    /// 衰减半衰期（天）；0 为不衰减。缺省 [`DEFAULT_HALF_LIFE_DAYS`]，回放调参可改。
    half_life_days: f64,

    /// 今天的 unix 天数。读路径（`weight` 等）是 `&self`，不能每次查时钟——写路径刷新它，读路径用缓存值，
    /// 粒度是天，进程活得再久也只差一天。
    today: Cell<u64>,

    /// 自上次保存后是否有新记录。
    dirty: bool,

    /// [`qingjian_core::Learner::flush`] 时写回的路径；`None` 表示只在内存里学习。
    path: Option<PathBuf>,

    /// 用户词：词 → 全拼（空格分隔）。词库里没有、用户却选过的词（逐字造词、云联想、系统自动造词）。
    words: BTreeMap<String, String>,

    /// 尚未转正的低意图系统自动造词集合（对应 `user-words.tsv` 里的低词频条目）。
    auto_words: HashSet<String>,

    /// 用户词组成的小词库，随 `words` 重建。
    user_dictionary: Option<Dictionary>,

    /// 用户词自上次保存后是否有变化。
    words_dirty: bool,

    /// 个人 n-gram：上屏词序列的转移计数（二元 + 三元）。
    ngram: UserNgram,

    /// 个人 n-gram 自上次保存后是否有变化。
    ngram_dirty: bool,

    /// 输入串 → (词 → 在这个输入串下被选的次数)。读音键与字面键混在同一张表（见 [`qingjian_core::Learner::record_choice`]）。
    choices: HashMap<String, HashMap<String, u32>>,

    /// 按输入串记的选择自上次保存后是否有变化。
    choices_dirty: bool,

    /// 个人英文词：小写编码 → (最近一次敲的写法, 带衰减的次数)。回车原样上屏的英文词、选过的英文候选。
    english: BTreeMap<String, (String, Decay)>,

    /// 个人英文词组成的词表，随 `english` 重建。
    english_list: Option<WordList>,

    /// 个人英文词自上次保存后是否有变化。
    english_dirty: bool,

    /// 个人敲错表：敲的那段字母 → (要的音节 → 带衰减的接受次数)。
    typos: HashMap<String, HashMap<String, Decay>>,

    /// 个人敲错表自上次保存后是否有变化。
    typos_dirty: bool,

    /// 输入串 → (词 → 用户在候选菜单里降了它几次)。
    demoted: HashMap<String, HashMap<String, u32>>,

    /// 降权词最近一次降权的 unix 天数（旧记录没有，显示时留空）。
    demoted_days: HashMap<(String, String), u64>,

    /// 降权表自上次保存后是否有变化。
    demoted_dirty: bool,

    /// 用户主动删除的云联想词句集合（后续云联想返回同文时直接过滤，issue #1331）。
    cloud_blocked: BTreeSet<String>,

    /// 已删除云联想的删除日期（unix 天数；旧记录没有，显示时留空）。
    cloud_blocked_days: HashMap<String, u64>,

    /// 云联想屏蔽表自上次保存后是否有变化。
    cloud_blocked_dirty: bool,

    /// 上次与磁盘同步时各张表的文件戳与键指纹：用于多进程（输入法 + 设置）无覆盖合并。
    sync: sync::SyncState,

    /// 写文件放到后台线程（见 [`Self::save_in_background`]）。
    background: bool,

    /// 正在后台写的那一批。
    saving: Option<saving::Saving>,
}

impl Default for FrequencyLearner {
    fn default() -> Self {
        Self {
            code_words: code_words::CodeWords::default(),
            counts: HashMap::default(),
            half_life_days: DEFAULT_HALF_LIFE_DAYS,
            today: Cell::new(decay::today()),
            dirty: false,
            path: None,
            words: BTreeMap::default(),
            auto_words: HashSet::new(),
            user_dictionary: None,
            words_dirty: false,
            ngram: UserNgram::default(),
            ngram_dirty: false,
            choices: HashMap::default(),
            choices_dirty: false,
            english: BTreeMap::default(),
            english_list: None,
            english_dirty: false,
            typos: HashMap::default(),
            typos_dirty: false,
            demoted: HashMap::default(),
            demoted_days: HashMap::default(),
            demoted_dirty: false,
            cloud_blocked: BTreeSet::new(),
            cloud_blocked_days: HashMap::default(),
            cloud_blocked_dirty: false,
            sync: sync::SyncState::default(),
            background: false,
            saving: None,
        }
    }
}

impl FrequencyLearner {
    /// 从 `词\t次数` 文本建表（只在内存里学习）。坏行跳过。
    pub fn parse(source: &str) -> Self {
        let mut learner = Self::default();
        learner.load_counts(source, decay::today());
        learner
    }

    /// 从 `词\t次数` 读选择次数（旧格式，两列），最近使用日先记 `fallback_day`（侧车会覆盖），返回跳过的坏行数。
    fn load_counts(&mut self, source: &str, fallback_day: u64) -> usize {
        let mut skipped = 0;
        for line in data_lines(source) {
            let parsed = line.split_once('\t').and_then(|(text, count)| {
                count.trim().parse::<u32>().ok().map(|count| (text, count))
            });
            match parsed {
                Some((text, count)) => {
                    if count > 0 {
                        self.counts
                            .insert(text.to_owned(), Decay::from_parts(count, fallback_day));
                    }
                }
                None => skipped += 1,
            }
        }
        skipped
    }

    /// 从侧车文件 `词\t天数` 读最近使用日，覆盖词频表里的初值。
    fn load_days(&mut self, source: &str) {
        for line in data_lines(source) {
            if let Some((text, day)) = line.split_once('\t')
                && let Ok(day) = day.trim().parse::<u64>()
                && let Some(entry) = self.counts.get_mut(text)
            {
                entry.last_used = day;
            }
        }
    }

    /// 刷新缓存的「今天」。写路径开头调；读路径（`weight` 等，一键要查几万次）用缓存值，不查时钟。
    fn tick(&mut self) {
        self.today.set(decay::today());
    }

    /// 一条带衰减计数的有效次数。
    fn effective(&self, entry: &Decay) -> u32 {
        entry.effective(self.today.get(), self.half_life_days)
    }

    /// 词频表分层衰减：尚未晋升的低意图系统自动造词用短半衰期（14 天），
    /// 手动造的高意图用户词、已晋升自造词与普通词库词用常规半衰期（90 天）。
    fn effective_word(&self, text: &str, entry: &Decay) -> u32 {
        if self.half_life_days <= 0.0 {
            return entry.count;
        }
        let half_life = if self.auto_words.contains(text) {
            self.half_life_days.min(AUTO_WORD_HALF_LIFE_DAYS)
        } else {
            self.half_life_days
        };
        entry.effective(self.today.get(), half_life)
    }

    /// 衰减半衰期（天）；0 为不衰减。回放调参用（`--tune decay-days=`）。
    pub fn set_half_life_days(&mut self, days: f64) {
        self.half_life_days = days;
        self.tick();
    }

    /// 从文件加载，之后 [`qingjian_core::Learner::flush`] 会写回同一个文件。
    /// 文件不存在时返回空表，而不是报错：首次运行没有用户数据是正常的。
    ///
    /// 各文件按行容错：格式不对的行（崩溃写坏、手改错了）记一条警告跳过，其余照读，下次落盘时就没了；
    /// 编码坏掉的字节按替换字符读进来交给按行解析处理。只有真正的 io 错误（权限、坏盘）才返回 `Err`，
    /// 这时壳该退回只在内存里学习，别拿空表覆盖用户的文件。
    pub fn from_path(path: impl Into<PathBuf>) -> Result<Self, LearningError> {
        let path = path.into();
        let mut learner = Self::default();
        let mtime = decay::mtime_day(&path);
        if let Some(source) = read_text_lossy(&path)? {
            let skipped = learner.load_counts(&source, mtime);
            note_skipped(&path, skipped);
        }
        if let Some(source) = read_text_lossy(Self::days_path(&path).as_path())? {
            learner.load_days(&source);
        }
        let words_path = Self::words_path(&path);
        let code_words_path = Self::code_words_path(&path);
        if let Some(source) = read_text_lossy(&code_words_path)? {
            note_skipped(&code_words_path, learner.code_words.load(&source));
        }
        if let Some(source) = read_text_lossy(&words_path)? {
            let skipped = learner.load_words(&source);
            note_skipped(&words_path, skipped);
        }
        let ngram_path = Self::ngram_path(&path);
        if let Some(source) = read_text_lossy(&ngram_path)? {
            let (ngram, skipped) = UserNgram::parse_lenient(&source);
            learner.ngram = ngram;
            note_skipped(&ngram_path, skipped.len());
        }
        let choices_path = Self::choices_path(&path);
        if let Some(source) = read_text_lossy(&choices_path)? {
            let skipped = learner.load_choices(&source);
            note_skipped(&choices_path, skipped);
        }
        let english_path = Self::english_path(&path);
        let english_mtime = decay::mtime_day(&english_path);
        if let Some(source) = read_text_lossy(&english_path)? {
            let skipped = learner.load_english(&source, english_mtime);
            note_skipped(&english_path, skipped);
        }
        if let Some(source) = read_text_lossy(Self::english_days_path(&path).as_path())? {
            learner.load_english_days(&source);
        }
        let typos_path = Self::typos_path(&path);
        let typos_mtime = decay::mtime_day(&typos_path);
        if let Some(source) = read_text_lossy(&typos_path)? {
            let skipped = learner.load_typos(&source, typos_mtime);
            note_skipped(&typos_path, skipped);
        }
        if let Some(source) = read_text_lossy(Self::typos_days_path(&path).as_path())? {
            learner.load_typos_days(&source);
        }
        let demoted_path = Self::demoted_path(&path);
        if let Some(source) = read_text_lossy(&demoted_path)? {
            let skipped = learner.load_demoted(&source);
            note_skipped(&demoted_path, skipped);
        }
        if let Some(source) = read_text_lossy(Self::demoted_days_path(&path).as_path())? {
            learner.load_demoted_days(&source);
        }
        let cloud_blocked_path = Self::cloud_blocked_path(&path);
        if let Some(source) = read_text_lossy(&cloud_blocked_path)? {
            learner.load_cloud_blocked(&source);
        }
        if let Some(source) = read_text_lossy(Self::cloud_blocked_days_path(&path).as_path())? {
            learner.load_cloud_blocked_days(&source);
        }
        learner.path = Some(path);
        learner.capture_sync();
        Ok(learner)
    }

    pub fn is_dirty(&self) -> bool {
        self.dirty
    }

    /// 词频文件 `frequency_path` 与它同目录的各张表、侧车文件：清空或导出学习数据时按这份清单。
    pub fn files(frequency_path: &Path) -> Vec<PathBuf> {
        vec![
            frequency_path.to_path_buf(),
            Self::days_path(frequency_path),
            Self::words_path(frequency_path),
            Self::code_words_path(frequency_path),
            Self::ngram_path(frequency_path),
            Self::choices_path(frequency_path),
            Self::english_path(frequency_path),
            Self::english_days_path(frequency_path),
            Self::typos_path(frequency_path),
            Self::typos_days_path(frequency_path),
            Self::demoted_path(frequency_path),
            Self::demoted_days_path(frequency_path),
            Self::cloud_blocked_path(frequency_path),
            Self::cloud_blocked_days_path(frequency_path),
        ]
    }

    /// 词频的最近使用日侧车文件与词频文件同目录。
    pub(super) fn days_path(frequency_path: &Path) -> PathBuf {
        frequency_path.with_file_name(USER_DAYS_FILE)
    }

    fn code_words_path(frequency_path: &Path) -> PathBuf {
        frequency_path.with_file_name("user-code-words.tsv")
    }

    pub fn len(&self) -> usize {
        self.counts.len()
    }

    pub fn is_empty(&self) -> bool {
        self.counts.is_empty()
    }

    pub fn save_to(&mut self, path: impl AsRef<Path>) -> Result<(), LearningError> {
        self.save_counts_to(path.as_ref(), &mut Output::Disk)
    }

    fn save_counts_to(&mut self, path: &Path, out: &mut Output) -> Result<(), LearningError> {
        let now = self.today.get();
        let half_life = self.half_life_days;
        // 衰减只影响排序权重，记录不清；真要清等冷了一年（`COLD_DAYS`），文件与内存一起
        self.counts
            .retain(|_, entry| now.saturating_sub(entry.last_used) <= decay::COLD_DAYS);
        let mut rows: Vec<(&String, &Decay)> = self.counts.iter().collect();
        rows.sort_by(|a, b| {
            b.1.effective(now, half_life)
                .cmp(&a.1.effective(now, half_life))
                .then_with(|| a.0.cmp(b.0))
        });
        out.write(path, |file| {
            writeln!(file, "# 青简用户词频：词\\t选择次数")?;
            for (text, entry) in rows {
                writeln!(file, "{text}\t{}", entry.count)?;
            }
            Ok(())
        })?;
        let days_path = Self::days_path(path);
        let days: Vec<(&String, u64)> = self
            .counts
            .iter()
            .map(|(text, e)| (text, e.last_used))
            .collect();
        out.write(&days_path, |file| {
            writeln!(file, "# 青简用户词频最近使用日：词\\t天数（unix 天）")?;
            for (text, day) in days {
                writeln!(file, "{text}\t{day}")?;
            }
            Ok(())
        })?;
        self.dirty = false;
        Ok(())
    }

    /// 有没有还没落盘的学习数据（任何一张表）。
    pub fn has_unsaved(&self) -> bool {
        self.saving.is_some()
            || self.dirty
            || self.code_words.dirty
            || self.words_dirty
            || self.english_dirty
            || self.ngram_dirty
            || self.choices_dirty
            || self.typos_dirty
            || self.demoted_dirty
            || self.cloud_blocked_dirty
    }
}

/// 数据行：去掉首尾空白、空行与 `#` 注释。
fn data_lines(source: &str) -> impl Iterator<Item = &str> {
    source
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
}

/// 解析 `甲\t乙\t次数` 一行，格式不对返回 `None`。
fn parse_counted_pair(line: &str) -> Option<(&str, &str, u32)> {
    let mut fields = line.split('\t');
    let (Some(first), Some(second), Some(count)) = (fields.next(), fields.next(), fields.next())
    else {
        return None;
    };
    let count = count.trim().parse::<u32>().ok()?;
    Some((first, second, count))
}

/// 加载时跳过了坏行就记一条警告：用户能从日志里知道文件被写坏过，下次落盘会把坏行清掉。
fn note_skipped(path: &Path, skipped: usize) {
    if skipped > 0 {
        tracing::warn!(path = %path.display(), skipped, "学习数据里有格式不对的行，已跳过");
    }
}

#[cfg(test)]
mod tests;
