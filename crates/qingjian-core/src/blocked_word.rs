//! 一条屏蔽词：只挡这一个词，还是挡掉所有含有它的候选。

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct BlockedWord {
    pub text: String,

    /// 只挡文本与它相同的候选（字母不分大小写）；否则含有它的候选都挡（区分大小写）。
    pub exact: bool,
}

impl BlockedWord {
    /// 只挡 `text` 这一个词；去掉首尾空白后是空的给 `None`。
    pub fn exact(text: &str) -> Option<Self> {
        Self::new(text, true)
    }

    /// 含有 `text` 的都挡；去掉首尾空白后是空的给 `None`（空串会命中一切）。
    pub fn containing(text: &str) -> Option<Self> {
        Self::new(text, false)
    }

    fn new(text: &str, exact: bool) -> Option<Self> {
        let text = text.trim();
        (!text.is_empty()).then(|| Self {
            text: text.to_owned(),
            exact,
        })
    }

    /// 文本是 `text` 的候选要不要挡掉。
    pub fn hides(&self, text: &str) -> bool {
        if !self.exact {
            return text.contains(self.text.as_str());
        }
        self.text == text
            || self
                .text
                .chars()
                .flat_map(char::to_lowercase)
                .eq(text.chars().flat_map(char::to_lowercase))
    }
}

#[cfg(test)]
mod tests {
    use super::BlockedWord;

    #[test]
    fn blank_words_are_refused() {
        assert_eq!(BlockedWord::exact(" "), None);
        assert_eq!(BlockedWord::containing(""), None);
        assert_eq!(BlockedWord::exact(" Nina ").unwrap().text, "Nina");
    }

    #[test]
    fn exact_words_hide_only_themselves_in_any_case() {
        let nina = BlockedWord::exact("Nina").unwrap();
        assert!(nina.hides("Nina") && nina.hides("nina") && nina.hides("NINA"));
        assert!(!nina.hides("Ninas") && !nina.hides("我是Nina"));
        let word = BlockedWord::exact("你哪").unwrap();
        assert!(word.hides("你哪") && !word.hides("你哪里"));
    }

    #[test]
    fn containing_words_hide_longer_ones_and_mind_the_case() {
        let word = BlockedWord::containing("优惠券").unwrap();
        assert!(word.hides("优惠券") && word.hides("优惠券领取"));
        assert!(!BlockedWord::containing("nina").unwrap().hides("Nina"));
    }
}
