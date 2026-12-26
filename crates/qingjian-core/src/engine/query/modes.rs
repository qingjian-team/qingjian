//! 拼音以外的几种查询：表达式（`v`）、原样字母、英文模式、问字（`?`）。

use std::time::{Duration, Instant};

use crate::engine::{ENGLISH_MODE_CANDIDATES, Learner};
use crate::{Candidate, CandidateKind, CandidateList, Engine, Query, Timings, english, shortcut};

/// 问字模式里拆字最多出几个候选（短前缀能命中几千个字）。
const CHAIZI_LIMIT: usize = 50;

impl Engine {
    /// 表达式模式（`v` 开头）：不解析拼音，候选是算式结果 / 中文数字，再加上整段是英文词的情况（`very`）。
    /// preedit 原样显示输入。
    pub(in crate::engine) fn query_expression(
        &self,
        scope: &str,
        rest: String,
        start: Instant,
    ) -> Query {
        let body = scope.strip_prefix(self.modes().expression).unwrap_or(scope);
        // `vts;` 与 `vts` 等价，`vts;2026-11-05` 按指定日期算：分号后面是参数
        let mut items = match shortcut::generated_call(body) {
            Some((keyword, args)) => self.generated_candidates(keyword, args),
            None => {
                let now = jiff::ZonedDateTime::now();
                // 参数位置上打了 `cb`：按剪贴板来源取一份；子模式仍然只看输入法状态，
                // 不因为开关打开就多认 `vbit:` 这类东西
                shortcut::candidates_with_modes_and_clipboard(
                    scope,
                    self.modes().expression,
                    &now,
                    self.expression_sub_modes(),
                    if self.v_clipboard_cb {
                        Some(self.clipboard.as_ref())
                    } else {
                        None
                    },
                    self.reigns.as_ref(),
                )
            }
        };
        // 子模式候选右边那行说明也是中文（「平均数」「降序」）：输出繁体时一起转，
        // 只动快捷候选，英文候选的音标不碰
        if self.traditional.is_on() {
            for item in &mut items {
                if item.kind == CandidateKind::Shortcut
                    && let Some(label) = item.reading.as_ref()
                {
                    item.reading = Some(self.traditional.convert_remember(label));
                }
            }
        }
        if let Some(candidate) = self.english_word_candidate(scope) {
            items.push(candidate);
        }
        // 预览色块只属于颜色子模式，并且从查询参数自己算（保留透明度）；
        // 不按首选候选的文字猜，别的查询 / 自定义短语里出现 #bad 也不会画色块。
        let swatch = self
            .expression_sub_modes()
            .then(|| match shortcut::modes::parse(body) {
                Some(shortcut::modes::Mode::Color { args }) => shortcut::color::swatch(args),
                _ => None,
            })
            .flatten();
        Query {
            segmentations: Vec::new(),
            spelled: 0,
            candidates: CandidateList { items },
            tail: scope.to_owned(),
            text: self.composition.text().to_owned(),
            cursor: self.composition.cursor(),
            rest,
            decoded_keys: self.shuangpin.is_some() || self.zhuyin,
            shuangpin_raw_preedit: false,
            shuangpin_raw_window: false,
            typed_display: None,
            typed_case: None,
            pinyin_choices: Vec::new(),
            correction: None,
            aux: None,
            syllable_aux: Vec::new(),
            held: String::new(),
            swatch,
            timings: Timings {
                parse: Duration::ZERO,
                lookup: Duration::ZERO,
                rank: start.elapsed(),
            },
        }
    }

