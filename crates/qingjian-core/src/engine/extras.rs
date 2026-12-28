//! 附加候选：日期时间等快捷项、中英混输的英文词与补全、emoji 与颜文字、符号。

use super::{
    ENGLISH_COMPLETIONS, Engine, Learner, MIN_COMPLETION_FREQUENCY, MIN_COMPLETION_LETTERS,
};
use crate::candidate::{Candidate, CandidateKind};
use crate::custom_phrase::{CustomPhrase, expand_variables};
use crate::emoji::EmojiTable;
use crate::engine::constants::SENTENCE_CANDIDATES;
use crate::shortcut;
use qingjian_dictionary::WordList;

/// emoji、颜文字、符号只配给前几个候选，每个词最多几个。
/// 颜文字宽，一个词只跟一个，免得把横排撑长。
const EMOJI_SCAN: usize = 5;
const EMOJI_PER_WORD: usize = 2;
const KAOMOJI_PER_WORD: usize = 1;

/// 「日期 / 时间 / 星期」这几个词排在前几条里才跟快捷写法（同 emoji 配词的范围；九宫格 7474 的日期常排第四）：再往后多半是长输入的前缀词。
const KEYWORD_SCAN: usize = 5;

/// 快捷写法最多几条紧跟第一个词（sj 的十五条全插在前面，会把简拼原来第一页的
/// 词——世纪、时间——整片推到后面去）。其余垫到候选末尾。
const INLINE_SHORTCUTS: usize = 3;

impl Engine {
    /// 叹词的标准音（嗯 ng、哼 hng、噷 hm）不是拼音音节（音节表不收叹词写法，`n` / `m` 要留给简拼），
    /// 整段正好是这几个键时按快捷候选给（#880）。双拼里 `ng` 是 neng，能 留在第一、嗯 排第二；
    /// hm / hng 在双拼里是别的音、注音里不是这些键，都不给。
    fn insert_interjection(&self, items: &mut Vec<Candidate>, scope: &str) {
        if self.zhuyin {
            return;
        }
        let shuangpin = self.shuangpin.is_some();
        let (text, at) = match scope {
            "ng" => ("嗯", usize::from(shuangpin)),
            "hng" if !shuangpin => ("哼", 0),
            // hm 也是 好吗 一类的简拼
            "hm" if !shuangpin => ("噷", 1),
            _ => return,
        };
        // 已经有这个字（九宫格选定了 ng、或词库按别的读音带出来排在后面）就挪上来，不另插一个
        let candidate = match items.iter().position(|c| c.text == text) {
            Some(found) if found <= at => return,
            Some(found) => items.remove(found),
            None => Candidate {
                text: text.to_owned(),
                kind: CandidateKind::Shortcut,
                syllables: Vec::new(),
                reading: None,
                translation: None,
                aux_code: None,
                comment: None,
                misreading: Vec::new(),
            },
        };
        items.insert(at.min(items.len()), candidate);
    }

    /// 精确匹配自定义输入码时，数字键应选择候选（O(1) 哈希索引查询）。
    pub(super) fn has_custom_phrase(&self) -> bool {
        !self.english_mode && self.has_enabled_custom_phrase(self.composition.scope())
    }

    /// 指定输入码下是否有至少一条启用的自定义短语（O(1)）。
    pub(super) fn has_enabled_custom_phrase(&self, scope: &str) -> bool {
        self.custom_phrases_by_code.contains_key(scope)
    }

