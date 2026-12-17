//! 释义兜底的提示词与回复解析。

use qingjian_core::{FilledGloss, Language, PartOfSpeech, Sense, Translation};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::reply::{self, ReplySchema};

/// 回复的 token 上限：一批 8 个词各两条短译词绰绰有余。
pub(crate) const MAX_TOKENS: u32 = 600;

/// 每个词最多留几条译词。
const MAX_SENSES: usize = Translation::MAX_SENSES;

/// 单条英文译词最长几个字节：再长就是解释不是译词。
const MAX_ENGLISH_BYTES: usize = 40;

/// 单条日文译词最多几个字符。
const MAX_JAPANESE_CHARS: usize = 16;

/// 单条西班牙文译词最多几个字符：西语词比英文长（`restablecimiento`），放宽一点。
const MAX_SPANISH_CHARS: usize = 32;

/// 单条越南文译词最多几个字符：越语短语常有空格分词。
const MAX_VIETNAMESE_CHARS: usize = 36;

/// 单条德文译词最多几个字符：德语复合词可以任意拼接（`Geschwindigkeitsüberschreitung`），放得更宽。
const MAX_GERMAN_CHARS: usize = 40;

pub const ENGLISH_SYSTEM_PROMPT: &str = "你是汉英词典编纂者。给每个中文词写最简短的英文对应词，供拼音输入法在候选词旁边一行显示，所以只要词、不要解释。\n\
规则：\n\
- pos：这个中文词最主要的词性，只能是 n. v. adj. adv. pron. prep. conj. num. m. part. int. phr. 之一（m. 量词，part. 助词，phr. 短语或成语）。\n\
- senses：1 到 2 条最贴切的英文对应词，按常用度排；每条不超过 3 个英文单词；动词用原形，名词用单数；不要括号、不要解释、不要例句。\n\
- 人名地名等专名照译；多义词只取最常用的义项；网络用语、方言也要给最接近的说法；没有把握也要给最可能的答案，不要留空。\n\
输出严格的 JSON：{\"items\":[{\"w\":\"开发\",\"pos\":\"v.\",\"senses\":[{\"t\":\"develop\"},{\"t\":\"exploit\"}]}]}。\n\
items 与输入的词一一对应、顺序一致、每个词恰好一项，w 必须原样照抄输入的词。";

pub const JAPANESE_SYSTEM_PROMPT: &str = "你是汉日词典编纂者。给每个中文词写最简短的日文对应词，供拼音输入法在候选词旁边一行显示，所以只要词、不要解释。\n\
规则：\n\
- pos：这个中文词最主要的词性，只能是 n. v. adj. adv. pron. prep. conj. num. m. part. int. phr. 之一（m. 量词，part. 助词，phr. 短语或成语）。\n\
- senses：1 到 2 条最贴切的日文对应词，按常用度排；每条给 t（通常写法，汉字假名混写）和 r（t 的完整读音，只用平假名，外来语用片假名）；サ変动词写成「〜する」；不要解释。\n\
- 人名地名等专名照译（日文用惯用写法）；多义词只取最常用的义项；网络用语、方言也要给最接近的说法；没有把握也要给最可能的答案，不要留空。\n\
输出严格的 JSON：{\"items\":[{\"w\":\"开发\",\"pos\":\"v.\",\"senses\":[{\"t\":\"開発する\",\"r\":\"かいはつする\"}]}]}。\n\
items 与输入的词一一对应、顺序一致、每个词恰好一项，w 必须原样照抄输入的词。";

pub const SPANISH_SYSTEM_PROMPT: &str = "你是汉西词典编纂者。给每个中文词写最简短的西班牙文对应词，供拼音输入法在候选词旁边一行显示，所以只要词、不要解释。\n\
规则：\n\
- pos：这个中文词最主要的词性，只能是 n. v. adj. adv. pron. prep. conj. num. m. part. int. phr. 之一（m. 量词，part. 助词，phr. 短语或成语）。\n\
- senses：1 到 2 条最贴切的西班牙文对应词，按常用度排；每条不超过 3 个西班牙文单词；动词用原形（不定式），名词用单数，形容词用阳性单数；不要括号、不要解释、不要例句。\n\
- 人名地名等专名照译；多义词只取最常用的义项；网络用语、方言也要给最接近的说法；没有把握也要给最可能的答案，不要留空。\n\
输出严格的 JSON：{\"items\":[{\"w\":\"开发\",\"pos\":\"v.\",\"senses\":[{\"t\":\"desarrollar\"},{\"t\":\"explotar\"}]}]}。\n\
items 与输入的词一一对应、顺序一致、每个词恰好一项，w 必须原样照抄输入的词。";