    /// 英文直输段：首选就是原文（`no-way`），空格 / 回车都上屏它；preedit 原样显示。
    /// 原文是「用户名@」（`qingjian@`、`zhang.san@q`）时后面跟常见邮箱的整个地址，不记学习。
    pub(in crate::engine) fn query_raw(&self, scope: &str, rest: String, start: Instant) -> Query {
        // 直输段的首选也是英文词（`hello` 打出来原样上屏），音标照给
        let mut items = vec![self.english_candidate(scope)];
        items.extend(
            crate::email_completions(scope)
                .into_iter()
                .map(|completion| Candidate {
                    text: format!("{scope}{}", completion.insert),
                    kind: CandidateKind::Shortcut,
                    syllables: Vec::new(),
                    reading: None,
                    translation: None,
                    aux_code: None,
                    comment: None,
                    misreading: Vec::new(),
                }),
        );
        Query {
            segmentations: Vec::new(),
            spelled: 0,
            candidates: CandidateList { items },
            tail: scope.to_owned(),
            text: self.composition.text().to_owned(),
            cursor: self.composition.cursor(),
            rest,
            decoded_keys: self.shuangpin.is_some() || self.zhuyin,
            shuangpin_raw_preedit: false,
            shuangpin_raw_window: false,
            typed_display: None,
            typed_case: None,
            pinyin_choices: Vec::new(),
            correction: None,
            aux: None,
            syllable_aux: Vec::new(),
            held: String::new(),
            swatch: None,
            timings: Timings {
                parse: Duration::ZERO,
                lookup: Duration::ZERO,
                rank: start.elapsed(),
            },
        }
    }

    /// 英文模式：敲的字母原样显示，候选是英文词表的精确词、前缀补全与拼错纠正（见 [`english::suggest`]），
    /// 词表没装就没有候选。emoji 照配，但排在所有词后面：选词靠上下键，emoji 夹在词中间会挡路。
    pub(in crate::engine) fn query_english(
        &self,
        scope: &str,
        rest: String,
        start: Instant,
    ) -> Query {
        let mut items: Vec<Candidate> = english::suggest(
            &self.english_lists(),
            scope,
            |text| self.learner.weight(text),
            ENGLISH_MODE_CANDIDATES,
        )
        .into_iter()
        .map(|text| self.english_candidate(&text))
        .collect();
        self.insert_emoji(&mut items);
        items.sort_by_key(|c| c.kind.follows_word());
        Query {
            segmentations: Vec::new(),
            spelled: 0,
            candidates: CandidateList { items },
            tail: scope.to_owned(),
            text: self.composition.text().to_owned(),
            cursor: self.composition.cursor(),
            rest,
            decoded_keys: self.shuangpin.is_some() || self.zhuyin,
            shuangpin_raw_preedit: false,
            shuangpin_raw_window: false,
            typed_display: None,
            typed_case: None,
            pinyin_choices: Vec::new(),
            correction: None,
            aux: None,
            syllable_aux: Vec::new(),
            held: String::new(),
            swatch: None,
            timings: Timings {
                parse: Duration::ZERO,
                lookup: Duration::ZERO,
                rank: start.elapsed(),
            },
        }
    }

