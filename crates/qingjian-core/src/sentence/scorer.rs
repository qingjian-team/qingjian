/// 整句生成时的输入任务模式，对应新版通变的 `<input:*>` 条件 token。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum GenerationMode {
    /// 完整全拼（含干净的中英数字混输）。
    #[default]
    Full,
    /// 末尾音节未打完的逐键进行中状态（如 `mingtia`）。
    Partial,
    /// 简拼或简全拼混输（如 `jttqzh`）。
    Abbreviated,
    /// 触发过拼写纠错的敲错输入（如 `nihooma`）。
    Typo,
}

impl GenerationMode {
    /// 与训练侧 `p2c/input_tasks.py` 对齐的条件 token 名。
    pub fn token_name(self) -> &'static str {
        match self {
            Self::Full => "<input:full>",
            Self::Partial => "<input:partial>",
            Self::Abbreviated => "<input:abbreviated>",
            Self::Typo => "<input:typo>",
        }
    }
}

/// 整句路径的第二打分来源：给 Viterbi 出的前几条路径再打一次分，与路径本身的得分对数线性插值。
/// Core 只认这个 trait，实现在 `qingjian-neural`。
pub trait SentenceScorer: Send {
    /// 每条 `texts` 的 log 概率，与 `texts` 一一对应。算不了（模型出错）返回空 Vec，调用方就当没有这个打分。
    ///
    /// 两个条件都给，实现按自己训练时的条件挑用、忽略另一个：
    /// `context` 是光标前文（字级模型用），`keys` 是这批路径共同解释的那段用户按键（P2C 用）。
    fn score(&self, context: &str, keys: &str, texts: &[&str]) -> Vec<f64>;

    /// 不经词图，直接从按键生成整句，最好的在前。生成不了（字级模型没有这个能力、或模型出错）返回空 Vec。
    ///
    /// 词图只会把整段按键读成拼音，中英混输（`yongdockerbushuhenfangbian`）与生词在它那里根本没有路径；
    /// P2C 训练时见过的就是「按键 → 汉字」，这条路不受词图的读法限制。
    fn generate(&self, _keys: &str, _beam: usize, _max_chars: usize) -> Vec<String> {
        Vec::new()
    }

    /// 生成时可用光标前文；不认前文的模型退回 [`Self::generate`]。
    fn generate_with_context(
        &self,
        _context: &str,
        keys: &str,
        beam: usize,
        max_chars: usize,
    ) -> Vec<String> {
        self.generate(keys, beam, max_chars)
    }

    /// 生成时同时传入输入任务模式（全拼 / 未完成末音节 / 简拼 / 敲错）；未实现者退回到 [`Self::generate_with_context`]。
    fn generate_with_mode(
        &self,
        context: &str,
        keys: &str,
        _mode: GenerationMode,
        beam: usize,
        max_chars: usize,
    ) -> Vec<String> {
        self.generate_with_context(context, keys, beam, max_chars)
    }

    /// 生成带 P2C log 概率分数的整句候选（按分数降序）；未实现者退回 [`Self::generate_with_mode`] 并附 `f64::NAN`。
    fn generate_scored(
        &self,
        context: &str,
        keys: &str,
        mode: GenerationMode,
        beam: usize,
        max_chars: usize,
    ) -> Vec<(String, f64)> {
        self.generate_with_mode(context, keys, mode, beam, max_chars)
            .into_iter()
            .map(|text| (text, f64::NAN))
            .collect()
    }

    /// 按与 [`Self::generate_scored`] 完全一致的条件（含输入模式与 `<eos>` 终止概率）给给定候选打分，
    /// 供联合排序校准词图候选与生成候选；未实现者退回 [`Self::score`]。
    fn score_with_mode(
        &self,
        context: &str,
        keys: &str,
        _mode: GenerationMode,
        texts: &[&str],
    ) -> Vec<f64> {
        self.score(context, keys, texts)
    }

    /// 是生成器（P2C）：整句以它生成的为主，不再拿它重排词图的路径；词图只在拼音没打完、敲错纠正过时兜底。
    fn generates(&self) -> bool {
        false
    }

    /// 注入词库单字读音表（`字 -> 全拼音节列表`），供端侧轻量字音约束与输出层 `head` 行剪枝；
    /// 不需要约束的打分器忽略即可。
    fn attach_readings(&mut self, _readings: &[(char, Vec<String>)]) {}
}