    /// 所有普通候选完成排序后，按位置与权重插入当前输入码下的自定义短语，
    /// 后面跟短语同字的普通候选去掉，免得同一个词出两遍：
    /// - 未指定 `position`（`None`）的短语按权重从高到低排在最前面；
    /// - 指定 `position`（1–9）的短语按 `(position, Reverse(weight))` 分组插入对应 1-based 槽位，
    ///   超出当前候选数时顺延末尾不留空槽；
    /// - 插入完成后按实际下标刷新每个自定义短语的 `CandidateKind::Custom(idx + 1)`。
    ///
    /// 英文模式下只出内容不含汉字的短语：`dont` → `don't` 该生效，但中文短语（含在中文模式里右键
    /// 「置顶」按拼音加的那条，如 `he` → 和）在英文模式按空格上屏就是中文，与英文候选的语义冲突（#763）。
    /// 时间变量（`{year}` 这类）在这里按当时的时间换掉，候选窗显示与上屏的是同一串。
    pub(super) fn insert_custom_phrases(&self, items: &mut Vec<Candidate>) {
        let phrases = self.scope_phrases();
        if phrases.is_empty() {
            return;
        }
        let now = jiff::ZonedDateTime::now();
        let expanded: Vec<(String, &CustomPhrase)> = phrases
            .into_iter()
            .map(|phrase| (expand_variables(&phrase.text, &now).into_owned(), phrase))
            .collect();
        let dedup: std::collections::HashSet<&str> =
            expanded.iter().map(|(text, _)| text.as_str()).collect();
        items.retain(|c| !dedup.contains(c.text.as_str()));

        let make_candidate = |(text, phrase): (String, &CustomPhrase)| Candidate {
            text,
            kind: CandidateKind::Custom(1),
            syllables: Vec::new(),
            reading: None,
            translation: None,
            aux_code: None,
            comment: phrase.comment.clone(),
            misreading: Vec::new(),
        };

        let mut head = Vec::new();
        let mut positioned: Vec<(usize, Candidate)> = Vec::new();
        for (text, phrase) in expanded {
            let pos = phrase.position;
            let candidate = make_candidate((text, phrase));
            match pos {
                None => head.push(candidate),
                Some(pos) => positioned.push((pos, candidate)),
            }
        }
        if !head.is_empty() {
            items.splice(0..0, head);
        }
        // `positioned` 已按 `(pos, Reverse(weight))` 排好序，按相同 `pos` 分组整段插入以保持同位权重降序。
        let mut cursor = 0;
        while cursor < positioned.len() {
            let pos = positioned[cursor].0;
            let mut end = cursor + 1;
            while end < positioned.len() && positioned[end].0 == pos {
                end += 1;
            }
            let target = pos.saturating_sub(1).min(items.len());
            let group = positioned[cursor..end].iter().map(|(_, c)| c.clone());
            items.splice(target..target, group);
            cursor = end;
        }
        for (i, candidate) in items.iter_mut().enumerate() {
            if matches!(candidate.kind, CandidateKind::Custom(_)) {
                candidate.kind = CandidateKind::Custom(i + 1);
            }
        }
    }

    /// 当前输入码下出候选的短语（O(1) 哈希索引取回）：先排无固定位置（按权重降序），
    /// 再排指定位置的（按位置升序、同位置按权重降序），平手保持列表序。
    pub(super) fn scope_phrases(&self) -> Vec<&CustomPhrase> {
        let Some(indices) = self.custom_phrases_by_code.get(self.composition.scope()) else {
            return Vec::new();
        };
        let mut phrases: Vec<&CustomPhrase> = indices
            .iter()
            .filter_map(|&idx| self.custom_phrases.get(idx))
            .filter(|p| !self.english_mode || !p.text.chars().any(crate::sentence::is_han))
            .collect();
        phrases.sort_by_key(|p| {
            (
                p.position.is_some(),
                p.position.unwrap_or(0),
                std::cmp::Reverse(p.weight),
            )
        });
        phrases
    }

    /// 独立的日历缩写优先展示整组格式，其余快捷候选跟在本地首选之后。
    ///
    /// 双拼 / 注音里 `jq` / `jr` / `sj` / `xq` / `rq` 是日常高频完整音节编码（如小鹤 `jq` = jiu「就 / 旧 / 久 / 九」），
    /// 不按原键触发日历缩写（#1333）；全拼下受 `[general] calendar_shortcuts` 控制（缺省开），
    /// 整组前置（`calendar_shortcuts_first`）同样只在全拼开启日历缩写时生效。
    pub(super) fn insert_shortcuts(&self, items: &mut Vec<Candidate>, scope: &str) {
        let now = jiff::ZonedDateTime::now();
        let phonetic_only = self.shuangpin.is_none() && !self.zhuyin && self.code.is_none();
        let allow_calendar = self.calendar_shortcuts && self.shuangpin.is_none() && !self.zhuyin;
        if allow_calendar
            && self.calendar_group_first
            && phonetic_only
            && self.composition.rest().is_empty()
            && let Some(forms) = shortcut::calendar_forms(scope, &now)
        {
            items.splice(..0, shortcut::as_candidates(forms));
            return;
        }
        let expression_char =
            if self.zhuyin && crate::zhuyin::layout::map_key(self.modes().expression).is_some() {
                '\0'
            } else {
                self.modes().expression
            };
        self.insert_interjection(items, scope);
        let shortcuts = shortcut::candidates_with_options(
            scope,
            expression_char,
            &now,
            allow_calendar,
            true,
            if self.v_clipboard_cb {
                Some(self.clipboard.as_ref())
            } else {
                None
            },
            self.reigns.as_ref(),
        );
        if shortcuts.is_empty() {
            return;
        }
        let inline = shortcuts.len().min(INLINE_SHORTCUTS);
        let (head, tail) = shortcuts.split_at(inline);
        let position = items.len().min(1);
        items.splice(position..position, head.iter().cloned());
        items.extend(tail.iter().cloned());
    }

