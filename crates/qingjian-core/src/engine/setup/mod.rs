//! 注入与开关（词库的在 `dictionaries.rs`）：模糊音、双拼、翻译 / 学习 / 联想等 trait 实现的挂接，以及相应的只读访问。

mod aux_code;
mod learning;

use super::EMOJI_TOTAL;
use super::{
    ENGLISH_CANDIDATES_MAX, Engine, GlossFiller, InputLogger, ModeKeys, NEURAL_MARGIN,
    NEURAL_WEIGHT, Predictor, RESCORE_CONTEXT_CHARS, Translator, UsageMeter, UsageSummary,
    VocabularyTracker,
};
use crate::candidate::Language;
use crate::correction::TypoCosts;
use crate::emoji::{EmojiTable, builtin, is_emoji};
use crate::engine::Learner;
use crate::engine::decoded::EngineDecoded;
use crate::fuzzy::FuzzyRules;
use crate::history::InputHistory;
use crate::nine_key::Keypad;
use crate::panel::PanelHistory;
use crate::sentence::{Interpolation, LanguageModel, Personal, SearchLimits, SentenceScorer};
use crate::shuangpin::{Layout, Scheme};
use crate::traditional::{Traditional, TraditionalVariant};
use qingjian_dictionary::{CodeTable, WordList};

use crate::code_scheme::CodeScheme;
use crate::engine::keys::marked_rest;
use std::sync::Arc;

impl Engine {
    /// 设置中文模式的标点转换。
    pub fn set_full_width_punctuation(&mut self, enabled: bool) {
        self.full_width_punctuation = enabled;
    }

    /// 中文标点开着也保持半角的符号（写代码常用的 `` ` `` 之类），只认会转全角的标点（[`crate::punctuation::converts`]）。
    pub fn set_half_width_symbols(&mut self, symbols: &str) {
        self.half_width_symbols = symbols
            .chars()
            .filter(|c| crate::punctuation::converts(*c))
            .collect();
    }

    /// 原子更新自定义短语，非法规则保持旧值。
    pub fn set_custom_phrases(&mut self, phrases: Vec<crate::CustomPhrase>) -> Result<(), String> {
        crate::custom_phrase::validate_phrases(&phrases)?;
        self.custom_phrases = phrases;
        self.invalidate_choice_snapshot();
        Ok(())
    }

    /// 设内置双拼方案，`None` 回到全拼。
    pub fn set_shuangpin(&mut self, scheme: Option<Scheme>) {
        self.set_shuangpin_layout(scheme.map(|scheme| Arc::new(scheme.layout().clone())));
    }

    /// 设双拼键位（内置或用户方案），`None` 回到全拼。纠错缓存按作用域记而作用域的含义变了，一并清掉。
    pub fn set_shuangpin_layout(&mut self, layout: Option<Arc<Layout>>) {
        if self.shuangpin != layout {
            self.chain.clear_code_words();
            self.invalidate_choice_snapshot();
        }
        self.shuangpin = layout;
        *self.correction_cache.borrow_mut() = None;
    }

    pub fn shuangpin(&self) -> Option<&Layout> {
        self.shuangpin.as_deref()
    }
    /// 换双拼 preedit 显示形式：开着时显示原始按键（如 `ljse`），关着（缺省）展开成全拼（`lan'se`）。
    pub fn set_shuangpin_raw_preedit(&mut self, enabled: bool) {
        self.shuangpin_raw_preedit = enabled;
    }

    pub fn shuangpin_raw_preedit(&self) -> bool {
        self.shuangpin_raw_preedit
    }

    /// 换双拼候选窗口拼音行的显示形式：开着时显示原始按键，关着（缺省）展开成全拼。
    pub fn set_shuangpin_raw_window(&mut self, enabled: bool) {
        self.shuangpin_raw_window = enabled;
    }

    pub fn shuangpin_raw_window(&self) -> bool {
        self.shuangpin_raw_window
    }

