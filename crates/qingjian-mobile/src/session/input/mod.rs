//! 移动端输入会话实现：基于 `qingjian-core::Engine`，严格只读 mmap 随包词库与轻量语言模型，
//! 控制 iOS Keyboard Extension 内存红线。

mod batches;
mod commit;
mod config;
mod delete;
mod follow_up;
mod language;
mod refresh;
mod typing;

use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use qingjian_core::{
    CandidateList, Engine, Language, RomajiComposer, ShapeDecoder, ShuangpinLayout,
    ShuangpinScheme, SurroundingText, SwipeDecoder, SwipeLexicon, TraditionalVariant,
};

use crate::layout::KeyboardMode;
use crate::session::assembly::MountedFile;
use crate::session::assembly::mounted_sig;
use crate::session::assembly::packed_or_tsv;
use crate::session::{DisplayCandidate, InputLanguage};

/// 候选条与展开网格一批画多少条候选：每条都要量字宽，整份一起排会拖慢触摸。
const MAX_CANDIDATES: usize = 60;

/// 上屏后候选条最多展示几个下一词联想（与安卓 `FOLLOW_UP_COUNT` 同值）。
const FOLLOW_UP_COUNT: usize = 8;

/// 晚到云联想插入后的误触保护期（ms）：刚出现瞬间落下的点击忽略，不误选也不正向学习（issue #1330）。
const CLOUD_TAP_GUARD: Duration = Duration::from_millis(350);

fn tail_chars(text: &str, max_chars: usize) -> &str {
    match text.char_indices().rev().nth(max_chars) {
        Some((idx, ch)) => &text[idx + ch.len_utf8()..],
        None => text,
    }
}

pub struct InputSession {
    /// 核心输入引擎。
    engine: Engine,

    /// 随包只读数据目录（按需加载 `wubi86.qj` 与各语种释义表）。
    data_dir: Option<PathBuf>,

    /// 用户学习目录（加载下载的释义表与个人学习文件）。
    user_dir: Option<PathBuf>,

    /// 引擎这次给的全部候选；界面只画其中一批，按界面下标取要走 `shown_candidate`。
    raw_candidates: CandidateList,

    /// 界面正在画第几批（每批 [`MAX_CANDIDATES`] 条），从 0 起。
    batch: usize,

    /// `raw_candidates` 开头有多少条已标过译文。
    annotated: usize,

    /// 供界面绘制的候选列表。
    display_candidates: Vec<DisplayCandidate>,

    /// 当前组句拼音展示文本（带切分标记）。
    preedit: String,

    /// 拼音行光标所在字符下标（供绘制竖线光标）。
    preedit_cursor: usize,

    /// 九宫格已定音节在 `preedit` 中的字符范围 `[start, end)`（供绘制下划线）。
    preedit_pinned: (usize, usize),

    /// 九宫格当前待选音节列。
    pinyin_choices: Vec<String>,

    /// 当前输入语言（中文 / 英文 / 日语）。
    language: InputLanguage,

    /// 点按中英键时切换到的配对语言。
    partner: InputLanguage,

    /// 换语言时是否保留中文作为配对语言。
    keep_chinese: bool,

    /// 日语罗马音模式的缓冲区；`Some` 时按键与选词走假名组句。
    kana: Option<RomajiComposer>,

    /// 当前激活的输入布局模式。
    active_mode: KeyboardMode,

    /// 繁体输出开关。
    traditional: bool,

    /// 繁体开着时选用的字形。
    traditional_variant: TraditionalVariant,

    /// 双拼键位表（内置或自定义）。
    shuangpin_layout: Arc<ShuangpinLayout>,

    /// 双拼 preedit 是否显示原始敲入键。
    shuangpin_raw_preedit: bool,

    /// 形码方案 id（默认 `wubi86`，也支持用户目录 `schemes/<id>/` 下的自定义形码方案）。
    code_scheme_id: String,

    /// 已装载形码码表的文件签名，用于原地更新同名自定义方案时热重载。
    code_table_sig: Option<MountedFile>,

    /// 形码是否与拼音混输。
    wubi_mixed: bool,

    /// 纯形码满码空码时是否清屏重起。
    wubi_clear_on_empty: bool,

    /// 英文模式是否组句给英文词候选（关闭时字母直接上屏）。
    english_candidates: bool,

    /// 密码 / 邮箱 / 非文本输入框直通态：不组句、不走引擎，字母与标点直接上屏。
    direct_input: bool,

