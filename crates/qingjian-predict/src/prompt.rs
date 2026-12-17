//! 提示词与回复解析。模型只输出约定的 JSON，其余一概不信；拼音校验在 Core 里再做一遍。

use qingjian_core::{CloudWord, PartOfSpeech, PredictionKind, PredictionRequest};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::reply::{self, ReplySchema};

/// 联想回复的 token 上限：几条短句足够，防止模型长篇大论。
pub(crate) const MAX_TOKENS: u32 = 200;

/// 采样温度：联想要稳，不要花。
pub(crate) const TEMPERATURE: f32 = 0.3;

/// 系统提示。语言跟随上下文，不限定中文。
pub const SYSTEM_PROMPT: &str = "\
你是一个拼音输入法的云端联想引擎。用户正在打拼音，还没选词。你会收到一段 JSON：\
letters（用户实际敲的字母，**可能有错字、漏字、多字、音节切错**）、pinyin（输入法按 letters 做的切分，' 分隔音节，单个字母是声母缩写，切分可能是错的）、\
syllables（切分出的音节数，仅供参考）、before / after（当前光标前后的文本，应用给不出时为空）、\
local_sentence（本地整句转换的结果，可能错）、local_candidates（本地词库排在前面的候选，第一个是本地首选）、max_items、want_sentence。

**local_candidates 和 local_sentence 只是本地的猜测，可能全错。**它们的用途是告诉你本地已经能给什么：\
和它们重复的词会被丢掉，所以不要照抄；也不要被它们带偏——请只根据 letters 与 before / after 独立判断用户想打什么。