    /// 全拼打出了「日期 / 时间 / 星期」（排在前 [`KEYWORD_SCAN`] 个词里，配的 emoji 这些不算）：对应的快捷写法
    /// 紧跟在这个词后面、排在它的 emoji 之前，所以要在配 emoji 之后调。
    /// 已经有快捷候选（`rq` 出的）就不再加，免得同一组写法出两遍。
    pub(super) fn insert_keyword_shortcuts(&self, items: &mut Vec<Candidate>) {
        if items.iter().any(|c| c.kind == CandidateKind::Shortcut) {
            return;
        }
        // 关闭日历快捷缩写（或双拼下不按原键触发）时，单打 `rq` / `sj` / `xq` 通过简拼命中的「日期 / 时间 / 星期」
        // 不再顺手把日历候选补回来；完整打出 `riqi` / `shijian` / `xingqi` 仍正常扩展（#1333）。
        if (!self.calendar_shortcuts || self.shuangpin.is_some())
            && shortcut::is_calendar_abbreviation(self.composition.scope())
        {
            return;
        }
        let now = jiff::ZonedDateTime::now();
        let found = items
            .iter()
            .enumerate()
            .filter(|(_, c)| {
                !matches!(
                    c.kind,
                    CandidateKind::Emoji | CandidateKind::Kaomoji | CandidateKind::Symbol
                )
            })
            .take(KEYWORD_SCAN)
            .find_map(|(i, c)| {
                let forms = shortcut::keyword_forms(&c.text, &now);
                (!forms.is_empty()).then_some((i, forms))
            });
        if let Some((index, forms)) = found {
            let candidates = shortcut::as_candidates(forms);
            let inline = candidates.len().min(INLINE_SHORTCUTS);
            let (head, tail) = candidates.split_at(inline);
            let position = index + 1;
            items.splice(position..position, head.iter().cloned());
            items.extend(tail.iter().cloned());
        }
    }

    /// 这段字母下用户选首个中文词（`key` → 可以）比选英文词 `word` 的次数多：中文留在第一，英文让到后面。
    /// 仲裁只看字面键：`wenti` 下选的 问题 不能隔着 `went` 把英文词顶下去，
    /// 打的正是这个英文时它得留在第一——同一段字母上选过中文的照旧算。
    pub(super) fn prefers_chinese_lead(
        &self,
        items: &[Candidate],
        keys: &str,
        word: Option<&str>,
    ) -> bool {
        let chosen = items
            .first()
            .filter(|c| c.kind == CandidateKind::Chinese)
            .map_or(0, |c| self.learner.choice_weight(keys, &c.text));
        chosen > word.map_or(0, |w| self.learner.weight(w))
    }