    /// 网址框：标点保持半角且组句中按标点原样落下敲入字母。
    plain_punctuation: bool,

    /// 私密输入框（如无痕模式）：不学习、不记统计与生词、不发云端。
    private_input: bool,

    /// 当前是否仅展示单字候选（候选展开网格「单字」筛选）。
    single_chars: bool,

    /// 中文词上屏后是否在候选条给下一词联想。
    follow_ups_enabled: bool,

    /// 当前候选条正在展示的上屏后联想词（非空且 `raw_candidates` 为空时生效）。
    follow_up_words: Vec<String>,

    /// 当前候选条正在展示的静态补全 / 联系人电话邮箱 / 清空撤销（`(replace_utf16, commit_text)`）。
    offer_items: Vec<(usize, String)>,

    /// 当前是否正挂着删除键手势删除后的「撤销」条。
    undo_active: bool,

    /// 挂「撤销」时光标前保留的尾巴（最多 64 字符），用于 `complete()` 保留不误清，光标挪走才清。
    undo_anchor: Option<String>,

    /// 刚上屏的通讯录联系人姓名（光标仍停留在此姓名末尾时保留电话/邮箱详情候选）。
    after_contact: Option<String>,

    /// 刚上屏的中文词（光标仍停留在此词末尾时保留上屏后联想词，挪动光标即清空）。
    after_commit: Option<String>,

    /// 本笔退格按下时是否正在组句（issue #932：组句删空后的长按连发停在输入法内，不误删已上屏文字）。
    backspace_started_composing: bool,

    /// 删除键按下那一刻的组句原始串（用于左拖第一格放回及下滑删整行补回按下删掉的字母）。
    preedit_at_press: Option<String>,

    /// 是否在上屏通讯录名字后于候选条提供电话/邮箱。
    contact_details: bool,

    /// 长候选中与首选不同字是否高亮。
    candidate_diff_highlight: bool,

    /// 已挂载的附加词库文件签名列表（用于增量重挂）。
    dictionaries: Vec<MountedFile>,

    /// 当前挂载的学习语言释义表签名（文件更新后热重载）。
    glossary_sig: Option<MountedFile>,

    /// 浮层工具框（快捷翻译 / 常用语编辑）打开时关闭统计计数与云联想。
    tools_open: bool,

    /// 本段组句的光标前后文（云联想用）。
    surrounding: Option<SurroundingText>,

    /// 云端整句补全插进候选列表的位置（选中走 `accept_prediction`）。
    sentence_at: Option<usize>,

    /// 最近一次自动云联想插入的时间戳与候选下标范围（用于短保护期防刚出现就被误点学习，issue #1330）。
    cloud_inserted: Option<(Instant, Range<usize>)>,

    /// 本段组句已上报给 `engine.note_displayed` 的候选下标快照（避免重复克隆与计数）。
    last_noted_indices: Vec<usize>,

    /// 滑行轨迹解码器。
    swipe_decoder: Box<dyn SwipeDecoder>,

    /// 拼音滑行词表（按需懒建，未触发滑行时零内存占用）。
    swipe_pinyin: OnceLock<SwipeLexicon>,

    /// 英文滑行词表（按需懒建，未触发滑行时零内存占用）。
    swipe_english: OnceLock<SwipeLexicon>,
}

impl InputSession {
    pub fn new(engine: Engine) -> Self {
        Self::with_dirs(engine, None, None)
    }

    pub fn with_dirs(engine: Engine, data_dir: Option<PathBuf>, user_dir: Option<PathBuf>) -> Self {
        let initial_glossary_sig = {
            let lang = engine.learning_language();
            if lang == Language::Chinese {
                None
            } else {
                data_dir
                    .as_deref()
                    .map(|dir| packed_or_tsv(dir, &format!("glossary-{}", lang.code())))
                    .filter(|path| path.is_file())
                    .map(mounted_sig)
            }
        };
        Self {
            engine,
            data_dir,
            user_dir,
            raw_candidates: CandidateList::default(),
            batch: 0,
            annotated: 0,
            display_candidates: Vec::new(),
            preedit: String::new(),
            preedit_cursor: 0,
            preedit_pinned: (0, 0),
            pinyin_choices: Vec::new(),
            language: InputLanguage::Chinese,
            partner: InputLanguage::English,
            keep_chinese: true,
            kana: None,
            active_mode: KeyboardMode::Qwerty,
            traditional: false,
            traditional_variant: TraditionalVariant::Taiwan,
            shuangpin_layout: Arc::new(ShuangpinScheme::Xiaohe.layout().clone()),
            shuangpin_raw_preedit: false,
            code_scheme_id: qingjian_schemes::WUBI86.to_owned(),
            code_table_sig: None,
            wubi_mixed: false,
            wubi_clear_on_empty: false,
            english_candidates: false,
            direct_input: false,
            plain_punctuation: false,
            private_input: false,
            single_chars: false,
            follow_ups_enabled: true,
            follow_up_words: Vec::new(),
            offer_items: Vec::new(),
            undo_active: false,
            undo_anchor: None,
            after_contact: None,
            after_commit: None,
            backspace_started_composing: false,
            preedit_at_press: None,
            contact_details: true,
            candidate_diff_highlight: true,
            dictionaries: Vec::new(),
            glossary_sig: initial_glossary_sig,
            tools_open: false,
            surrounding: None,
            sentence_at: None,
            cloud_inserted: None,
            last_noted_indices: Vec::new(),
            swipe_decoder: Box::new(ShapeDecoder),
            swipe_pinyin: OnceLock::new(),
            swipe_english: OnceLock::new(),
        }
    }