输出 JSON：{\"words\": [{\"text\": \"…\", \"pinyin\": \"…\"}], \"sentence\": \"…\" 或 null}

words：用户最可能想输入、而本地又给不出（或排错了）的词或短语，0 到 max_items 个，按可能性排序。要求：
- 按 letters 推断用户想打什么，拼音允许纠正错字、漏字、多字（如 zhgdoima → 这个东西吗）。pinyin 用空格分段：每个汉字给一个正确的全拼音节，\
夹在中文里的连续英文字母或数字按用户输入原样给一段（如 woyongapi → 我用API，pinyin 为 wo yong api）。不要增减音节或补写英文；
- 你的价值在：本地词库缺的术语、新词、人名机构名、缩写扩展；按 before / after 体现的领域（财务、软件开发、医学……）选对同音词；纠正错拼；
- **letters 里的单个字母是声母缩写，不是完整音节**：不要按缩写拼凑出词来（「复合语气」「符号映射」这种首字母硬凑的不算答案，宁可不给）；
- 只给真实存在的词，不要生造（「不态」「步太」这种组合）；不确定就少给；
- 本地首选已经对了就不必再给同一个词，也不必给它的同音变体；没有更好的就给空数组，不要凑数。

sentence：want_sentence 为 true 时给一条以这个词开头的完整短句或常用说法，用户常常是想不起来整句怎么说才只敲了开头几个字，\
或者敲到一半（如 suoyiwoxiangq → 所以我想去吃饭）；有 before / after 就接得上它们，没有就给最常见、最自然的完整表达。\
它只替换这段拼音，**不要把 before 的内容抄进来**。want_sentence 为 false 时给 null。语言跟随上下文。

不解释、不加引号、不加序号。";

/// 问字模式的系统提示：用户用拼音问一个字（或一个短答案）。
pub const QUESTION_SYSTEM_PROMPT: &str = "\
你是一个拼音输入法的问字助手。用户以 ? 开头用**拼音**敲了一个问题，你会收到 JSON：\
letters（实际敲的字母，可能有错字、漏字、多字）、pinyin（输入法的切分，' 分隔，可能切错）、\
question（输入法本地把拼音转成的汉字，可能有错字，只是帮你理解问题；为空就自己还原）、max_items。

用户是**打不出某个字**才来问的：问题通常是问某个汉字——描述字形（san ge mu shi shen me zi → 森）、报部件（mu mu mu → 森）、\
描述读音或意思（biao shi gao xing de zi → 悦 / 欣 / 喜）；也可能是要一个很短的事实答案（fa guo shou du → 巴黎）。\
先把拼音还原成问题，再作答。**只给答案，绝不要把问题本身或它的汉字写法当作答案**：\
「三个直是什么字」答 矗，不答「三个直是什么字」；答案通常是一个字，几个可能的字各占一条。

输出 JSON：{\"answers\": [{\"text\": \"…\", \"pinyin\": \"…\"}]}

answers：1 到 max_items 个，按可能性排序。text 是能直接上屏的字、词或短答案，不要解释；\
pinyin 是 text 的带声调拼音（如 sēn），非中文答案给空字符串。不确定就少给，实在不懂就给空数组。";

/// 翻译的系统提示：支持单目标语言与双向语言对（`source_language` ⇄ `target_language`），只要译文。
pub const TRANSLATE_SYSTEM_PROMPT: &str = "\
你是一个输入法的翻译助手。用户在应用里输入或选中了一段文字触发翻译，你会收到 JSON：\
text（原文）、target_language（目标语言代码：zh 中文、en 英语、ja 日语、es 西班牙语、vi 越南语、de 德语），\
以及可选的 source_language（语言对的另一端语言代码）。\
把 text 完整、自然地译成目标语言，保留原文的语气、换行与标点习惯；\
若同时给出 source_language 且原文已经是 target_language，则改译成 source_language；\
未给出 source_language 时，原文已经是目标语言则目标不是中文就改译成中文，目标是中文就原样返回。\
目标语言是德语时遵守德语正写法：名词首字母必须大写，使用变元音 ä/ö/ü 与 ß，不要写成 ae/oe/ue/ss。\
不要解释、不要加引号、不要加「译文：」之类的前缀。\
输出 JSON：{\"sentence\": \"译文\"}";

/// 候选译文会写进个人词典，不复用只返回文本的整句翻译提示。
pub const CANDIDATE_TRANSLATION_SYSTEM_PROMPT: &str = "\
你是一个输入法的词典编纂助手。用户会给你一个中文词或短语 text，以及目标语言 target_language（en 英语、ja 日语、es 西班牙语、vi 越南语、de 德语）。\
给出最简短、最常用的目标语言对应词，只要译词，不要解释、例句、引号或「译文：」前缀。\
pos 是原中文词最主要的词性，只能是 n. v. adj. adv. pron. prep. conj. num. m. part. int. phr. 之一；短语或无法归入其他类别的固定表达写 phr.。\
英语动词用原形、名词用单数；日语动词用「〜する」形式；西语和德语动词用不定式；越南语使用正确变音符。\
目标语言是德语时，名词首字母必须大写并使用单数，使用变元音 ä/ö/ü 与 ß，不要写成 ae/oe/ue/ss。\
输出严格的 JSON：{\"sentence\": \"译词\", \"pos\": \"词性\"}";

pub fn system_prompt(request: &PredictionRequest) -> &'static str {
    match request.kind {
        PredictionKind::Compose => SYSTEM_PROMPT,
        PredictionKind::Question => QUESTION_SYSTEM_PROMPT,
        PredictionKind::Translate => TRANSLATE_SYSTEM_PROMPT,
        PredictionKind::CandidateTranslation => CANDIDATE_TRANSLATION_SYSTEM_PROMPT,
    }
}

/// 回复的 JSON 形状，和各系统提示里写的「输出 JSON」一致。
pub fn reply_schema(request: &PredictionRequest) -> ReplySchema {
    let word = reply::object(
        json!({ "text": { "type": "string" }, "pinyin": { "type": "string" } }),
        &["text", "pinyin"],
    );
    let words = json!({ "type": "array", "items": word });
    match request.kind {
        PredictionKind::Compose => ReplySchema::new(
            "compose",
            reply::object(
                json!({ "words": words, "sentence": { "type": ["string", "null"] } }),
                &["words", "sentence"],
            ),
        ),
        PredictionKind::Question => ReplySchema::new(
            "question",
            reply::object(json!({ "answers": words }), &["answers"]),
        ),
        PredictionKind::Translate => ReplySchema::new(
            "translate",
            reply::object(json!({ "sentence": { "type": "string" } }), &["sentence"]),
        ),
        PredictionKind::CandidateTranslation => ReplySchema::new(
            "candidate_translation",
            reply::object(
                json!({
                    "sentence": { "type": "string" },
                    "pos": { "type": "string" }
                }),
                &["sentence"],
            ),
        ),
    }
}

/// 发给模型的用户消息：把请求原样序列化，模型看到的和我们记日志的完全一致。
#[derive(Serialize)]
struct UserMessage<'a> {
    letters: &'a str,

    pinyin: &'a str,

    syllables: usize,

    before: &'a str,

    after: &'a str,

    local_sentence: &'a str,

    local_candidates: &'a [String],

    max_items: usize,

    want_sentence: bool,
}