pub const VIETNAMESE_SYSTEM_PROMPT: &str = "你是汉越词典编纂者。给每个中文词写最简短的越南文对应词，供拼音输入法在候选词旁边一行显示，所以只要词、不要解释。\n\
规则：\n\
- pos：这个中文词最主要的词性，只能是 n. v. adj. adv. pron. prep. conj. num. m. part. int. phr. 之一（m. 量词，part. 助词，phr. 短语或成语）。\n\
- senses：1 到 2 条最贴切的越南文对应词，按常用度排；每条不超过 4 个越南文单词；动词用原形，名词用单数或最常用形式；使用越南语变音符；不要括号、不要解释、不要例句。\n\
- 人名地名等专名照译或用越南语常用写法；多义词只取最常用的义项；网络用语、方言也要给最接近的说法；没有把握也要给最可能的答案，不要留空。\n\
输出严格的 JSON：{\"items\":[{\"w\":\"开发\",\"pos\":\"v.\",\"senses\":[{\"t\":\"phát triển\"},{\"t\":\"khai thác\"}]}]}。\n\
items 与输入的词一一对应、顺序一致、每个词恰好一项，w 必须原样照抄输入的词。";

pub const GERMAN_SYSTEM_PROMPT: &str = "你是汉德词典编纂者。给每个中文词写最简短的德文对应词，供拼音输入法在候选词旁边一行显示，所以只要词、不要解释。\n\
规则：\n\
- pos：这个中文词最主要的词性，只能是 n. v. adj. adv. pron. prep. conj. num. m. part. int. phr. 之一（m. 量词，part. 助词，phr. 短语或成语）。\n\
- senses：1 到 2 条最贴切的德文对应词，按常用度排；每条不超过 3 个德语单词；名词必须带冠词 der/die/das 且首字母大写、用单数，动词用不定式；不要括号、不要解释、不要例句。\n\
- 人名地名等专名照译；多义词只取最常用的义项；网络用语、方言也要给最接近的说法；没有把握也要给最可能的答案，不要留空。\n\
输出严格的 JSON：{\"items\":[{\"w\":\"房子\",\"pos\":\"n.\",\"senses\":[{\"t\":\"das Haus\"}]}]}。\n\
items 与输入的词一一对应、顺序一致、每个词恰好一项，w 必须原样照抄输入的词。";

/// 学习语言对应的系统提示；中文没有（不会请求）。
pub fn system_prompt(language: Language) -> &'static str {
    match language {
        Language::Japanese => JAPANESE_SYSTEM_PROMPT,
        Language::Spanish => SPANISH_SYSTEM_PROMPT,
        Language::Vietnamese => VIETNAMESE_SYSTEM_PROMPT,
        Language::German => GERMAN_SYSTEM_PROMPT,
        Language::English | Language::Chinese => ENGLISH_SYSTEM_PROMPT,
    }
}

/// 回复的 JSON 形状，和系统提示一致；读音 r 只有日文要。
pub fn reply_schema(language: Language) -> ReplySchema {
    let sense = if language == Language::Japanese {
        reply::object(
            json!({ "t": { "type": "string" }, "r": { "type": "string" } }),
            &["t", "r"],
        )
    } else {
        reply::object(json!({ "t": { "type": "string" } }), &["t"])
    };
    let item = reply::object(
        json!({
            "w": { "type": "string" },
            "pos": { "type": "string" },
            "senses": { "type": "array", "items": sense },
        }),
        &["w", "pos", "senses"],
    );
    ReplySchema::new(
        "gloss",
        reply::object(
            json!({ "items": { "type": "array", "items": item } }),
            &["items"],
        ),
    )
}

#[derive(Serialize)]
struct UserMessage<'a> {
    words: &'a [String],
}

pub fn user_prompt(words: &[String]) -> String {
    serde_json::to_string(&UserMessage { words }).unwrap_or_default()
}

#[derive(Deserialize)]
struct RawReply {
    #[serde(default)]
    items: Vec<RawItem>,
}

#[derive(Deserialize)]
struct RawItem {
    w: String,

    #[serde(default)]
    pos: Option<String>,

    #[serde(default)]
    senses: Vec<RawSense>,
}

#[derive(Deserialize)]
struct RawSense {
    t: String,

    #[serde(default)]
    r: Option<String>,
}