    /// 双拼方案下是否同时接受全拼。开着时同一段输入里的音节可以两种打法混用（`wodemingzi`），
    /// 一边双拼一边全拼的两个人共用一份设置；关着（缺省）只有双拼一种读法。
    pub fn set_shuangpin_full_pinyin(&mut self, enabled: bool) {
        self.shuangpin_full_pinyin = enabled;
        *self.correction_cache.borrow_mut() = None;
    }

    pub fn shuangpin_full_pinyin(&self) -> bool {
        self.shuangpin_full_pinyin
    }

    /// `u` 模式候选旁要不要那行笔顺 / 读音小字（配置 `[general] u_mode_stroke_hint`，缺省要）。
    /// 关掉之后那行小字整行不出。
    pub fn set_u_mode_stroke_hint(&mut self, on: bool) {
        self.u_stroke_hint = on;
    }

    /// 换「候选上显示码」开关（配置项 `[general] aux_code_show`，缺省关）：纯拼音态挂不挂首条码。
    pub fn set_aux_show(&mut self, show: bool) {
        self.aux_show = show;
    }

    /// v 模式参数位置上打 `cb` 时是否换成剪贴板内容（配置 `[general] v_mode_clipboard_cb`，缺省关）。
    pub fn set_v_mode_clipboard_cb(&mut self, on: bool) {
        self.v_clipboard_cb = on;
    }

    /// 换剪贴板来源。壳在自己那边实现 [`crate::shortcut::clipboard::Source`]。
    pub fn set_clipboard_source(
        &mut self,
        source: std::sync::Arc<dyn crate::shortcut::clipboard::Source>,
    ) {
        self.clipboard = source;
    }

    /// 辅码态是否「只调顺序、不筛候选」（配置 `[general] aux_code_weighting`，缺省关）。
    /// 关着时与原来的筛选一致：码段对不上的词不出。
    pub fn set_aux_weighting(&mut self, on: bool) {
        self.aux_weighting = on;
    }

    /// 单打日历缩写时整组是否压到词前面（配置 `[general] calendar_shortcuts_first`，缺省不压）。
    pub fn set_calendar_shortcuts_first(&mut self, on: bool) {
        self.calendar_group_first = on;
    }

    /// 换「候选上显示声调」开关（配置项 `[general] show_tones`，缺省关）。
    pub fn set_show_tones(&mut self, show: bool) {
        self.show_tones = show;
    }

    /// 应用读不到光标前文时，本应用多少秒内上屏的字还当前文（配置项 `[model] context_memory_seconds`，0 表示一直算）。
    pub fn set_context_memory(&mut self, seconds: u64) {
        self.history.set_fresh_for(seconds);
    }

    /// 設置是否啟用注音模式。開啟後鍵盤輸入按大千佈局解析。
    pub fn set_zhuyin_mode(&mut self, on: bool) {
        if self.zhuyin != on {
            self.chain.clear_code_words();
        }
        self.zhuyin = on;
        self.forget_span_cache();
    }

    /// 目前是否處於注音模式。
    pub fn is_zhuyin_mode(&self) -> bool {
        self.zhuyin
    }

    /// 九宫格方案开关（手机 9 键或 14 键，见 [`Self::set_keypad`]）。与双拼、注音一样是输入方案，不是模式。
    pub fn set_nine_key(&mut self, on: bool) {
        if self.nine_key != on {
            self.chain.clear_code_words();
        }
        self.nine_key = on;
        self.forget_span_cache();
    }

    pub fn is_nine_key(&self) -> bool {
        self.nine_key
    }

    /// 九宫格方案用哪种并键键盘：九键的数字键，或十四键（全键盘两两并键）。只在 [`Self::set_nine_key`] 开着时起作用；
    /// 换键盘时缓冲区里的码对不上，壳先清掉组句再换。
    pub fn set_keypad(&mut self, keypad: Keypad) {
        if self.keypad != keypad {
            self.chain.clear_code_words();
        }
        self.keypad = keypad;
        self.forget_span_cache();
    }

    pub fn keypad(&self) -> Keypad {
        self.keypad
    }

