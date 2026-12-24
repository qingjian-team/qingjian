//! 上屏后联想的计数板：每次上屏前看联想里有没有接下来真正上屏的词。

/// 联想给几个：与手机候选条一致。
const LIMIT: usize = 8;

/// 上屏后联想的命中情况。
#[derive(Debug, Default, Clone, Copy)]
pub struct FollowUpTally {
    /// 接着上一个中文词上屏的次数（句首不算）。
    pub total: usize,

    /// 其中给得出联想的次数。
    pub offered: usize,

    /// 接下来上屏的内容以首位联想开头的次数。
    pub top1: usize,

    /// 以前三个里某一个开头的次数。
    pub top3: usize,

    /// 以全部联想里某一个开头的次数。
    pub any: usize,
}

impl FollowUpTally {
    /// 在 `next` 上屏之前调。联想词是 `next` 的开头就算命中：点它之后接着点或接着打都省了键。
    pub fn note(&mut self, engine: &qingjian_core::Engine, next: &str) {
        if !engine.has_follow_up_context() {
            return;
        }
        self.total += 1;
        let words = engine.follow_ups(LIMIT);
        self.offered += usize::from(!words.is_empty());
        if let Some(at) = words
            .iter()
            .position(|word| next.starts_with(word.as_str()))
        {
            self.top1 += usize::from(at == 0);
            self.top3 += usize::from(at < 3);
            self.any += 1;
        }
    }
}
