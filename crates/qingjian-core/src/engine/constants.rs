//! `Engine` 内部调优与容量常数。

/// 英文补全最多几条（`compa` → company / compare / …）。
pub(super) const ENGLISH_COMPLETIONS: usize = 3;

/// 中文模式下英文候选的缺省上限：1 条精确词 + 3 条补全，与以前的行为一致。
pub const ENGLISH_CANDIDATES_MAX: usize = ENGLISH_COMPLETIONS + 1;

/// 原样上屏的字母串至少几个字母才当英文词学：单字母（`a`、`I`）不值得记。
pub(super) const MIN_ENGLISH_WORD_LETTERS: usize = 2;

/// 原样上屏的字母串最多几个字母才当英文词学：再长的多半不是一个词，是一整句打不出来的输入
/// （`yongdockerbushuhenfangbian`），学进去会反过来堵住混输那条路。
/// 15 是 2026-09-25 按数据定的：用户个人表 1102 条里超过 15 个字母的 9 条全是失败的拼音、无一真词；
/// 随包英文词表 94568 条里超过 15 个字母的只占 0.69%，而那些词基本都已经在随包表里、不靠学。
/// 英文模式下不设这个上限：那时敲的本来就是英文。
pub(super) const MAX_ENGLISH_WORD_LETTERS: usize = 15;

/// 英文模式一次最多给几条候选：两页足够，再往后没人翻。
pub(super) const ENGLISH_MODE_CANDIDATES: usize = 18;

/// 英文补全至少要几个字母：太短的前缀谁都像。
pub(super) const MIN_COMPLETION_LETTERS: usize = 3;

/// 中文模式下随包英文词表补全的最低词频（Zipf × 1000，对应 Zipf 3.0 即百万分之一）：
/// 滤掉 `WSMan` / `Shijiazhuang` / `Wodehouse` / `danseuse` 这类冷门专名与生僻词对简拼和半打拼音的干扰；
/// 个人英文词表（用户用过的词）不受此门槛限制。
pub(super) const MIN_COMPLETION_FREQUENCY: u32 = 3000;

/// 整段末尾当英文词的尾段至少几个字母，前面的拼音头至少几个字母（见 `query::EnglishTail`）。
pub(super) const MIN_ENGLISH_TAIL_LETTERS: usize = 2;
pub(super) const MIN_ENGLISH_TAIL_HEAD_LETTERS: usize = 2;

/// 尾段自己也是合法拼音时（`fan`、`database`）至少几个字母才考虑英文读法：三个字母的拼音音节太多。
pub(super) const MIN_PINYIN_LIKE_TAIL_LETTERS: usize = 4;

/// 句中切到英文的代价（log 概率）：尾段像拼音时英文读法要比拼音读法高出这么多才胜出。拍的，攒够日志后用 `--replay` 调。
pub(super) const ENGLISH_SWITCH_PENALTY: f64 = 3.0;

/// 英文词频的下限（Zipf）：没有词频的词按百万分之一算。
pub(super) const ENGLISH_ZIPF_FLOOR: f64 = 3.0;

/// emoji、颜文字、符号每样一次最多配几个。
pub(super) const EMOJI_TOTAL: usize = 3;

/// 自动造词：用户连着选出的两个词，合起来不在词库里、且这条接续已记过这么多次，就记成用户词。
/// 同一段拼音里连着选出来的（`qingjian` 选 青 再选 简）是「用户把它当一个词打」的强信号，一次就造：
/// 下次整段与简拼都排在前面，不用逐字再选；选错造出的词只在敲同样的音时出现，可以删掉。
pub(super) const AUTO_WORD_THRESHOLD_SAME_BUFFER: u32 = 1;

/// 分两段打的（`qing` 选 青、再打 `jian` 选 简）信号弱一些，要三次，免得 了我 这类虚词接续也成词。
pub(super) const AUTO_WORD_THRESHOLD: u32 = 3;

/// 退格撤销最多回看几次上屏：删掉「沃德 书」两个词再重打时，要能找到两个词之前的那一次。
pub(super) const RECENT_COMMITS: usize = 4;

/// 全拼选过的词按简拼另记一份选择时键的前缀（`^ss`）：与真在那串键下的选择分开，排序时排在它们后面，
/// 中英文谁在前也不看它。真的键只有小写字母，不会撞上。
pub(super) const ABBREVIATION_CHOICE_PREFIX: char = '^';

/// 前后两个词自动合成的词最多几个字：再长就不是词而是短语了。
pub(super) const AUTO_WORD_MAX_CHARS: usize = 4;

