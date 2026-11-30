//! 组句展示状态的枚举。

use std::time::Instant;

use qingjian_core::{CandidateLayout, Query};
use qingjian_platform::protocol::PreeditSegment;

use super::association::AssociationWord;

/// 当前组句缓冲对应的展示状态。缓冲变化时重建，导航只挪高亮，云端词异步并进 `layout`。
pub(crate) enum Composed {
    /// 已确认写入的五笔词语联想。
    WordAssociation {
        words: Vec<AssociationWord>,

        anchor: u64,

        view: u64,

        page: usize,

        expires_at: Instant,
    },
    /// 纯五笔上屏后的候选。没有待提交编码，不占用应用文档的组句范围。
    FollowUps {
        words: Vec<String>,

        expires_at: Instant,
    },

    /// 越南语 Simple Telex：转换结果第一、原始按键第二，无拼音查询状态。
    Vietnamese {
        text: String,

        candidates: Vec<qingjian_core::Candidate>,
    },

    /// 正常查到候选。
    Candidates {
        /// preedit 分段。
        preedit: Vec<PreeditSegment>,

        /// 光标在拼音行里的字符位置。
        cursor: usize,

        /// 双拼「输入框显示原始按键」开着时，应用输入框里改放这一串；关着为 `None`，输入框与拼音行一样。
        typed_keys: Option<TypedKeys>,

        /// 本地 + 云端槽位的候选布局。
        layout: CandidateLayout,

        /// 这轮查询的结果（候选已挪进 `layout`）：高亮候选的读音切法不同时拼音行按它重切，见 [`Query::follow`]。
        spelling: Box<Query>,

        /// 正在等待的手动请求序号，收到后消费；重建输入时清除。
        manual_sequence: Option<u64>,
    },

    /// 查询失败（如上屏后剩下不可切分的残余）：显示原始拼音、无候选。
    /// 不能回空帧，否则组句非空却没有候选窗，只有 clear / 切输入法能解。
    Raw {
        /// 原始拼音。
        text: String,

        /// 光标字符位置。
        cursor: usize,
    },
}

/// 应用输入框里的原始按键与光标（字符下标）。
pub(crate) struct TypedKeys {
    pub(crate) text: String,
    pub(crate) cursor: usize,
}