/// 解析回复：只收请求过的词，每个词一条（重复取第一条），译词逐条清洗，一条都没有的丢掉。解析不了返回空。
pub fn parse_reply(content: &str, language: Language, words: &[String]) -> Vec<FilledGloss> {
    let Ok(reply) = serde_json::from_str::<RawReply>(content.trim()) else {
        return Vec::new();
    };
    let mut out: Vec<FilledGloss> = Vec::with_capacity(words.len());
    for item in reply.items {
        let word = item.w.trim();
        if !words.iter().any(|w| w == word) || out.iter().any(|g| g.word == word) {
            continue;
        }
        let part_of_speech = item
            .pos
            .as_deref()
            .and_then(|pos| pos.trim().parse::<PartOfSpeech>().ok());
        let mut senses: Vec<Sense> = Vec::new();
        for raw in item.senses {
            let Some(text) = clean_text(&raw.t, language) else {
                continue;
            };
            if senses.iter().any(|s| s.text.eq_ignore_ascii_case(&text)) {
                continue;
            }
            let reading = (language == Language::Japanese)
                .then(|| raw.r.as_deref().map(str::trim).filter(|r| is_kana(r)))
                .flatten()
                .map(str::to_owned);
            senses.push(Sense {
                part_of_speech,
                text,
                reading,
                // 模型给的读音只可能是日语假名（上面按 kana 过滤）；英文音标由 Core 从随包音标表查，
                // 不采信模型生成的 IPA——那很容易编得看着像但不对
                pronunciation: None,
                fresh: false,
            });
            if senses.len() == MAX_SENSES {
                break;
            }
        }
        if !senses.is_empty() {
            out.push(FilledGloss {
                word: word.to_owned(),
                translation: Translation::new(language, senses),
            });
        }
    }
    out
}

/// 译词清洗：去首尾标点，太长、含括号的当解释丢掉。
fn clean_text(raw: &str, language: Language) -> Option<String> {
    let text = raw
        .trim()
        .trim_end_matches(['.', ';', ',', '。', '；', '，'])
        .trim();
    if text.is_empty() {
        return None;
    }
    let ok = match language {
        Language::Japanese => {
            text.chars().count() <= MAX_JAPANESE_CHARS
                && !text.contains(['(', '（', '、', '，', ','])
        }
        Language::Spanish => {
            text.chars().count() <= MAX_SPANISH_CHARS
                && text.split_whitespace().count() <= 4
                && text.chars().all(is_latin_word_char)
        }
        Language::Vietnamese => {
            text.chars().count() <= MAX_VIETNAMESE_CHARS
                && text.split_whitespace().count() <= 5
                && text.chars().all(is_latin_word_char)
        }
        Language::German => {
            text.chars().count() <= MAX_GERMAN_CHARS
                && text.split_whitespace().count() <= 4
                && text.chars().all(is_latin_word_char)
        }
        Language::English | Language::Chinese => {
            text.len() <= MAX_ENGLISH_BYTES
                && text.split_whitespace().count() <= 4
                && text
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, ' ' | '-' | '\'' | '.' | '/'))
        }
    };
    ok.then(|| text.to_owned())
}

/// 拉丁文字译词认得的字符：ASCII 字母数字加拉丁扩展字母（西语、越语、德语变音等）。
/// 只认拉丁字母，避免把汉字或西里尔字母当成译词收进来。
fn is_latin_word_char(c: char) -> bool {
    c.is_ascii_alphanumeric()
        || matches!(c, ' ' | '-' | '\'' | '.' | '/')
        || (matches!(c as u32, 0x00C0..=0x024F | 0x1E00..=0x1EFF) && c.is_alphabetic())
}

