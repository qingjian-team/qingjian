//! 候选条上显示的单个候选条目（已格式化好主词、译文小字、生词/云端/通讯录标记与差异字范围）。

use std::ops::Range;

use qingjian_core::{Candidate, CandidateKind};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DisplayCandidate {
    /// 候选词文本。
    pub word: String,

    /// 紧凑的辅学释义（第一条释义，带可选词性缩写）；没有翻译时为空。
    pub gloss: String,

    /// 第一条释义的词性缩写（供候选条分段着色）。
    pub gloss_pos: Option<String>,

    /// 第一条释义正文（不含词性，供振假名切分）。
    pub gloss_text: String,

    /// 第一条释义的可选读音（如日语平假名，用于汉字振假名注释）。
    pub gloss_reading: Option<String>,

    /// 是否生词（使用主题生词高亮色）。
    pub fresh: bool,

    /// 是否云联想词（使用主题云端色）。
    pub cloud: bool,

    /// 是否通讯录联系人名字。
    pub contact: bool,

    /// 长候选中与首选不同的字节范围（供候选差字高亮）。
    pub diff: Vec<Range<usize>>,
}

impl DisplayCandidate {
    /// 构造不带释义的纯候选条目（用于日语假名、补全、电话邮箱等）。
    pub fn plain(word: impl Into<String>) -> Self {
        Self {
            word: word.into(),
            gloss: String::new(),
            gloss_pos: None,
            gloss_text: String::new(),
            gloss_reading: None,
            fresh: false,
            cloud: false,
            contact: false,
            diff: Vec::new(),
        }
    }

    pub fn with_contact(mut self, contact: bool) -> Self {
        self.contact = contact;
        self
    }

    pub fn with_diff(mut self, diff: Vec<Range<usize>>) -> Self {
        self.diff = diff;
        self
    }
}

impl From<&Candidate> for DisplayCandidate {
    fn from(candidate: &Candidate) -> Self {
        let first_sense = candidate
            .translation
            .as_ref()
            .and_then(|translation| translation.senses().first());
        let (gloss, gloss_pos, gloss_text, gloss_reading, fresh) = match first_sense {
            Some(sense) => {
                let pos = sense.part_of_speech.map(|p| p.abbreviation().to_owned());
                let mut text = match &pos {
                    Some(abbr) => format!("{abbr} {}", sense.text),
                    None => sense.text.clone(),
                };
                let mut gloss_text = sense.text.clone();
                if let Some(comment) = candidate.comment.as_deref().filter(|c| !c.is_empty()) {
                    text.push_str(" · ");
                    text.push_str(comment);
                    gloss_text.push_str(" · ");
                    gloss_text.push_str(comment);
                }
                let reading = sense.reading.clone().filter(|r| !r.is_empty());
                (text, pos, gloss_text, reading, sense.fresh)
            }
            None => match candidate
                .comment
                .as_deref()
                .filter(|c| !c.is_empty())
                .or_else(|| candidate.reading.as_deref().filter(|r| !r.is_empty()))
            {
                Some(note) => (note.to_owned(), None, note.to_owned(), None, false),
                None => (String::new(), None, String::new(), None, false),
            },
        };
        Self {
            word: candidate.display_text().into_owned(),
            gloss,
            gloss_pos,
            gloss_text,
            gloss_reading,
            fresh,
            cloud: candidate.kind == CandidateKind::Cloud,
            contact: false,
            diff: Vec::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::DisplayCandidate;
    use qingjian_core::{
        Candidate, CandidateKind, CharReading, Language, PartOfSpeech, Sense, Translation,
    };

    #[test]
    fn misreading_inline_mark_coexists_with_translation_gloss() {
        let candidate = Candidate {
            text: "藤蔓".to_owned(),
            kind: CandidateKind::Chinese,
            syllables: vec!["teng".to_owned(), "man".to_owned()],
            reading: None,
            translation: Some(Translation::new(
                Language::English,
                vec![Sense {
                    part_of_speech: Some(PartOfSpeech::Noun),
                    text: "vine".to_owned(),
                    reading: None,
                    pronunciation: None,
                    fresh: false,
                }],
            )),
            aux_code: None,
            comment: None,
            misreading: vec![CharReading {
                index: 1,
                reading: "wàn".to_owned(),
            }],
        };
        let display = DisplayCandidate::from(&candidate);
        assert_eq!(display.word, "藤蔓(wàn)");
        assert_eq!(display.gloss, "n. vine");
        assert_eq!(display.gloss_text, "vine");
    }
}