    /// 设繁体输出：候选与上屏文本在出 Core 时换成繁体，词库与学习数据仍是简体（见 [`crate::traditional`]）。
    /// 变体没变就不重建，建一次要把 OpenCC 的字典装起来。
    pub fn set_traditional(&mut self, variant: TraditionalVariant) {
        if variant != self.traditional.variant() {
            self.traditional = Traditional::new(variant);
        }
    }

    /// 当前的繁体输出变体。
    pub fn traditional(&self) -> TraditionalVariant {
        self.traditional.variant()
    }

    /// 换形码方案，`None` 回到拼音的诸方案。编码与拼音是两套键，纠错缓存一并清掉。
    pub fn set_code_scheme(&mut self, scheme: Option<CodeScheme>) {
        self.chain.reset();
        self.code = scheme;
        *self.correction_cache.borrow_mut() = None;
        self.forget_span_cache();
    }

    /// 只改当前形码方案的按键规则，不换码表；没装形码时什么也不做。
    pub fn set_code_rules(&mut self, auto_commit: bool, top: bool) {
        if let Some(code) = &mut self.code {
            code.auto_commit = auto_commit;
            code.top = top;
        }
    }

    /// 只改混输下的形码按键规则，缺省关闭，不影响纯拼音与纯形码。
    pub fn set_mixed_code_rules(&mut self, auto_commit: bool, top: bool) {
        if let Some(code) = &mut self.code {
            code.mixed_auto_commit = auto_commit;
            code.mixed_top = top;
        }
    }

    /// 当前的形码码表；`None` 表示走拼音（全拼 / 双拼 / 注音）。
    pub fn code_table(&self) -> Option<&CodeTable> {
        self.code.as_ref().map(|scheme| &scheme.table)
    }

    /// 当前的形码方案。
    pub fn code_scheme(&self) -> Option<&CodeScheme> {
        self.code.as_ref()
    }

    /// 是否处在形码方案下。
    pub fn is_code_mode(&self) -> bool {
        self.code.is_some()
    }

    /// 拼音侧参不参与查询。形码开着时把它关掉就是「只用形码」（`[general] scheme = "none"`）；
    /// 两边都开是混输，见 [`Self::set_code_scheme`] 与 `query_mixed`。
    pub fn set_phonetic(&mut self, on: bool) {
        if self.phonetic != on {
            self.chain.reset();
        }
        self.phonetic = on;
        *self.correction_cache.borrow_mut() = None;
        self.forget_span_cache();
    }

    pub fn is_phonetic(&self) -> bool {
        self.phonetic
    }

    /// 判斷注音模式下目前是否還需要輸入聲調。
    /// 供殼（平台層）用來判斷空白鍵是應該進緩衝區作為聲調，還是直接用來選詞。
    pub fn zhuyin_needs_tone(&self) -> bool {
        if !self.zhuyin {
            return false;
        }
        let raw = self.composition.text();
        if raw.is_empty() {
            return false;
        }
        let decoded = crate::zhuyin::decode(raw);
        if let Some(last) = decoded.units().last() {
            !last.complete && last.pinyin != "'"
        } else {
            false
        }
    }

    /// 组句中敲 `;` 是否该进缓冲区：微软 / 搜狗双拼里它是 ing 的韵母键，只在末尾有落单的声母时收，
    /// 其他时候仍是标点。问字模式（`?x`）看的是前缀之后的部分。
    pub fn takes_semicolon(&self) -> bool {
        let body = self
            .modes()
            .question_body(self.composition.scope(), self.zhuyin);
        self.shuangpin
            .as_deref()
            .filter(|layout| layout.uses_semicolon())
            .is_some_and(|layout| layout.decode_fuzzy(body, &self.fuzzy).pending_initial())
    }

    /// 只用形码：码表挂着、拼音侧关着。
    pub(super) fn code_only(&self) -> bool {
        self.code.is_some() && !self.phonetic
    }

    /// 混输：码表挂着、拼音侧也开着。
    pub(super) fn mixed(&self) -> bool {
        self.code.is_some() && self.phonetic
    }