/// 全是假名（含长音、中点）。
pub(super) fn is_kana(text: &str) -> bool {
    !text.is_empty()
        && text
            .chars()
            .all(|c| matches!(c as u32, 0x3041..=0x30FF) || c == 'ー' || c == '・')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_english_items_and_drops_explanations() {
        let words = vec!["开放".to_owned(), "测试".to_owned()];
        let content = r#"{"items":[
            {"w":"开放","pos":"adj.","senses":[{"t":"open"},{"t":"open (to the public and everyone)"},{"t":"Open."}]},
            {"w":"没请求","pos":"n.","senses":[{"t":"nope"}]},
            {"w":"测试","pos":"bad","senses":[{"t":""}]}
        ]}"#;
        let filled = parse_reply(content, Language::English, &words);
        assert_eq!(filled.len(), 1);
        assert_eq!(filled[0].word, "开放");
        let senses = filled[0].translation.senses();
        assert_eq!(senses.len(), 1);
        assert_eq!(senses[0].text, "open");
        assert_eq!(senses[0].part_of_speech, Some(PartOfSpeech::Adjective));
        assert!(parse_reply("not json", Language::English, &words).is_empty());
    }

    #[test]
    fn keeps_kana_readings_only_for_japanese() {
        let words = vec!["开发".to_owned()];
        let content = r#"{"items":[{"w":"开发","pos":"v.","senses":[{"t":"開発する","r":"かいはつする"},{"t":"開く","r":"hiraku"}]}]}"#;
        let filled = parse_reply(content, Language::Japanese, &words);
        let senses = filled[0].translation.senses();
        assert_eq!(senses[0].reading.as_deref(), Some("かいはつする"));
        assert_eq!(senses[1].reading, None);
        assert_eq!(filled[0].translation.language, Language::Japanese);
        assert!(user_prompt(&words).contains("开发"));
    }

    #[test]
    fn keeps_spanish_accents_and_drops_explanations() {
        let words = vec!["开发".to_owned(), "椅子".to_owned()];
        let content = r#"{"items":[
            {"w":"开发","pos":"v.","senses":[{"t":"desarrollar"},{"t":"explotar (un recurso)"},{"t":"to develop something really big"}]},
            {"w":"椅子","pos":"n.","senses":[{"t":"sillón"},{"t":"asiento"}]}
        ]}"#;
        let filled = parse_reply(content, Language::Spanish, &words);
        assert_eq!(filled.len(), 2);
        let senses = filled[0].translation.senses();
        assert_eq!(senses.len(), 1);
        assert_eq!(senses[0].text, "desarrollar");
        assert_eq!(senses[0].reading, None);
        assert_eq!(filled[1].translation.senses()[0].text, "sillón");
        assert_eq!(filled[1].translation.language, Language::Spanish);
    }

    #[test]
    fn spanish_keeps_accented_words_but_rejects_han_and_cyrillic() {
        assert_eq!(
            clean_text("niño", Language::Spanish).as_deref(),
            Some("niño")
        );
        assert_eq!(
            clean_text("coche.", Language::Spanish).as_deref(),
            Some("coche")
        );
        assert_eq!(
            clean_text("a través de", Language::Spanish).as_deref(),
            Some("a través de")
        );
        assert_eq!(clean_text("开发", Language::Spanish), None);
        assert_eq!(clean_text("разработка", Language::Spanish), None);
        assert!(system_prompt(Language::Spanish).contains("西班牙文"));
    }

    #[test]
    fn vietnamese_keeps_diacritics_and_drops_non_latin_text() {
        let words = vec!["开发".to_owned(), "朋友".to_owned()];
        let content = r#"{"items":[
            {"w":"开发","pos":"v.","senses":[{"t":"phát triển"},{"t":"khai thác tài nguyên quá dài"}]},
            {"w":"朋友","pos":"n.","senses":[{"t":"bạn bè"},{"t":"朋友"}]}
        ]}"#;
        let filled = parse_reply(content, Language::Vietnamese, &words);
        assert_eq!(filled.len(), 2);
        assert_eq!(filled[0].translation.senses()[0].text, "phát triển");
        assert_eq!(filled[1].translation.senses()[0].text, "bạn bè");
        assert_eq!(clean_text("разработка", Language::Vietnamese), None);
        assert!(system_prompt(Language::Vietnamese).contains("越南文"));
    }

    #[test]
    fn german_keeps_words_but_rejects_han_and_cyrillic() {
        assert_eq!(
            clean_text("das Haus", Language::German).as_deref(),
            Some("das Haus")
        );
        assert_eq!(
            clean_text("die Entschuldigung,", Language::German).as_deref(),
            Some("die Entschuldigung")
        );
        let compound40 = "A".repeat(40);
        assert_eq!(
            clean_text(&compound40, Language::German).as_deref(),
            Some(compound40.as_str())
        );
        let compound41 = "A".repeat(41);
        assert_eq!(clean_text(&compound41, Language::German), None);
        assert_eq!(clean_text("开发", Language::German), None);
        assert_eq!(clean_text("разработка", Language::German), None);
        // 变异防护：非 ASCII 输入锁死德语臂的判定——认拉丁扩展字母（不能退回英文 ASCII 谓词）、
        // 长度按 chars().count()（不能退回字节 len()）、字符边界正好卡在 40/41。
        assert_eq!(
            clean_text("die Straße", Language::German).as_deref(),
            Some("die Straße")
        );
        assert_eq!(clean_text("für", Language::German).as_deref(), Some("für"));
        // 40 个 ä = 40 个字符 = 80 个字节：按字符计数恰好 Some，误改成字节 len() 必返回 None。
        let umlaut40 = "ä".repeat(40);
        assert_eq!(
            clean_text(&umlaut40, Language::German).as_deref(),
            Some(umlaut40.as_str())
        );
        let umlaut41 = "ä".repeat(41);
        assert_eq!(clean_text(&umlaut41, Language::German), None);
        // 多词带变音的真实复合词（2 词、21 字符）：空格与大写长复合词也得放行。
        assert_eq!(
            clean_text("die Geschwisterschaft", Language::German).as_deref(),
            Some("die Geschwisterschaft")
        );
        let prompt = system_prompt(Language::German);
        assert!(prompt.contains("德文"));
        assert!(prompt.contains("冠词"));
    }
}