    /// 问字模式（问字键或 `?` 开头）：十六进制码点（`u4e00`、`u+1f600`）本地直接给出那个字符；
    /// 整段是英文词时（`unchanged`）先给英文候选，再跟按部件读音拆出的字（`umumu` → 林，见 [`crate::chaizi`]）；
    /// 都不是时 preedit 显示前缀加切分好的问题拼音，答案等云端。
    pub(in crate::engine) fn query_question(
        &self,
        scope: &str,
        rest: String,
        start: Instant,
    ) -> Query {
        let body = self.modes().question_body(scope, self.zhuyin);
        let prefix = &scope[..scope.len() - body.len()];
        let (candidates, tail) = match shortcut::unicode_form(body) {
            Some(text) => (
                CandidateList {
                    items: vec![Candidate {
                        text,
                        kind: CandidateKind::Shortcut,
                        syllables: Vec::new(),
                        reading: None,
                        translation: None,
                        aux_code: None,
                        comment: None,
                        misreading: Vec::new(),
                    }],
                },
                scope.to_owned(),
            ),
            None => {
                // u 开头的英文词不当成问字问题：原样给词，空格可直接上屏
                let english = self.english_word_candidate(scope);
                // 英文词归英文词，字照旧跟在后面：`uh` 既是英文的 uh，也是「一」——
                // 那是笔画输入最基础的入口，不能因为撞上一个英文词就一条字都不给。
                // `unchanged` 这类长词前面不相干，弱匹配由 `lookup` 的门槛挡着。
                // 双拼下额外按双拼方案解码部件读音（如小鹤 `Uhoho` → `huohuo` → 炎、`Uujuj` → `shanshan` → 屾），
                // 同时保留原样全拼与笔画输入（合并去重）。
                let mut tail = if english.is_some() {
                    scope.to_owned()
                } else {
                    format!("{prefix}{}", self.marked_rest(body))
                };
                let mut items: Vec<Candidate> = english.into_iter().collect();
                let raw_chaizi = self.chaizi_candidates(body);
                if let Some((decoded_body, marked)) = self.shuangpin_chaizi_decoded(body)
                    && decoded_body != body
                {
                    let decoded_chaizi = self.chaizi_candidates(&decoded_body);
                    let short_strokes = body.len() <= 2
                        && body
                            .bytes()
                            .all(|b| matches!(b, b'h' | b's' | b'p' | b'n' | b'z'));
                    let (primary, secondary) = if decoded_chaizi.is_empty() || short_strokes {
                        (raw_chaizi, decoded_chaizi)
                    } else {
                        if items.is_empty() {
                            tail = format!("{prefix}{marked}");
                        }
                        (decoded_chaizi, raw_chaizi)
                    };
                    for cand in primary.into_iter().chain(secondary) {
                        if !items.iter().any(|existing| existing.text == cand.text) {
                            items.push(cand);
                        }
                    }
                } else {
                    items.extend(raw_chaizi);
                }
                if scope == shortcut::UUID_KEYWORD {
                    items.extend(self.generated_candidates(shortcut::UUID_KEYWORD, ""));
                }
                // `u` 开头的英文词（`upsilon`）走的是问字模式，不经过拼音的附加候选；
                // 词表里有它，符号表里也有它，这里同样把配给它的符号补上。
                self.insert_emoji(&mut items);
                (CandidateList { items }, tail)
            }
        };
        Query {
            segmentations: Vec::new(),
            spelled: 0,
            candidates,
            tail,
            text: self.composition.text().to_owned(),
            cursor: self.composition.cursor(),
            rest,
            decoded_keys: self.shuangpin.is_some() || self.zhuyin,
            shuangpin_raw_preedit: false,
            shuangpin_raw_window: false,
            typed_display: None,
            typed_case: None,
            pinyin_choices: Vec::new(),
            correction: None,
            aux: None,
            syllable_aux: Vec::new(),
            held: String::new(),
            swatch: None,
            timings: Timings {
                parse: start.elapsed(),
                lookup: Duration::ZERO,
                rank: Duration::ZERO,
            },
        }
    }

    /// 整段输入在英文词表（用户词表优先、随包词表在后）精确命中时的候选。
    /// 表达式（`very`）与问字（`unchanged`）两种前缀模式共用：前缀字母不拼拼音，整段是词就让用户直接上屏。
    pub(in crate::engine) fn english_word_candidate(&self, scope: &str) -> Option<Candidate> {
        let code = scope.to_ascii_lowercase();
        let word = self
            .english_lists()
            .iter()
            .find_map(|words| words.get(&code))?;
        Some(self.english_candidate(word))
    }

    /// 英文候选：词面 + 音标（`[general] show_english_pronunciation` 打开时才填）。
    ///
    /// 音标走 `reading` 字段——平台层的 annotation 渲染本来就把 `reading` 画在候选词后面
    /// （问字模式的带调拼音走同一条路）。中文候选从不设 `reading`，所以这条只影响英文候选。
    /// 查不到音标（CMUdict 没收的派生词形）就留 `None`，候选照常显示。
    pub(in crate::engine) fn english_candidate(&self, word: &str) -> Candidate {
        Candidate {
            text: word.to_owned(),
            kind: CandidateKind::English,
            syllables: Vec::new(),
            reading: self.english_pronunciation(word),
            translation: None,
            aux_code: None,
            comment: None,
            misreading: Vec::new(),
        }
    }

    /// 英文词的音标，`[general] show_english_pronunciation` 关着或查不到时为 `None`。
    ///
    /// 查询按小写码（`Company` / `company` 同一份数据），`reading` 里存的是 `/ˈkʌmpəni/` 原样。
    fn english_pronunciation(&self, word: &str) -> Option<String> {
        if !self.show_english_pronunciation {
            return None;
        }
        self.english_pronunciations
            .as_ref()
            .and_then(|table| table.pronunciation(&word.to_ascii_lowercase()))
            .map(str::to_owned)
    }

