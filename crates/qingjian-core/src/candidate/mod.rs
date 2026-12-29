//! 候选词数据模型。
//!
//! 翻译是候选词的 annotation：可选、单语言、最多 [`Translation::MAX_SENSES`] 条释义。
//! 不要把它扩展成多语言并列的结构，那会破坏「一次只学一种语言」的产品原则。

mod char_reading;
mod diff;
mod furigana;
mod kind;
mod language;
mod layout;
mod list;
mod part_of_speech;
mod sense;
mod translation;

use std::borrow::Cow;

use serde::{Deserialize, Serialize};

pub use char_reading::CharReading;
pub use diff::differs_from_lead;
pub use furigana::{FuriganaSegment, furigana};
pub use kind::{CandidateKind, blockable};
pub use language::{LEARNING_LANGUAGE_OFF, Language, UnknownLanguage, learning_languages};
pub use layout::{CandidateLayout, Cell, GRID_ROWS, Grid, MAX_CELL_EMS, arrows};
pub use list::CandidateList;
pub use part_of_speech::{PartOfSpeech, UnknownPartOfSpeech};
pub use sense::Sense;
pub use translation::Translation;

/// 一个可上屏的候选。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Candidate {
    /// 上屏文本。
    pub text: String,

    /// 来源类型。
    pub kind: CandidateKind,

    /// 该候选对应的拼音音节，供平台层高亮已匹配部分。
    pub syllables: Vec<String>,

    /// 读音（如日语假名），中文候选暂不使用。
    pub reading: Option<String>,

    /// 学习语言下的译文；查不到或尚未就绪时为 `None`。
    pub translation: Option<Translation>,

    /// 候选带的编码提示：辅码筛码时是命中当前码段的那条，纯拼音 / 空码段辅码态时是词的首条辅码；
    /// 形码开了 `[code.<id>] show_code` 或纯 86 五笔 `z` 临时拼音反查时是形码编码。
    /// 壳按 `Engine::shows_candidate_code` 决定要不要显示。
    #[serde(default)]
    pub aux_code: Option<String>,

    /// 候选附带的中文释义或自定义短语备注（如 `〔~ 土耳其的一个地方，特洛伊遗址所在地〕`）。
    /// 独立于外语学习译文 [`Self::translation`]：即使关闭外语学习也能展示，开启时两者并存。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub comment: Option<String>,

    /// 错音容错命中的正音标注：列出词中读错字的 0-based 字符位置与带调正音。
    /// 非空时表示该候选通过常见错音表命中：各端在对应错字后以内联括号显示正音
    /// （如 `藤蔓(wàn)`、`大腹便(pián)便(pián)`），上屏仍提交纯词文本且不记入词频学习。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub misreading: Vec<CharReading>,
}

impl Candidate {
    /// 是否是通过常见错音表命中的容错候选。
    pub fn is_misreading(&self) -> bool {
        !self.misreading.is_empty()
    }

    /// 供候选窗 / 候选条展示的文本：普通候选原样返回；错音候选在每个读错字后紧跟 `(正音)`，
    /// 如 `藤蔓(wàn)`、`牛轧(gá)糖`、`大腹便(pián)便(pián)`。上屏文本仍是 [`Self::text`]。
    pub fn display_text(&self) -> Cow<'_, str> {
        if self.misreading.is_empty() {
            return Cow::Borrowed(&self.text);
        }
        let mut out = String::with_capacity(self.text.len() + self.misreading.len() * 8);
        for (index, ch) in self.text.chars().enumerate() {
            out.push(ch);
            if let Some(mark) = self.misreading.iter().find(|m| m.index == index) {
                out.push('(');
                out.push_str(&mark.reading);
                out.push(')');
            }
        }
        Cow::Owned(out)
    }
}
