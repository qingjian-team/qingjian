use qingjian_dictionary::{CodeTable, Dictionary, WordList};

use super::Forgotten;
use crate::candidate::Candidate;
use crate::sentence::{Context, UserNgram};

/// 一次跳过首位触发的隐式降权差值，供退格撤回时精确恢复（含词频原最后使用日期）。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SkippedDelta {
    /// 从当前输入串选择记忆扣掉的次数。
    pub choice_delta: u32,
    /// 从词频表扣掉的次数。
    pub count_delta: u32,
    /// 扣减前词频条目原本的最后使用日期（天），还原时用回它而非刷新成今天。
    pub prev_last_used: u64,
}

impl SkippedDelta {
    pub fn is_empty(self) -> bool {
        self.choice_delta == 0 && self.count_delta == 0
    }
}

/// 用户词频学习。
pub trait Learner: Send {
    /// 用户上屏了某个候选。
    fn record(&mut self, candidate: &Candidate);

    /// 该词被用户选择过的次数，没记录返回 0。
    fn weight(&self, text: &str) -> u32;

    /// 是否存在任意词频学习记录：为假时热路径可跳过大批量 `weight` 查询。
    fn has_weights(&self) -> bool {
        true
    }

    /// 用户在输入串 `input`（候选覆盖的那段拼音，不含分隔符）下选了 `text`，候选的读音键是 `reading`
    /// （音节无分隔符连起来；形码 / 英文候选没有读音是空串）。字面键照记：
    /// 词级排序里同一输入串下选过的词排最前（`mgs` 选过 美国式，下次 `mgs` 它就是首选）。
    /// 读音键满足泛化条件（输入至少两个字母且与读音不同）时另记一份，让换个打法也认账
    /// （`wod` 选的 我的、双拼选的，换回全拼再打同样命中）；单字母简拼（`g`）不泛化——
    /// 那里翻页选词的意图太弱，带进全拼键会反过来压用户后来认真打的（`gai` 下的 改）。
    /// 与不分输入的 [`Self::weight`] 分开记：`ba` 下选的是 吧，`bazhege` 下选的是 把，混在一起数就分不清。
    fn record_choice(&mut self, _input: &str, _reading: &str, _text: &str) {}

    /// `text` 在输入串 `input` 下被选过的次数（泛化在记录侧完成，查询只看字面键）；没记录返回 0。
    fn choice_weight(&self, _input: &str, _text: &str) -> u32 {
        0
    }

    /// 输入串 `input` 下是否存在任何选择记录：为假时热路径可跳过逐条 `choice_weight` 查询。
    fn has_choices_for(&self, _input: &str) -> bool {
        true
    }

    /// 输入串 `input` 下是否选过不含拉丁字母的文本（词与整句都算）：用户把这串键当拼音读过。
    fn has_chinese_choice_for(&self, _input: &str) -> bool {
        false
    }

    /// 用户对输入串 `input` 按了回车原样上屏，而当时拼写纠错正生效：这个串就是要原样打的，以后不纠。
    fn record_raw(&mut self, _input: &str) {}

    /// `input` 被原样上屏过几次（见 [`Self::record_raw`]）。
    fn raw_count(&self, _input: &str) -> u32 {
        0
    }

    /// 撤销一次 [`Self::record`]：用户上屏后马上整个删掉重选了别的词，刚才那次不算数。
    fn unrecord(&mut self, _text: &str) {}

    /// 撤销一次 [`Self::record_choice`]（字面键与读音键一起退）。
    fn unrecord_choice(&mut self, _input: &str, _reading: &str, _text: &str) {}