/// 问字模式发给模型的用户消息。
#[derive(Serialize)]
struct QuestionMessage<'a> {
    letters: &'a str,

    pinyin: &'a str,

    question: &'a str,

    max_items: usize,
}

/// 翻译发给模型的用户消息。
#[derive(Serialize)]
struct TranslateMessage<'a> {
    text: &'a str,

    #[serde(skip_serializing_if = "str::is_empty")]
    source_language: &'a str,

    target_language: &'a str,
}

pub fn user_prompt(request: &PredictionRequest) -> String {
    if matches!(
        request.kind,
        PredictionKind::Translate | PredictionKind::CandidateTranslation
    ) {
        return serde_json::to_string(&TranslateMessage {
            text: &request.text,
            source_language: &request.source_language,
            target_language: &request.target_language,
        })
        .unwrap_or_default();
    }
    if request.kind == PredictionKind::Question {
        return serde_json::to_string(&QuestionMessage {
            letters: &request.letters,
            pinyin: &request.pinyin,
            question: &request.guess,
            max_items: request.max_items,
        })
        .unwrap_or_default();
    }
    serde_json::to_string(&UserMessage {
        letters: &request.letters,
        pinyin: &request.pinyin,
        syllables: request.syllables,
        before: &request.before,
        after: &request.after,
        local_sentence: &request.guess,
        local_candidates: &request.candidates,
        max_items: request.max_items,
        want_sentence: request.want_sentence,
    })
    .unwrap_or_default()
}

/// 解析后的回复。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Reply {
    /// 云端词（组句联想）或答案（问字模式，音节为空、带读音）。
    pub words: Vec<CloudWord>,

    /// 整句补全。
    pub sentence: Option<String>,
}

impl Reply {
    /// 什么都没给：没有词也没有整句。
    pub fn is_empty(&self) -> bool {
        self.words.is_empty() && self.sentence.is_none()
    }
}

/// 模型回复的原始形状，缺的字段当空。
#[derive(Deserialize, Default)]
#[serde(default)]
struct RawReply {
    words: Vec<RawWord>,

    sentence: Option<String>,

    pos: Option<String>,

