use crate::engine::input_log::ChoiceNote;

/// 上一次查询留给输入日志的摘要：上屏时才知道选了什么，查询时才知道看到了什么，两头在这里接上。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct QuerySnapshot {
    /// 查询时的作用域（原始键）。
    pub scope: String,

    /// 整段的切分（`'` 连接），纠错生效时是纠正后的。
    pub pinyin: String,

    /// 拼写纠错是否生效。
    pub corrected: bool,

    /// 候选文本按顺序（只留前面一段，够定位选了第几个；已滤掉通讯录隐私名字）。
    pub candidates: Vec<String>,

    /// 实际排在首位的候选是否是通讯录隐私名字：为真时 `candidates[0]` 实为第 2 位，不得把它当成被跳过的首位。
    pub lead_is_private: bool,

    /// 排在最前的整句（整句或纯汉字生成整句），用来判断上屏的是不是用户另挑的备选整句。
    pub lead_sentence: Option<String>,

    /// 候选顺序经过了神经重排。
    pub rescored: bool,

    /// 选词模型排过这页。
    pub choice: Option<ChoiceNote>,

    /// 这次查询的参数位置上有 `cb`：候选里有剪贴板带来的内容，上屏后不进日志（不是用户打的字）。
    pub clipboard: bool,
}

impl QuerySnapshot {
    /// 最多留多少条候选文本来定位「选了第几个」。
    pub const MAX_CANDIDATES: usize = 32;
}