    /// 撤销 `times` 份 [`Self::record_transition`]。
    fn unrecord_transition(&mut self, _context: Context<'_>, _word: &str, _times: u32) {}

    /// 忘掉 `previous` 后面接 `word` 这一对转移（[`UserNgram::forget_pair`]）。返回是否真删了东西。
    fn forget_pair(&mut self, _previous: &str, _word: &str) -> bool {
        false
    }

    /// 记一个词库里没有的高意图用户词（用户逐字/逐词拼出或显式选中的云端词），带全拼音节；下次立即生效并排前。
    fn learn_word(&mut self, _text: &str, _syllables: &[String]) {}

    /// 记一个系统自动合成的低意图用户词（整句顺带合成或跨段自动拼词）：
    /// 权重低于高意图用户词与主词库、采用更短的时间衰减周期，多次复用后自动转正。
    fn learn_auto_word(&mut self, text: &str, syllables: &[String]) {
        self.learn_word(text, syllables);
    }

    /// 该词是否是尚未转正的低意图系统自动造词。
    fn is_auto_user_word(&self, _text: &str) -> bool {
        false
    }

    /// 该文本是否已收入用户词表（无论高意图还是系统自动造词）。
    fn has_user_word(&self, _text: &str) -> bool {
        false
    }

    /// 轻量隐式负反馈：用户在同一串输入 `input` 下看到了排在首位的学习/用户词 `text`，
    /// 但跳过它改选了别的词或拆字重选。返回本次实际扣掉的 [`SkippedDelta`]，供退格撤回时精确还原。
    fn penalize_skipped(&mut self, _input: &str, _text: &str) -> SkippedDelta {
        SkippedDelta::default()
    }

    /// 撤销一次 [`Self::penalize_skipped`]，精确补回被扣掉的选择记忆、词频与原最后使用日期。
    fn restore_skipped(&mut self, _input: &str, _text: &str, _delta: SkippedDelta) {}

    /// 形码组词按方案键保存，编码不冒充拼音音节。
    fn learn_code_word(&mut self, _scheme: &str, _text: &str, _code: &str) {}

    /// 指定方案的用户编码词，与该方案静态码表共同查询。
    fn user_code_words(&self, _scheme: &str) -> Option<&CodeTable> {
        None
    }

    /// 用户词组成的小词库，与主词库一起查；没有就返回 `None`。
    fn user_words(&self) -> Option<&Dictionary> {
        None
    }

    /// 用户原样上屏了一个像英文词的字母串（中文模式按回车、英文模式空格 / 回车直通），或选了一个英文候选：
    /// 记进个人英文词表，下次它就是英文候选，而且排在随包词表的同形词前面。随包词表里没有的词（`gist`）只能靠这里学。
    fn learn_english(&mut self, _word: &str) {}

    /// 个人英文词表，与随包词表一起给英文候选（它在前）；没有就返回 `None`。
    fn user_english(&self) -> Option<&WordList> {
        None
    }

    /// 记一条词序列转移：`word` 在上文 `context`（前一个词与再前一个词，句首都是 `None`）之后上屏。
    /// 整句上屏按路径上的词逐条记，连续选词上屏也记；喂个人 n-gram（二元与三元一起记）。
    /// `times` 是这次记几份：用户自己点选的词记双份（[`EXPLICIT_TRANSITION_WEIGHT`]），整句路径里顺带的记一份，
    /// 否则一次误按空格上屏的整句要用户改选两次才能翻回来。
    ///
    /// [`EXPLICIT_TRANSITION_WEIGHT`]: crate::engine::EXPLICIT_TRANSITION_WEIGHT
    fn record_transition(&mut self, _context: Context<'_>, _word: &str, _times: u32) {}

    /// 个人 n-gram，整句转换与词级排序用它与静态模型插值；没有就返回 `None`。
    fn user_ngram(&self) -> Option<&UserNgram> {
        None
    }

    /// 用户接受了一处音节级的敲错纠正：把 `typed`（敲的那段字母）当成了 `intended`（候选的音节）上屏。
    /// 记进个人敲错表，以后词图里这条边更便宜（见 `correction::TypoCosts::typo_cost`）。
    fn record_typo(&mut self, _typed: &str, _intended: &str) {}

    /// 撤销一次 [`Self::record_typo`]。
    fn unrecord_typo(&mut self, _typed: &str, _intended: &str) {}

    /// `typed` 被当成 `intended` 接受过几次。
    fn typo_count(&self, _typed: &str, _intended: &str) -> u32 {
        0
    }

    /// 用户要求删掉这个词：它是用户词就删掉，同时清掉选择次数、各输入串下的选择、个人 n-gram 里与它有关的转移。
    /// 返回实际清掉了什么。
    fn forget(&mut self, _text: &str) -> Forgotten {
        Forgotten::default()
    }

    /// 用户要求删掉一个个人英文词。返回是否真有这个词。
    fn forget_english(&mut self, _word: &str) -> bool {
        false
    }

    /// 用户在候选菜单里把输入串 `input` 下的 `text` 降权一次：以后这个输入串下它每降一次往后挪一格。
    fn demote(&mut self, _input: &str, _text: &str) {}

    /// 取消 `input` 下 `text` 的降权。返回原来有没有降过。
    fn undemote(&mut self, _input: &str, _text: &str) -> bool {
        false
    }

    /// `input` 下 `text` 降了几次，没降过返回 0。
    fn demotion(&self, _input: &str, _text: &str) -> u32 {
        0
    }

    /// 记入云联想屏蔽表：用户主动删除一条云端词或整句后，后续云联想返回同文时直接过滤（issue #1331）。
    fn block_cloud(&mut self, _text: &str) -> bool {
        false
    }

    /// `text` 是否在云联想屏蔽表中。
    fn is_cloud_blocked(&self, _text: &str) -> bool {
        false
    }

    /// `text` 在学习数据里是否有用户词、词频、选择或个人英文记录（供移动端长按区分「删除」与「降权」）。
    fn has_learning(&self, _text: &str) -> bool {
        false
    }

    /// 把学习数据落盘。壳在退出或停用输入法时调用；内存实现留空即可。
    ///
    /// 失败只记日志不返回错误：输入优先于学习，持久化失败不该影响壳的流程。
    fn flush(&mut self) {}

    /// 退出前落盘：后台写盘的实现要等写完才返回。
    fn finish(&mut self) {
        self.flush();
    }

    /// 磁盘上的学习数据被另一进程改过（例如设置程序删除、导入或清空）时同步进内存；返回内存状态是否变化。
    fn refresh(&mut self) -> bool {
        false
    }

    /// 选择次数衰减的半衰期（天），0 为不衰减。缺省不动；回放调参（`--tune decay-days=`）才换。
    fn set_decay_half_life(&mut self, _days: f64) {}
}

/// 不学习。
#[derive(Debug, Clone, Copy, Default)]
pub struct NoLearner;

impl Learner for NoLearner {
    fn record(&mut self, _candidate: &Candidate) {}

    fn weight(&self, _text: &str) -> u32 {
        0
    }

    fn has_weights(&self) -> bool {
        false
    }

    fn has_choices_for(&self, _input: &str) -> bool {
        false
    }
}