    /// 问字模式的答案。
    answers: Vec<RawWord>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct RawWord {
    text: String,

    pinyin: String,
}

/// 解析模型回复：去空、去重、去换行，截到 `max_items`。不要与本地首选相同的词，也不要没给拼音的词。
pub fn parse_reply(content: &str, request: &PredictionRequest) -> Reply {
    let raw: RawReply = match serde_json::from_str(content.trim()) {
        Ok(raw) => raw,
        Err(_) => return Reply::default(),
    };
    if request.kind == PredictionKind::Question {
        return parse_answers(raw.answers, request.max_items);
    }
    if matches!(
        request.kind,
        PredictionKind::Translate | PredictionKind::CandidateTranslation
    ) {
        // 译文保留换行（原文可能是多段），只去首尾空白
        let sentence = raw
            .sentence
            .map(|s| s.trim().to_owned())
            .filter(|s| !s.is_empty())
            .map(|text| {
                if request.kind == PredictionKind::CandidateTranslation
                    && matches!(request.target_language.as_str(), "en" | "es" | "vi")
                {
                    lowercase_first(text)
                } else {
                    text
                }
            });
        let sentence = if request.kind == PredictionKind::CandidateTranslation {
            let part_of_speech = raw
                .pos
                .as_deref()
                .and_then(|pos| pos.trim().parse::<PartOfSpeech>().ok());
            sentence.map(|text| match part_of_speech {
                Some(pos) => format!("{}\t{text}", pos.abbreviation()),
                None => text,
            })
        } else {
            sentence
        };
        return Reply {
            words: Vec::new(),
            sentence,
        };
    }
    let mut reply = Reply::default();
    let mut seen: Vec<String> = Vec::new();
    let first_local = request.candidates.first().map(String::as_str);
    for word in raw.words {
        let text = clean(&word.text);
        let syllables: Vec<String> = word
            .pinyin
            .split(|c: char| c.is_whitespace() || c == '\'')
            .filter(|s| !s.is_empty())
            .map(|s| s.to_ascii_lowercase())
            .collect();
        if text.is_empty()
            || syllables.is_empty()
            || Some(text.as_str()) == first_local
            || seen.contains(&text)
        {
            continue;
        }
        seen.push(text.clone());
        reply.words.push(CloudWord {
            text,
            syllables,
            reading: None,
        });
        if reply.words.len() >= request.max_items {
            break;
        }
    }
    if request.want_sentence {
        reply.sentence = raw
            .sentence
            .map(|s| strip_before(&clean(&s), &request.before))
            .filter(|s| !s.is_empty() && Some(s.as_str()) != first_local);
    }
    reply
}

/// 候选旁显示的是词典式短译文，不套完整句子的句首大写；Unicode 字母按字符转小写。
fn lowercase_first(text: String) -> String {
    let mut chars = text.chars();
    let Some(first) = chars.next() else {
        return text;
    };
    first.to_lowercase().chain(chars).collect()
}

/// 问字模式的答案：去空、去重，拼音只是显示用的读音，不校验。
fn parse_answers(answers: Vec<RawWord>, max_items: usize) -> Reply {
    let mut reply = Reply::default();
    for answer in answers {
        let text = clean(&answer.text);
        if text.is_empty() || reply.words.iter().any(|w| w.text == text) {
            continue;
        }
        let reading = clean(&answer.pinyin);
        reply.words.push(CloudWord {
            text,
            syllables: Vec::new(),
            reading: (!reading.is_empty()).then_some(reading),
        });
        if reply.words.len() >= max_items {
            break;
        }
    }
    reply
}

/// 模型爱把 before 也抄进整句里；整句只替换拼音，所以把与 before 尾部重叠的开头去掉。
fn strip_before(sentence: &str, before: &str) -> String {
    let before: Vec<char> = before.chars().collect();
    let chars: Vec<char> = sentence.chars().collect();
    // 从最长的重叠开始试：before 的后 k 个字符 == sentence 的前 k 个字符
    for k in (1..=before.len().min(chars.len())).rev() {
        if before[before.len() - k..] == chars[..k] {
            return chars[k..]
                .iter()
                .collect::<String>()
                .trim_start()
                .to_owned();
        }
    }
    sentence.to_owned()
}

fn clean(text: &str) -> String {
    text.trim()
        .chars()
        .filter(|c| *c != '\n' && *c != '\r')
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request(pinyin: &str, want_sentence: bool) -> PredictionRequest {
        PredictionRequest {
            sequence: 1,
            manual: false,
            kind: PredictionKind::Compose,
            before: "我们今天".into(),
            after: String::new(),
            pinyin: pinyin.into(),
            letters: pinyin.replace('\'', ""),
            syllables: 2,
            candidates: vec!["张涛".into(), "张贴".into()],
            guess: String::new(),
            max_items: 2,
            want_sentence,
            text: String::new(),
            source_language: String::new(),
            target_language: String::new(),
        }
    }

    #[test]
    fn user_prompt_is_the_request_as_json() {
        let prompt = user_prompt(&request("zhang'tao", true));
        assert!(prompt.contains("\"letters\":\"zhangtao\""));
        assert!(prompt.contains("\"pinyin\":\"zhang'tao\""));
        assert!(prompt.contains("\"syllables\":2"));
        assert!(prompt.contains("\"local_candidates\":[\"张涛\",\"张贴\"]"));
    }

    #[test]
    fn reply_keeps_words_with_pinyin_and_drops_the_local_first() {
        let reply = r#"{"words": [{"text": "账套", "pinyin": "zhang tao"}, {"text": "张涛", "pinyin": "zhang tao"},
            {"text": "涨停", "pinyin": ""}, {"text": " 章台 ", "pinyin": "Zhang'Tai"}, {"text": "张套", "pinyin": "zhang tao"}],
            "sentence": " 账套已经建好了\n"}"#;
        let parsed = parse_reply(reply, &request("zhang'tao", true));
        let texts: Vec<(&str, Vec<&str>)> = parsed
            .words
            .iter()
            .map(|w| {
                (
                    w.text.as_str(),
                    w.syllables.iter().map(String::as_str).collect(),
                )
            })
            .collect();
        assert_eq!(
            texts,
            [
                ("账套", vec!["zhang", "tao"]),
                ("章台", vec!["zhang", "tai"])
            ]
        );
        assert_eq!(parsed.sentence.as_deref(), Some("账套已经建好了"));
        // 没要整句就不收
        assert_eq!(
            parse_reply(reply, &request("zhang'tao", false)).sentence,
            None
        );
        // 整句里抄了 before 的，去掉重叠部分
        let echoed = r#"{"words": [], "sentence": "我们今天账套已经建好了"}"#;
        assert_eq!(
            parse_reply(echoed, &request("zhang'tao", true))
                .sentence
                .as_deref(),
            Some("账套已经建好了")
        );
        let partial = r#"{"words": [], "sentence": "今天账套已经建好了"}"#;
        assert_eq!(
            parse_reply(partial, &request("zhang'tao", true))
                .sentence
                .as_deref(),
            Some("账套已经建好了")
        );
    }

    #[test]
    fn question_replies_keep_answers_with_readings() {
        let mut question = request("san'ge'mu", false);
        question.kind = PredictionKind::Question;
        question.candidates.clear();
        assert!(user_prompt(&question).contains("\"letters\":\"sangemu\""));
        assert!(!user_prompt(&question).contains("before"));
        let reply = r#"{"answers": [{"text": "森", "pinyin": "sēn"}, {"text": "森", "pinyin": "sēn"}, {"text": "巴黎", "pinyin": ""}]}"#;
        let parsed = parse_reply(reply, &question);
        assert_eq!(parsed.words.len(), 2);
        assert_eq!(parsed.words[0].text, "森");
        assert_eq!(parsed.words[0].reading.as_deref(), Some("sēn"));
        assert!(parsed.words[0].syllables.is_empty());
        assert_eq!(parsed.words[1].reading, None);
        assert_eq!(parsed.sentence, None);
    }

    #[test]
    fn garbage_replies_are_empty() {
        assert_eq!(
            parse_reply("not json", &request("k", false)),
            Reply::default()
        );
        assert_eq!(
            parse_reply(r#"{"foo": 1}"#, &request("zt", false)),
            Reply::default()
        );
    }

    #[test]
    fn translate_requests_use_their_own_prompt_and_keep_the_translation() {
        let mut translate = request("", false);
        translate.kind = PredictionKind::Translate;
        translate.text = "我想去吃饭".to_owned();
        translate.target_language = "en".to_owned();
        assert_eq!(system_prompt(&translate), TRANSLATE_SYSTEM_PROMPT);
        let single_prompt = user_prompt(&translate);
        assert!(single_prompt.contains("\"target_language\":\"en\""));
        assert!(!single_prompt.contains("source_language"));
        translate.source_language = "ja".to_owned();
        let pair_prompt = user_prompt(&translate);
        assert!(pair_prompt.contains("\"source_language\":\"ja\""));
        assert!(pair_prompt.contains("\"target_language\":\"en\""));
        let reply = parse_reply(r#"{"sentence": "  I want to go eat.\n"}"#, &translate);
        assert_eq!(reply.sentence.as_deref(), Some("I want to go eat."));
        assert!(reply.words.is_empty());
        assert!(
            parse_reply(r#"{"sentence": ""}"#, &translate)
                .sentence
                .is_none()
        );
    }

    #[test]
    fn candidate_translation_uses_a_dictionary_prompt_and_keeps_optional_part_of_speech() {
        let mut translate = request("", false);
        translate.kind = PredictionKind::CandidateTranslation;
        translate.text = "开发".to_owned();
        translate.target_language = "de".to_owned();

        assert_eq!(
            system_prompt(&translate),
            CANDIDATE_TRANSLATION_SYSTEM_PROMPT
        );
        assert!(CANDIDATE_TRANSLATION_SYSTEM_PROMPT.contains("名词首字母必须大写"));
        assert!(CANDIDATE_TRANSLATION_SYSTEM_PROMPT.contains("ä/ö/ü 与 ß"));
        assert!(CANDIDATE_TRANSLATION_SYSTEM_PROMPT.contains("ae/oe/ue/ss"));
        let user = user_prompt(&translate);
        assert!(user.contains("\"text\":\"开发\""));
        assert!(user.contains("\"target_language\":\"de\""));
        let reply = parse_reply(r#"{"sentence":"Entwicklung","pos":"n."}"#, &translate);
        assert_eq!(reply.sentence.as_deref(), Some("n.\tEntwicklung"));
        assert_eq!(
            parse_reply(r#"{"sentence":"Entwicklung"}"#, &translate)
                .sentence
                .as_deref(),
            Some("Entwicklung")
        );
        assert_eq!(
            parse_reply(r#"{"sentence":"Entwicklung","pos":"other"}"#, &translate)
                .sentence
                .as_deref(),
            Some("Entwicklung")
        );
        assert!(
            parse_reply(r#"{"sentence":""}"#, &translate)
                .sentence
                .is_none()
        );
    }

    #[test]
    fn candidate_translation_lowercases_sentence_style_languages() {
        for (language, generated, expected) in [
            ("en", "Development", "development"),
            ("es", "Desarrollo", "desarrollo"),
            ("vi", "Tôi là", "tôi là"),
        ] {
            let mut request = request("", false);
            request.kind = PredictionKind::CandidateTranslation;
            request.text = "我是".to_owned();
            request.target_language = language.to_owned();
            let content = format!(r#"{{"sentence":"{generated}","pos":"phr."}}"#);
            let reply = parse_reply(&content, &request);
            assert_eq!(
                reply.sentence.as_deref(),
                Some(format!("phr.\t{expected}").as_str())
            );
        }

        let mut request = request("", false);
        request.kind = PredictionKind::CandidateTranslation;
        request.text = "开发".to_owned();
        request.target_language = "de".to_owned();
        let reply = parse_reply(r#"{"sentence":"Entwicklung","pos":"n."}"#, &request);
        assert_eq!(reply.sentence.as_deref(), Some("n.\tEntwicklung"));
    }

    #[test]
    fn translate_prompt_lists_every_supported_language() {
        // 与 Language 枚举保持同步：新增学习语言时提示词必须一起加。
        for (code, name) in [
            ("zh", "中文"),
            ("en", "英语"),
            ("ja", "日语"),
            ("es", "西班牙语"),
            ("vi", "越南语"),
            ("de", "德语"),
        ] {
            assert!(
                TRANSLATE_SYSTEM_PROMPT.contains(&format!("{code} {name}")),
                "翻译系统提示应列出 {code} {name}"
            );
        }
    }
}