    /// 有效的模式键：只用形码时所有字母都是字根键，只剩 `?` 开头的问字；
    /// 双拼与混输下小写字母各有用处，换成大写字母。
    pub(super) fn modes(&self) -> ModeKeys {
        if self.code_only() {
            self.modes.letterless()
        } else if self.shuangpin.is_some() || self.mixed() {
            self.modes.shifted()
        } else {
            self.modes
        }
    }

    /// 缓冲区为空时敲的大写字母该不该进表达式 / 问字模式：只在双拼或混输下、且是模式键的大写时。
    /// 壳只在中文模式、Caps 灭时问。
    pub fn takes_mode_letter(&self, c: char) -> bool {
        let modes = self.modes();
        (self.shuangpin.is_some() || self.mixed())
            && !self.zhuyin
            && (c == modes.expression || c == modes.question)
    }

    /// 缓冲区为空时敲 `?` 该不该进问字模式（配置 `[shortcut] question_mark`）：壳据此决定问号是入口还是标点。
    pub fn takes_question_mark(&self) -> bool {
        self.modes().question_mark
    }

    /// 模式里的用法提示，壳画在拼音行下方；别的输入为 `None`。
    ///
    /// 两种时候给：只敲了一个模式键（只有 `v` 或只有 `u`），以及子模式名敲全、还没填参数
    /// （`vtrans`、`vstat`）——那几处候选是空的，不给句话就是一片空白。
    /// 参数一开始写就不给了，再敲一个键就进了具体内容，提示反而挡路。
    pub fn mode_hint(&self) -> Option<&'static str> {
        let scope = self.composition.scope();
        let expression = self.modes().expression;
        if let Some(body) = scope.strip_prefix(expression) {
            if body.is_empty() {
                return Some("v：算式、中文数字与金额、日期、进制、位运算、统计");
            }
            return crate::shortcut::modes::hint(body);
        }
        if scope == self.modes().question.to_string() {
            return Some("u：码点查字、笔画与部件拆字");
        }
        None
    }

    /// 双拼开着时把一段键解成全拼；全拼下为 `None`，调用方原样用键。
    pub(super) fn decode(&self, keys: &str) -> Option<EngineDecoded> {
        if self.zhuyin {
            Some(EngineDecoded::Zhuyin(crate::zhuyin::decode(keys)))
        } else {
            self.shuangpin
                .as_deref()
                .map(|layout| EngineDecoded::Shuangpin(layout.decode_fuzzy(keys, &self.fuzzy)))
        }
    }

    /// 一段键的全部读法：纯双拼（或注音）一条，开了混输时还有全拼与两种打法交替的读法。
    /// 第一条是主读法，拼音行、尾巴与上屏消耗都按它算；其余读法只参与候选与整句比分数。
    pub(super) fn decode_readings(&self, keys: &str) -> Vec<EngineDecoded> {
        match (
            self.zhuyin,
            self.shuangpin.as_deref(),
            self.shuangpin_full_pinyin,
        ) {
            (false, Some(layout), true) => layout
                .decode_mixed(keys, &self.fuzzy)
                .into_iter()
                .map(EngineDecoded::Shuangpin)
                .collect(),
            _ => self.decode(keys).into_iter().collect(),
        }
    }

    /// 光标后剩余拼音的显示形式：双拼先解码；能切就按音节用 `'` 连上，切不动就原样。
    /// 只用形码时剩余段是编码，原样显示。
    pub(super) fn marked_rest(&self, rest: &str) -> String {
        if self.code_only() || (self.shuangpin.is_some() && self.shuangpin_raw_preedit) {
            return rest.to_owned();
        }
        if self.nine_key {
            return self.nine_key_rest(rest);
        }
        match self.decode(rest) {
            Some(decoded) => decoded.marked(),
            None => marked_rest(rest, self.fuzzy_trie.as_ref()),
        }
    }

    /// 带上 emoji 表：表里的普通符号（`≈` `¥`）筛掉、改由符号表出，并上内置的口语叫法；内置的颜文字、符号表与它们的词一起启用。
    pub fn with_emoji(mut self, mut table: EmojiTable) -> Self {
        table.retain(is_emoji);
        table.merge(builtin::emoji_supplement());
        self.emoji = Some(table);
        self.kaomoji = Some(&builtin::KAOMOJI);
        self.symbols = Some(&builtin::SYMBOLS);
        self.companion_words = Some(&builtin::WORDS);
        self.forget_span_cache();
        self
    }

    /// 每次查询最多插入几个 emoji（0–3）；0 关闭，越界值按 3 处理。
    /// 保留词表，重新开启时无需加载；不改变普通候选的排序。
    pub fn set_emoji_limit(&mut self, limit: usize) {
        self.emoji_limit = limit.min(EMOJI_TOTAL);
    }

    /// 每次查询最多插入几个颜文字（0–3），规则同 [`Engine::set_emoji_limit`]。
    pub fn set_kaomoji_limit(&mut self, limit: usize) {
        self.kaomoji_limit = limit.min(EMOJI_TOTAL);
    }

    /// 每次查询最多插入几个符号（0–3），规则同 [`Engine::set_emoji_limit`]。
    pub fn set_symbol_limit(&mut self, limit: usize) {
        self.symbol_limit = limit.min(EMOJI_TOTAL);
    }

    pub fn with_fuzzy(mut self, rules: FuzzyRules) -> Self {
        self.fuzzy_trie = Self::build_fuzzy_trie(&rules);
        self.fuzzy = rules;
        self
    }

    /// 换模糊音规则：格子缓存、拼写纠正缓存与补充音节表随规则一起更新。
    pub fn set_fuzzy(&mut self, rules: FuzzyRules) {
        if self.fuzzy != rules {
            self.forget_span_cache();
            self.correction_cache.borrow_mut().take();
            self.fuzzy_trie = Self::build_fuzzy_trie(&rules);
        }
        self.fuzzy = rules;
    }

    pub fn fuzzy(&self) -> &FuzzyRules {
        &self.fuzzy
    }

    /// 设置显式选区翻译的提供方，独立于自动联想；取消后旧结果不会上屏。
    pub fn set_translation_predictor(&mut self, predictor: Option<Box<dyn Predictor>>) {
        self.cancel_prediction();
        self.panel_translations.clear();
        self.translation_predictor = predictor;
    }

    pub fn with_predictor(mut self, predictor: Box<dyn Predictor>) -> Self {
        self.predictor = predictor;
        self
    }

    /// 运行时换掉 Predictor（菜单开关云联想 / 配置热加载）；正在等的联想一并作废。
    pub fn set_predictor(&mut self, predictor: Box<dyn Predictor>) {
        self.cancel_prediction();
        self.panel_translations.clear();
        self.predictor = predictor;
    }

    /// 收集主词库与附加词库中的单字读音表（供 P2C 生成器构建端侧字音约束与 `head` 行剪枝索引）；
    /// 跳过百万级通用词库以避免冷启动扫描开销（主词库已完整覆盖单字读音）。
    fn extract_single_char_readings(&self) -> Vec<(char, Vec<String>)> {
        let mut map: std::collections::HashMap<char, Vec<String>> =
            std::collections::HashMap::with_capacity(8192);
        for dict in std::iter::once(&self.dictionary).chain(&self.extra_dictionaries) {
            for hit in dict.entries() {
                let mut chars = hit.text.chars();
                if let (Some(ch), None) = (chars.next(), chars.next())
                    && !ch.is_ascii()
                    && hit.syllable_count() == 1
                    && let Some(syl) = hit.syllables().next()
                {
                    let entry = map.entry(ch).or_default();
                    if !entry.iter().any(|s| s == syl) {
                        entry.push(syl.to_owned());
                    }
                }
            }
        }
        map.into_iter().collect()
    }

    /// 挂上同步的整句重打分器（字级 Transformer，查询里当场打分，评测用）。`weight` 是神经分的权重 λ，
    /// `margin` 是参与重排的路径分门槛（nat），`context` 是给模型看的前文字符数；
    /// `None` 用缺省 [`NEURAL_WEIGHT`] / [`NEURAL_MARGIN`] / [`RESCORE_CONTEXT_CHARS`]。
    pub fn with_sentence_scorer(
        mut self,
        mut scorer: Box<dyn SentenceScorer>,
        weight: Option<f64>,
        margin: Option<f64>,
        context: Option<usize>,
    ) -> Self {
        self.generative = scorer.generates();
        if self.generative {
            let readings = self.extract_single_char_readings();
            scorer.attach_readings(&readings);
        }
        self.sentence_scorer = Some(scorer);
        self.rescorer = None;
        self.set_neural_parameters(weight, margin, context);
        self
    }

    /// 挂上异步的整句重打分器：打分在后台线程，查询不等它，壳在停顿后 [`Self::request_rescoring`]、
    /// 结果到了 [`Self::poll_rescoring`] 后再查一次。参数同 [`Self::with_sentence_scorer`]。
    pub fn with_async_sentence_scorer(
        mut self,
        scorer: Box<dyn SentenceScorer>,
        weight: Option<f64>,
        margin: Option<f64>,
        context: Option<usize>,
    ) -> Self {
        self.set_async_sentence_scorer(Some(scorer));
        self.set_neural_parameters(weight, margin, context);
        self
    }

    /// 后台模型（异步重打分、选词模型）每交一次结果就调一下 `wake`：壳拿它叫醒自己的消息循环，不用等下一次轮询。
    /// 模型先接上、后给回调也行。
    pub fn set_rescoring_wake(&self, wake: Option<super::Wake>) {
        self.wake.set(wake);
    }

    /// 运行时换 / 卸异步重打分器（壳里模型在后台加载完才接上，配置关掉就卸）。
    pub fn set_async_sentence_scorer(&mut self, mut scorer: Option<Box<dyn SentenceScorer>>) {
        self.sentence_scorer = None;
        self.generative = scorer.as_ref().is_some_and(|s| s.generates());
        if self.generative
            && let Some(ref mut s) = scorer
        {
            let readings = self.extract_single_char_readings();
            s.attach_readings(&readings);
        }
        let wake = self.wake.clone();
        self.rescorer = scorer.map(|scorer| super::rescoring::RescoreWorker::spawn(scorer, wake));
        *self.neural_cache.borrow_mut() = super::rescoring::NeuralCache::default();
        self.forget_span_cache();
    }

    /// 换一组个人 n-gram 插值参数（回放调参用）；整句格子缓存作废。
    pub fn set_interpolation(&mut self, interpolation: Interpolation) {
        self.interpolation = interpolation;
        self.forget_span_cache();
    }

    pub fn interpolation(&self) -> Interpolation {
        self.interpolation
    }

    /// 换一组整句搜索规模（回放调参用）；格子候选留几条由它决定，缓存作废。
    pub fn set_search_limits(&mut self, limits: SearchLimits) {
        self.search_limits = limits;
        self.forget_span_cache();
    }

    pub fn search_limits(&self) -> SearchLimits {
        self.search_limits
    }

    /// 换一组敲错纠正代价（回放调参用）；整句格子缓存与纠错缓存作废。
    pub fn set_typo_costs(&mut self, costs: TypoCosts) {
        self.typo_costs = costs;
        *self.correction_cache.borrow_mut() = None;
        self.forget_span_cache();
    }

    pub fn typo_costs(&self) -> TypoCosts {
        self.typo_costs
    }

    /// 整句转换与词级排序用的个人部分：学习器的个人 n-gram 配上当前插值参数。
    pub(super) fn personal(&self) -> Personal<'_> {
        Personal {
            ngram: self.learner.user_ngram(),
            interpolation: self.interpolation,
        }
    }

    /// 神经分的权重 λ（0 到 1）。
    pub fn set_neural_weight(&mut self, weight: f64) {
        self.neural_weight = weight.clamp(0.0, 1.0);
        self.forget_span_cache();
    }

    fn set_neural_parameters(
        &mut self,
        weight: Option<f64>,
        margin: Option<f64>,
        context: Option<usize>,
    ) {
        self.neural_weight = weight.unwrap_or(NEURAL_WEIGHT).clamp(0.0, 1.0);
        self.neural_margin = margin.unwrap_or(NEURAL_MARGIN).max(0.0);
        self.neural_context = context.unwrap_or(RESCORE_CONTEXT_CHARS);
        self.forget_span_cache();
    }

    pub fn with_language_model(mut self, model: Box<dyn LanguageModel>) -> Self {
        self.language_model = model;
        self
    }

    /// 静态语言模型（没接就是 [`crate::sentence::NoLanguageModel`]）：评测工具拿它按 [`crate::sentence::segment_text`] 切汉字文本。
    pub fn language_model(&self) -> &dyn LanguageModel {
        &*self.language_model
    }

    pub fn history(&self) -> &InputHistory {
        &self.history
    }

    pub fn history_mut(&mut self) -> &mut InputHistory {
        &mut self.history
    }

    /// 进入 / 离开英文模式。英文模式下 [`Self::query`] 只给英文词表的候选，回车与空格仍由壳原样上屏敲的字母，
    /// 不发云联想，也不把原样上屏记成「不纠这个串」。
    pub fn set_english_mode(&mut self, on: bool) {
        self.english_mode = on;
    }

    pub fn english_mode(&self) -> bool {
        self.english_mode
    }

    /// 随包英文词表（不含用户打过的词）；没装是 `None`。
    pub fn english_words(&self) -> Option<&WordList> {
        self.english.as_ref()
    }

    pub fn with_english(mut self, words: WordList) -> Self {
        self.english = Some(words);
        self
    }

    pub fn with_translator(mut self, translator: Box<dyn Translator>) -> Self {
        self.translator = translator;
        self
    }

    /// 接英文候选用的释义表（英→中）。
    pub fn with_english_translator(mut self, translator: Box<dyn Translator>) -> Self {
        self.english_translator = translator;
        self
    }

    /// 运行时换英→中释义表（下载装上之后）。
    pub fn set_english_translator(&mut self, translator: Box<dyn Translator>) {
        self.english_translator = translator;
    }

    /// 运行时换学习语言的释义表。
    pub fn set_translator(&mut self, translator: Box<dyn Translator>) {
        self.translator = translator;
    }

    pub fn with_mode_keys(mut self, keys: ModeKeys) -> Self {
        self.modes = keys.sanitized();
        self
    }

    /// 非法组合（相同、或不是 v / u / i）整个退回缺省。
    pub fn set_mode_keys(&mut self, keys: ModeKeys) {
        self.modes = keys.sanitized();
    }

    pub fn mode_keys(&self) -> ModeKeys {
        self.modes
    }

    /// 中文模式下给不给英文词与补全（配置 `[general] english_in_chinese`，缺省开）；英文模式不受影响。
    pub fn set_english_in_chinese(&mut self, on: bool) {
        self.english_in_chinese = on;
    }

    pub fn english_in_chinese(&self) -> bool {
        self.english_in_chinese
    }

    /// 中文模式下英文候选（精确词 + 补全）最多几个（配置 `[general] english_max_in_chinese`，缺省
    /// [`ENGLISH_CANDIDATES_MAX`]）。1 只留最靠前的一条，越界按 1 与上限收拢。
    pub fn set_english_max_in_chinese(&mut self, max: usize) {
        self.english_max_in_chinese = max.clamp(1, ENGLISH_CANDIDATES_MAX);
    }

    /// 有中文候选时英文最高排到第几位（配置 `[general] english_min_position`，缺省 1 即不限制）。
    /// 没有中文候选时英文照旧排第一；范围 1–10（每页最多 10 个），越界收拢。
    pub fn set_english_min_position(&mut self, position: usize) {
        self.english_min_position = position.clamp(1, 10);
    }

    /// 中英混输里中文候选是否总排在英文词前面（配置 `[general] chinese_first`，缺省关）。
    /// 关着时拼音「不像话」的输入英文词排第一（`hello` 先英文再 荷兰咯）；开了英文词固定第二。
    pub fn set_chinese_first(&mut self, on: bool) {
        self.chinese_first = on;
    }

    pub fn chinese_first(&self) -> bool {
        self.chinese_first
    }

    /// 英文候选旁显示音标（配置 `[general] show_english_pronunciation`，缺省关）。
    /// 关着时英文候选不带音标，与加这个功能之前完全一样。
    pub fn set_show_english_pronunciation(&mut self, on: bool) {
        self.show_english_pronunciation = on;
    }

    pub fn show_english_pronunciation(&self) -> bool {
        self.show_english_pronunciation
    }

    /// 英文音标表（随包 `english-ipa.qj`，`WordList::pronunciations_from_path` 读）。没设或设为空就不显示任何音标。
    /// 重复设置会换掉旧表——热加载时改的是同一个文件。
    pub fn set_english_pronunciations(&mut self, table: Option<WordList>) {
        self.english_pronunciations = table;
    }

    pub fn english_pronunciations(&self) -> Option<&WordList> {
        self.english_pronunciations.as_ref()
    }

    /// 拼写纠错开关（配置 `[general] spelling_correction`，缺省开）。关掉后拼音只按敲的原样（与模糊音）读：
    /// 不做整段纠正，整句词图也不加敲错边，学来的敲错表不再起作用（表本身留着）。
    pub fn set_spelling_correction(&mut self, on: bool) {
        if self.spelling_correction != on {
            self.spelling_correction = on;
            *self.correction_cache.borrow_mut() = None;
            self.forget_span_cache();
        }
    }

    pub fn spelling_correction(&self) -> bool {
        self.spelling_correction
    }

    /// 中西文之间是否自动补空格（配置 `[general] auto_space`，缺省关）。
    pub fn set_auto_space(&mut self, on: bool) {
        self.auto_space = on;
    }

    pub fn auto_space(&self) -> bool {
        self.auto_space
    }

    /// 中文模式下 Shift+字母是否进组句缓冲区（配置 `[general] shift_letter`，缺省关）。
    /// 开着时大写按小写参与匹配、原样上屏时还原，`Cpan` 与 `cpan` 一样出「C盘」；
    /// 关着时壳直接把大写字母交给应用，进这里的字母就按它自己的样子匹配。
    pub fn set_shift_letter_compose(&mut self, on: bool) {
        self.shift_letter_compose = on;
    }

    pub fn shift_letter_compose(&self) -> bool {
        self.shift_letter_compose
    }

    pub fn with_input_logger(mut self, logger: Box<dyn InputLogger>) -> Self {
        self.logger.replace(logger);
        self
    }

    /// 运行时换输入日志的落盘方（开关、清空之后）。旧的先 flush。
    pub fn set_input_logger(&mut self, logger: Box<dyn InputLogger>) {
        self.logger.flush();
        self.logger.replace(logger);
    }

    pub fn input_logger_mut(&mut self) -> &mut dyn InputLogger {
        self.logger.inner_mut()
    }

    /// 符号面板「常用」按这份记录排，从面板上屏的条目记进去（见 [`Self::commit`]）。
    pub fn with_panel_history(mut self, history: Box<dyn PanelHistory>) -> Self {
        self.panel_history = history;
        self
    }

    pub fn with_usage_meter(mut self, meter: Box<dyn UsageMeter>) -> Self {
        self.meter = meter;
        self
    }

    /// 上屏记不记进输入统计。壳把输入引到自己的工具框（快捷翻译的原文、常用语编辑框）时关掉：
    /// 那些字不进应用，算进「打了多少字」就虚高了；学习照常（选词是真的）。
    pub fn set_metered(&mut self, metered: bool) {
        self.metered = metered;
    }

    /// 输入统计的汇总（偏好设置「统计」页）。
    pub fn usage_summary(&self) -> UsageSummary {
        self.meter.summary()
    }

    pub fn with_vocabulary_tracker(mut self, tracker: Box<dyn VocabularyTracker>) -> Self {
        self.vocabulary = tracker;
        self
    }

    pub fn with_gloss_filler(mut self, filler: Box<dyn GlossFiller>) -> Self {
        self.gloss_filler = filler;
        self
    }

    /// 运行时换释义兜底（随云联想开关）。
    pub fn set_gloss_filler(&mut self, filler: Box<dyn GlossFiller>) {
        self.gloss_filler = filler;
    }

    pub fn learning_language(&self) -> Language {
        self.translator.language()
    }
}