    /// 中英混输：整段输入是英文词就把它加进候选。
    /// 缺省作为拼音「不像话」（切不动、或除末尾外还有声母缩写 / 残缺音节）时排第一，否则排第二；
    /// 开了中文优先（`chinese_first`）整句 / 首个中文候选已经在前，英文词排第二。没有中文候选时总在第一。
    /// 两字母英文词（`mp` → MP、`wm` → Wm、`cf` → cf）太短、中文模式下几乎总是在打双声母简拼，
    /// 未选过时让中文先；用户选过一次该英文词（`english_weight > 0`）即恢复首位。
    /// 整段不是精确英文词（仅前缀补全）且中文已有整词逐音节覆盖全部输入时（`wsm` → 为什么），
    /// 补全不抢中文首位；仅末尾落单声母且中文已有整词时（`shij` / `wod` / `dans`）不出补全。
    pub(super) fn insert_english(
        &self,
        items: &mut Vec<Candidate>,
        unlikely_pinyin: bool,
        whole_chinese: bool,
        suppress_completions: bool,
    ) {
        if !self.english_in_chinese {
            return;
        }
        let lists = self.english_lists();
        if lists.is_empty() {
            return;
        }
        let text = self.composition.scope();
        if text.contains('\'') {
            return;
        }
        let word = lists.iter().find_map(|words| words.get(text));
        // 拼音再不像话，中文首选也是他自己教的
        let chinese_leads = self.prefers_chinese_lead(items, text, word);
        let english_weight = word.map_or(0, |w| self.learner.weight(w));
        // 两字母英文词（元素符号 Wm / Hz、缩写 MP / cf / cs 等）在中文模式下几乎总是双声母简拼，
        // 未选过时让中文先；选过一次（`english_weight > 0`）后照旧排第一（如 OK / cd）。
        let short_english = english_weight == 0 && text.len() <= 2;
        // 整段不是精确英文词、只是补全时，中文已有整词覆盖全部输入就不抢第一
        let english_first = !self.chinese_first
            && unlikely_pinyin
            && !chinese_leads
            && !short_english
            && (word.is_some() || !whole_chinese);
        let mut position = if items.is_empty() || english_first {
            0
        } else {
            1
        };
        let mut budget = self.english_max_in_chinese;
        if let Some(word) = word {
            items.insert(position, self.english_candidate(word));
            position += 1;
            budget -= 1;
        }
        // 英文补全：拼音不像话时（`compa` 切成 co'm'pa），整段多半是在打英文词的前面几个字母，补全紧跟在精确词之后；
        // 个人词表在前且不限词频，随包表过滤掉低于 MIN_COMPLETION_FREQUENCY 的冷门词。
        if !suppress_completions
            && unlikely_pinyin
            && budget > 0
            && text.len() >= MIN_COMPLETION_LETTERS
        {
            let mut budget = budget.min(ENGLISH_COMPLETIONS);
            let bundled = self.english.as_ref().map(std::ptr::from_ref);
            for words in &lists {
                let is_bundled = bundled == Some(std::ptr::from_ref(*words));
                for word in words.complete(text, budget) {
                    // 词频 0 是词表里手工收录的技术词（TailwindCSS / kubectl 等），按 Zipf 3.0 放行；
                    // 有真实 wordfreq 统计但低于门槛的生僻词才过滤
                    if is_bundled {
                        let freq = words.frequency(&word.to_ascii_lowercase()).unwrap_or(0);
                        if freq > 0 && freq < MIN_COMPLETION_FREQUENCY {
                            break;
                        }
                    }
                    if items
                        .iter()
                        .any(|c| c.kind == CandidateKind::English && c.text == word)
                    {
                        continue;
                    }
                    items.insert(position, self.english_candidate(word));
                    position += 1;
                    budget -= 1;
                }
                if budget == 0 {
                    break;
                }
            }
        }
    }

    /// 有中文候选时保证英文块不早于第 `english_min_position` 位（配置 `[general] english_min_position`，
    /// 缺省 1 即不限制）。在整句、截断备选整句、单字首页保底等改变前排候选数的步骤之后再调一次，
    /// 防止前排删词把英文块往前顺移；只把早于目标位的英文段（连同紧随其后的 emoji / 颜文字 / 符号）
    /// 按原序往后挪，已被降权到目标位之后的英文不动。没有中文候选（`github`）时英文照旧在最前。
    pub(super) fn place_english(&self, items: &mut Vec<Candidate>) {
        if self.english_min_position <= 1
            || !items
                .iter()
                .any(|c| matches!(c.kind, CandidateKind::Chinese | CandidateKind::Sentence))
        {
            return;
        }
        let target = self.english_min_position - 1;
        let scan_end = target.min(items.len());
        if !items[..scan_end]
            .iter()
            .any(|c| c.kind == CandidateKind::English)
        {
            return;
        }
        let mut kept = Vec::with_capacity(items.len());
        let mut moved = Vec::new();
        let mut in_moved_run = false;
        let mut iter = items.drain(..).enumerate().peekable();
        while let Some((index, candidate)) = iter.next() {
            if candidate.kind == CandidateKind::English && (index < target || in_moved_run) {
                moved.push(candidate);
                in_moved_run = true;
                while iter.peek().is_some_and(|(_, next)| {
                    matches!(
                        next.kind,
                        CandidateKind::Emoji | CandidateKind::Kaomoji | CandidateKind::Symbol
                    )
                }) {
                    if let Some((_, attached)) = iter.next() {
                        moved.push(attached);
                    }
                }
            } else {
                in_moved_run = false;
                kept.push(candidate);
            }
        }
        drop(iter);
        let position = target.min(kept.len());
        kept.splice(position..position, moved);
        *items = kept;
    }

    /// 给英文候选用的词表，个人的在前、随包的在后；一张都没有就是空。
    /// 整段作用域本身就是个英文词（`database`、`agent`）：用户多半在打那个词。
    pub(in crate::engine) fn scope_is_english_word(&self) -> bool {
        let scope = self.composition.scope();
        self.english_in_chinese
            && !scope.is_empty()
            && self
                .english_lists()
                .iter()
                .any(|words| words.get(scope).is_some())
    }

    pub(super) fn english_lists(&self) -> Vec<&WordList> {
        self.learner
            .user_english()
            .into_iter()
            .chain(self.english.as_ref())
            .collect()
    }

