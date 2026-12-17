//! 布局构造附加参数（回车文案、双拼配置、当前语言与单手排布）。

use qingjian_core::ShuangpinScheme;

use crate::session::InputLanguage;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LayoutSpec {
    /// 回车键文案（如「换行」「发送」「搜索」）。
    pub return_label: String,

    /// 双拼方案（仅 `KeyboardMode::Shuangpin` 使用）。
    pub shuangpin_scheme: ShuangpinScheme,

    /// 双拼键帽是否印声韵母提示。
    pub shuangpin_hints: bool,

    /// 当前输入语言（中文 / 英文 / 日语）。
    pub language: InputLanguage,

    /// 点按语言键切到的另一侧配对语言。
    pub partner: InputLanguage,

    /// 左手单手排布。
    pub left_thumb: bool,

    /// 候选字号缩放百分比（默认 100；小 88 / 标准 100 / 大 115 / 特大 130）。
    pub text_scale_pct: u16,

    /// 键面字号缩放百分比（默认 100；小 88 / 标准 100 / 大 115 / 特大 130）。
    pub key_text_scale_pct: u16,
}

impl LayoutSpec {
    /// 候选字号缩放系数。
    pub fn text_scale(&self) -> f32 {
        (f32::from(self.text_scale_pct) / 100.0).clamp(0.75, 1.5)
    }

    /// 键面字号缩放系数。
    pub fn key_text_scale(&self) -> f32 {
        (f32::from(self.key_text_scale_pct) / 100.0).clamp(0.75, 1.5)
    }
    /// 语言键键帽主文字（当前语言，如「中」「英」「日」）。
    pub fn language_key_label(&self) -> String {
        self.language.short_label().to_owned()
    }

    /// 语言键键帽右上角小字（点按切换到的目标语言）。
    pub fn language_key_hint(&self) -> Option<String> {
        (self.partner != self.language).then(|| self.partner.short_label().to_owned())
    }
}

impl Default for LayoutSpec {
    fn default() -> Self {
        Self {
            // 空串表示无自定义动作，绘制矢量回车图标
            return_label: String::new(),
            shuangpin_scheme: ShuangpinScheme::Xiaohe,
            shuangpin_hints: true,
            language: InputLanguage::Chinese,
            partner: InputLanguage::English,
            left_thumb: false,
            text_scale_pct: 100,
            key_text_scale_pct: 100,
        }
    }
}