    /// 是否处于直通输入态（密码 / 邮箱 / 非文本）。
    pub fn direct_input(&self) -> bool {
        self.direct_input
    }

    /// 是否处于网址半角标点态。
    pub fn plain_punctuation(&self) -> bool {
        self.plain_punctuation
    }

    /// 是否处于隐私禁止学习态。
    pub fn private_input(&self) -> bool {
        self.private_input
    }

    /// 第 `index` 个候选是否正处于刚插入云联想的误触保护期内（issue #1330）。
    pub fn is_cloud_tap_guarded(&self, index: usize) -> bool {
        self.cloud_inserted
            .as_ref()
            .is_some_and(|(at, range)| range.contains(&index) && at.elapsed() < CLOUD_TAP_GUARD)
    }

    #[cfg(test)]
    pub fn expire_cloud_tap_guard(&mut self) {
        self.cloud_inserted = None;
    }

    /// 是否正在组句（拼音或日语罗马音缓冲非空）。
    pub fn is_composing(&self) -> bool {
        !self.engine.composition().is_empty()
            || self.kana.as_ref().is_some_and(|kana| !kana.is_empty())
            || !self.preedit.is_empty()
    }

    /// 可选用户目录（供面板常用记录读写）。
    pub fn user_dir(&self) -> Option<&Path> {
        self.user_dir.as_deref()
    }

    /// 剪贴板「拆词」：按当前引擎语言模型把一段文字切成可点选的小块。
    pub fn text_pieces(&self, text: &str) -> Vec<String> {
        qingjian_core::sentence::text_pieces(text, self.engine.language_model())
    }

    /// 当前组句拼音展示文本。
    pub fn preedit(&self) -> &str {
        &self.preedit
    }

    /// 拼音行光标所在字符下标。
    pub fn preedit_cursor(&self) -> usize {
        self.preedit_cursor
    }

    /// 九宫格已定音节在 `preedit` 中的字符范围 `[start, end)`。
    pub fn preedit_pinned(&self) -> (usize, usize) {
        self.preedit_pinned
    }

    /// 当前展示的候选列表。
    pub fn candidates(&self) -> &[DisplayCandidate] {
        &self.display_candidates
    }

    /// 九宫格左侧栏拼音音节列表。
    pub fn pinyin_choices(&self) -> &[String] {
        &self.pinyin_choices
    }

    /// 当前是否正处于算式模式（切数字页时保留组句，不先顶首选）。
    pub fn expression_mode(&self) -> bool {
        self.kana.is_none() && self.engine.expression_mode()
    }

    /// 当前是否正处于问字码点输入态（如 `u` / `u4e`，切数字页时保留组句）。
    pub fn unicode_entry(&self) -> bool {
        self.kana.is_none() && self.engine.unicode_entry()
    }

    /// 双拼 / 五笔下空缓冲区是否接受大写模式引导键（如 `U` / `V`）。
    pub fn takes_mode_letter(&self, ch: char) -> bool {
        self.kana.is_none() && self.chinese_mode() && self.engine.takes_mode_letter(ch)
    }

    /// 本笔退格按下时是否正在组句。
    pub fn backspace_started_composing(&self) -> bool {
        self.backspace_started_composing
    }

    /// 取出本笔退格按下那一刻的组句原始串快照。
    pub fn take_preedit_at_press(&mut self) -> Option<String> {
        self.preedit_at_press.take()
    }
}