    /// 中文候选的译文如果是英文词（`你好` → `int. hello`），给它补上音标。
    ///
    /// 只认**单条英文词**：译文是短语（`look after`）、带标点的句子（`it's fine.`）都不注——
    /// 音标表按单词收，整句查不到还容易在半截上乱标。日语译文走假名那条路（`Sense::reading`），
    /// 别的语言直接跳过。
    pub(in crate::engine) fn annotate_pronunciation(&self, translation: &mut crate::Translation) {
        if !self.show_english_pronunciation || translation.language != crate::Language::English {
            return;
        }
        for sense in translation.senses_mut() {
            sense.pronunciation = self.english_pronunciation(sense.text.trim());
        }
    }

    /// `keyword`（`uuid` / `ts`）的候选：这段组句第一次查时生成，之后反复查都是同一组，换了词才重新生成。
    ///
    /// 缓存键带上参数：`vts` 与 `vts;2026-11-05` 是两组不同的值，不能互相命中。
    fn generated_candidates(&self, keyword: &'static str, args: &str) -> Vec<Candidate> {
        let key = format!("{keyword};{args}");
        let mut cache = self.generated_forms.borrow_mut();
        if cache.as_ref().is_none_or(|(cached, _)| cached != &key) {
            let forms = shortcut::generated_forms(keyword, args, &jiff::ZonedDateTime::now())
                .unwrap_or_default();
            *cache = Some((key, forms));
        }
        let forms = cache
            .as_ref()
            .map(|(_, forms)| forms.clone())
            .unwrap_or_default();
        shortcut::as_candidates(forms)
    }
    /// 双拼问字拆字解码：把 `body` 按当前双拼方案解成全拼部件读音（无分隔串 + 带 `'` 显示串）。
    /// 至少解出一个完整双拼音节且无断尾时才返回（纯单键/纯声母简拼回退不接管笔画与码点）。
    pub(in crate::engine) fn shuangpin_chaizi_decoded(
        &self,
        body: &str,
    ) -> Option<(String, String)> {
        let layout = self.shuangpin.as_deref()?;
        if body.len() < 2 || !body.chars().all(|c| layout.is_key(c) || c == '\'') {
            return None;
        }
        let decoded = layout.decode_fuzzy(body, &self.fuzzy);
        if !decoded.tail().is_empty()
            || decoded.pinyin().is_empty()
            || !decoded.units().iter().any(|u| u.complete)
        {
            return None;
        }
        let flat: String = decoded.pinyin().chars().filter(|&c| c != '\'').collect();
        Some((flat, decoded.marked()))
    }

    /// 按部件读音、笔画或两者混着找出的字，带上这个字最常见的读音（有声调的标上调号），生僻字也知道怎么念。
    fn chaizi_candidates(&self, keys: &str) -> Vec<Candidate> {
        let Some(table) = self.char_tables.get() else {
            return Vec::new();
        };
        table
            .lookup(keys, CHAIZI_LIMIT)
            .into_iter()
            .map(|hit| {
                let syllables = if !hit.reading.is_empty()
                    && hit.reading.bytes().all(|b| b.is_ascii_alphabetic())
                {
                    vec![hit.reading.to_owned()]
                } else {
                    Vec::new()
                };
                Candidate {
                    text: hit.ch.to_string(),
                    kind: CandidateKind::Shortcut,
                    syllables,
                    // 设置里关掉「u 模式笔顺提示」（`[general] u_mode_stroke_hint`）时整行小字都不要。
                    // 笔画打错位的那一批（`Tier::Fuzzy`）旁边给标准笔顺，让用户照着补对；
                    // 那是纯文本，不夹任何标记字符。
                    reading: if !self.u_stroke_hint {
                        None
                    } else if hit.tier == crate::chaizi::Tier::Fuzzy {
                        table.strokes_of(hit.ch).map(str::to_owned).or_else(|| {
                            Some(qingjian_dictionary::marked(
                                hit.reading,
                                crate::zhuyin::tone::usual(hit.ch, hit.reading),
                            ))
                        })
                    } else {
                        Some(qingjian_dictionary::marked(
                            hit.reading,
                            crate::zhuyin::tone::usual(hit.ch, hit.reading),
                        ))
                    },
                    translation: None,
                    aux_code: None,
                    comment: None,
                    misreading: Vec::new(),
                }
            })
            .collect()
    }
}
