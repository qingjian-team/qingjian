use super::Transition;
use crate::engine::learning::SkippedDelta;

/// 一次「输入串 → 文本」的选择记录：撤销时按它退回 [`crate::Learner::record_choice`]。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Choice {
    /// 候选的读音键（音节无分隔符连起来）；形码候选没有读音是空串。
    pub reading: String,

    /// 记录的文本。
    pub text: String,

    /// 同时记了一份的简拼记录键（`shishan` 选的 屎山 记到 `^ss`，见 `Engine::abbreviation_key`）；没记时是空串。
    pub abbreviation: String,
}

/// 最近一次上屏记了哪些学习：用户把它退格删掉、再打同一段拼音换选别的词时，把这些记录退回去。
/// 没记学习的上屏（英文词、标点、原样上屏）也留一条只有长度的记录，退格数过它才能数到更早的词。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LastCommit {
    /// 上屏的文本。
    pub text: String,

    /// 文本的字符数：退格这么多次就算整个删掉了。
    pub chars: usize,

    /// 应用里收到的最后一个字符（上屏译文时是译文的），自动空格按它判断上文。
    pub tail: Option<char>,

    /// 这次选词上屏在屏幕末尾落下的西文词尾（如 `very`、`开发 rust` 的 `rust`、译词 `develop`）；
    /// 直通字符、标点、原样上屏、快捷 / 自定义短语或汉字结尾时为 `None`。
    /// 连续选两个英文词时用来判断上文是不是选出来的词，并在应用提供光标前文时核对中间没有空格 / 换行 / Shift 大写 / 退格打断。
    pub english_tail: Option<String>,

    /// 消耗掉的那段拼音（按输入串记选择用的键）。
    pub input: String,

    /// 这次上屏候选的音节；只删了尾部、接着补选同首字母的词时，用来对齐被删掉的那几个音节。
    pub syllables: Vec<String>,

    /// 记过一次选择次数（`Learner::record`）的词；整句上屏没有。
    pub chosen: Option<String>,

    /// 这次记下的「输入串 → 文本」选择的读音与文本（见 `Choice`），撤销时按它退回
    /// `Learner::record_choice` 的两份键。
    pub choice: Option<Choice>,

    /// 记过的词转移（含上文与份数）。
    pub transitions: Vec<Transition>,

    /// 记进个人敲错表的 (敲的, 要的) 音节对。
    pub typos: Vec<(String, String)>,

    /// 上屏之后已经退格了几个字符。
    pub erased: usize,

    /// 输入日志里这次上屏的序号，撤销时指回去。
    pub log_id: u64,

    /// 整段拼音上屏完时记的「整段 → 合成词」选择，撤销时一并退回。
    pub phrase: Option<BufferPhrase>,

    /// 跳过首位学习词触发的隐式降权（Skip Decay），退格撤销时按差值还原。
    pub skipped_penalty: Option<SkippedPenalty>,
}

/// 一次跳过首位触发的隐式降权差值，供退格撤回时精确恢复。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SkippedPenalty {
    pub input: String,
    pub text: String,
    pub delta: SkippedDelta,
}

/// 一段拼音上屏完（分几次选完，或一次选中的短整句）时对整段记的学习，见 `Engine::finish_buffer`。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BufferPhrase {
    /// 整段拼音的学习键。
    pub key: String,

    /// 这段拼音下记的选择。
    pub choice: Choice,

    /// 这次才把它记成用户词：撤销时连词一起删掉，选错的整句不留在用户词里。
    pub created: bool,
}

impl LastCommit {
    /// 没记任何学习的上屏：只记文本长度。
    pub fn plain(text: &str) -> Self {
        Self {
            text: text.to_owned(),
            chars: text.chars().count(),
            tail: text.chars().last(),
            english_tail: None,
            input: String::new(),
            syllables: Vec::new(),
            chosen: None,
            choice: None,
            transitions: Vec::new(),
            typos: Vec::new(),
            erased: 0,
            log_id: 0,
            phrase: None,
            skipped_penalty: None,
        }
    }

    /// 已经整个删掉了。
    pub fn is_erased(&self) -> bool {
        self.chars > 0 && self.erased == self.chars
    }

    /// 再打的这段拼音是不是同一段：完全相同，或是它的前缀（重打后只选了前面一个短词）。
    pub fn same_input(&self, input: &str) -> bool {
        !input.is_empty() && self.input.starts_with(input)
    }
}
