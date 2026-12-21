use crate::i18n::tr_args;

/// 用户要求删掉一个候选（[`super::Engine::forget`]）之后，实际清掉了什么。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Forgotten {
    /// 它是用户词（云端词、自动造词、导入前学的词），已从用户词里删掉，本地不再出。
    pub user_word: bool,

    /// 清掉了对它的学习：选择次数、按输入串记的选择、个人 n-gram 里与它有关的转移。
    pub learning: bool,

    /// 它是云联想给出的词句，已记入本地云端屏蔽表，后续云联想不再推荐（issue #1331）。
    pub cloud_blocked: bool,
}

impl Forgotten {
    /// 什么都没清（词库里的词或整句，没学过）。
    pub fn is_nothing(&self) -> bool {
        !self.user_word && !self.learning && !self.cloud_blocked
    }

    /// 删完给用户看的一句话（显示在拼音行旁）。
    pub fn describe(&self, text: &str) -> String {
        if self.cloud_blocked {
            tr_args("forget.cloud", &[("text", &text)])
        } else if self.user_word {
            tr_args("forget.user_word", &[("text", &text)])
        } else if self.learning {
            tr_args("forget.learning", &[("text", &text)])
        } else {
            tr_args("forget.nothing", &[("text", &text)])
        }
    }
}