    /// emoji、颜文字、符号候选：前几个中文候选里有配的，紧跟在那个词后面，右侧标注它对应的词。
    /// 同一个词后面按 emoji、颜文字、符号的顺序排，三样各有各的名额；前面已经有的（CLDR 也配了的符号）不重复出。
    pub(super) fn insert_emoji(&self, items: &mut Vec<Candidate>) {
        if let Some(table) = self.emoji.as_ref() {
            insert_following(
                items,
                table,
                CandidateKind::Emoji,
                EMOJI_PER_WORD,
                self.emoji_limit,
            );
        }
        if let Some(table) = self.kaomoji {
            insert_following(
                items,
                table,
                CandidateKind::Kaomoji,
                KAOMOJI_PER_WORD,
                self.kaomoji_limit,
            );
        }
        if let Some(table) = self.symbols {
            insert_following(
                items,
                table,
                CandidateKind::Symbol,
                EMOJI_PER_WORD,
                self.symbol_limit,
            );
        }
    }
}

/// 给前 [`EMOJI_SCAN`] 个词配 `table` 里的条目，插在词（以及紧挨着它的英文词、已经配上的条目）后面。
/// 词后面紧挨着的英文词候选（中文优先时 `key` → 可以、key）不被挤开，配的条目排在它之后。
/// 接了选词模型时整句先备着很多条，重排后最多留 [`SENTENCE_CANDIDATES`] 条：多出来的不算进前几个，否则排在它们后面的词配不上。
fn insert_following(
    items: &mut Vec<Candidate>,
    table: &EmojiTable,
    kind: CandidateKind,
    per_word: usize,
    limit: usize,
) {
    let mut inserted = 0;
    let mut index = 0;
    let mut scanned = 0;
    let mut sentences = 0;
    while index < items.len() && scanned < EMOJI_SCAN && inserted < limit {
        let item = &items[index];
        index += 1;
        if !matches!(
            item.kind,
            CandidateKind::Chinese
                | CandidateKind::Code
                | CandidateKind::Sentence
                | CandidateKind::English
        ) {
            continue;
        }
        if item.kind == CandidateKind::Sentence {
            sentences += 1;
            if sentences > SENTENCE_CANDIDATES {
                continue;
            }
        }
        scanned += 1;
        // 英文词按小写查英文表（smile → 😀）
        let key = if item.kind == CandidateKind::English {
            item.text.to_lowercase()
        } else {
            item.text.clone()
        };
        let fresh: Vec<String> = table
            .lookup(&key)
            .filter(|entry| !items.iter().any(|c| c.text == *entry))
            .take(per_word)
            .map(str::to_owned)
            .collect();
        if fresh.is_empty() {
            continue;
        }
        let word = items[index - 1].text.clone();
        let syllables = items[index - 1].syllables.clone();
        let own_kind = items[index - 1].kind;
        while items.get(index).is_some_and(|next| {
            (own_kind != CandidateKind::English && next.kind == CandidateKind::English)
                || (next.kind.follows_word() && next.reading.as_deref() == Some(word.as_str()))
        }) {
            index += 1;
        }
        let mut previous: Option<String> = None;
        for entry in fresh {
            // 同一个字母的大写（δ 后的 Δ）跟着小写走，不另占名额
            let capital = previous.is_some_and(|small| small.to_uppercase() == entry);
            if inserted >= limit && !capital {
                break;
            }
            previous = Some(entry.clone());
            items.insert(
                index,
                Candidate {
                    text: entry,
                    kind,
                    syllables: syllables.clone(),
                    reading: Some(word.clone()),
                    translation: None,
                    aux_code: None,
                    comment: None,
                    misreading: Vec::new(),
                },
            );
            index += 1;
            inserted += usize::from(!capital);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn candidate(text: &str, kind: CandidateKind) -> Candidate {
        Candidate {
            text: text.to_owned(),
            kind,
            syllables: Vec::new(),
            reading: None,
            translation: None,
            aux_code: None,
            comment: None,
            misreading: Vec::new(),
        }
    }

    /// 备给选词模型的整句再多，排在后面的整词照样配上符号。
    #[test]
    fn pooled_sentences_do_not_use_up_the_scan() {
        let table = EmojiTable::parse("微法符号\t㎌\n").unwrap();
        let mut items: Vec<Candidate> = (0..16)
            .map(|at| candidate(&format!("整句{at}"), CandidateKind::Sentence))
            .collect();
        items.push(candidate("微法符号", CandidateKind::Chinese));
        insert_following(&mut items, &table, CandidateKind::Symbol, 2, 1);
        assert_eq!(items.last().unwrap().text, "㎌");
    }
}
