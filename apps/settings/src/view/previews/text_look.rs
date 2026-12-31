//! 设置里会改变预览里文字的几样，用来区分缓存。

use qingjian_render::{TextWeights, UserFonts};

/// 不受设置影响的预览（主题卡片、主题详情）用缺省值。
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct TextLook {
    /// 候选、拼音、译文、序号字号的位模式。
    pub sizes: [u32; 4],

    pub weights: TextWeights,

    pub fonts: UserFonts,
}