/// 一次选中的整句（几个多字词拼成，交易 + 中心）记成用户词的最多几个字：一次接受的长句多半是模型给的首选，
/// 下次一字不差再打的机会也小（分几次选完的见 [`BUFFER_PHRASE_MAX_CHARS`]）。冻结回放里 4 字与 6 字逐条相同，取宽的。
pub(super) const SENTENCE_WORD_MAX_CHARS: usize = 6;

/// 一段拼音分几次选完、合起来记成用户词的最多几个字（整句记忆）：用户逐字纠正过的整句，下次同样的全拼或简拼直接出。
/// 再长的多半是一大段话，下次一字不差再打一遍的机会很小。
pub(super) const BUFFER_PHRASE_MAX_CHARS: usize = 20;

/// 用户自己点选的词，转移记几份；整句路径里顺带的记一份。
/// 整句是模型自己算出来的，按空格接受它会把这条路径喂回模型，形成自我强化；用户明确改选的词要能压过这种回声。
pub const EXPLICIT_TRANSITION_WEIGHT: u32 = 2;

/// 拼音短于这个字母数不联想：一两个字母的意图太模糊，白花一次请求。
pub(super) const MIN_PREDICTION_LETTERS: usize = 2;

/// 辅码触发键的缺省值（`[general] aux_code_key`）。
pub const DEFAULT_AUX_CODE_KEY: char = ';';

/// 双拼直接辅码聚拢键的缺省值（`[general] aux_code_gather_key`）。
pub const DEFAULT_AUX_GATHER_KEY: char = '/';

/// 随联想请求附带的本地候选条数。
pub(super) const PREDICTION_CANDIDATE_HINTS: usize = 5;

/// 一次查询最多给壳多少条候选，再往后都是长词，没人会翻到。
/// 正好读所敲那个音节的单字不受它限制（见 `Scored::is_whole_char`）：同音字最多的音节超过这个数，要能翻到底。
pub(super) const MAX_CANDIDATES: usize = 500;

/// 神经重打分看 Viterbi 的前几条路径：束宽是 8，再多也没有。
pub(super) const RESCORE_PATHS: usize = 6;

/// 长输入最多给几条整句候选（重排后的前几条路径）：一条不够用，长句错一个字就得拆开重打。
pub(super) const SENTENCE_CANDIDATES: usize = 3;

/// 接了选词模型时长输入给几条整句候选：词图交出前这么多条不同的整句，由选词模型带上文整句重排，
/// 重排后只显示前 [`SENTENCE_CANDIDATES`] 条（`trim_sentence_alternates`）。
pub(super) const CHOICE_SENTENCE_CANDIDATES: usize = 16;

/// 结构上打平的切分（`shang ou` / `shan gou`）最多比几种，见 [`Engine::sentence_segmentation`]。
pub(super) const TIED_SEGMENTATIONS: usize = 3;

/// 短于这么多音节的不给备选整句：1–2 音节词级候选已够用；3 音节起放开多路径与知意/通变重排。
pub(super) const ALTERNATE_MIN_SYLLABLES: usize = 3;

/// 静态备选整句相对首条整句的最大允许分差（nat）：落后超过该阈值的强拼路径不挤占词级候选。
pub(super) const STATIC_ALTERNATE_SCORE_MARGIN: f64 = 4.5;

/// 短于这么多字母的不让模型直接生成整句：那么短的输入词级候选够用，生成的几十毫秒不值。
pub(super) const MIN_GENERATED_LETTERS: usize = 6;

/// 接了生成器时，拼音干净且至少这么多音节，生成的整句才排在词图前面；更短的词图在前（带着个人习惯），生成的排第二。
/// 短输入上生成器不懂个人习惯，会盖掉用户常打的词；门槛怎么定的见 `docs/notes/crate-notes.md`（qingjian-neural「生成器」）。
pub(super) const GENERATED_LEAD_MIN_SYLLABLES: usize = 6;

/// 神经重打分的缺省权重 λ（见 `Engine::neural_weight`）：整句评测集上 0.5 到 1.0 一样好、0.75 最高（见 docs/notes/neural-rescoring.md），
/// 取 0.5 给个人 n-gram 留余量；回放里看到的「λ 大整句掉」是那把尺子的偏差。
pub const NEURAL_WEIGHT: f64 = 0.5;

/// 神经重打分的缺省门槛（nat）：路径分落后最优路径超过这么多的不参与重排。缺省不设（4 nat 试过没帮助），留作调参的旋钮。
pub const NEURAL_MARGIN: f64 = f64::INFINITY;

/// 重打分给模型看的前文：本次会话最近上屏的这么多个字符。
pub const RESCORE_CONTEXT_CHARS: usize = 64;
