//! 布局构造附加参数（回车文案、双拼配置、当前语言与单手排布）。

use std::sync::Arc;

use qingjian_core::{ShuangpinLayout, ShuangpinScheme};

use super::SplitConfig;
use crate::session::InputLanguage;

/// 面板常用手排布（与 Android `Settings.Arrangement` / iOS `SharedStore.arrangement` 一一对应）：
/// - `None`（0）：标准默认排布（符号分类在底、表头返回在左、候选展开操作列在右）
/// - `Left`（1）：左手便捷（符号分类竖列与返回在左、候选展开操作列在左、表头返回在左）
/// - `Right`（2）：右手便捷（符号分类竖列与返回在右、表头返回镜像到右上、功能操作列在左）
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ThumbSide {
    #[default]
    None,
    Left,
    Right,
}

impl ThumbSide {
    /// 壳层传来的编号，认不出的按标准。
    pub fn from_u8(value: u8) -> Self {
        match value {
            1 => Self::Left,
            2 => Self::Right,
            _ => Self::None,
        }
    }

    /// 功能面板里点一下切到的下一档。
    pub fn next(self) -> Self {
        match self {
            Self::None => Self::Left,
            Self::Left => Self::Right,
            Self::Right => Self::None,
        }
    }

    /// 是否偏向某只手（功能面板按钮亮起）。
    pub fn is_active(self) -> bool {
        self != Self::None
    }

    /// 写回壳层设置 `arrangement` 的值。
    pub fn setting_value(self) -> &'static str {
        match self {
            Self::None => "STANDARD",
            Self::Left => "LEFT_THUMB",
            Self::Right => "RIGHT_THUMB",
        }
    }

    /// 功能面板按钮下的文字。
    pub fn feature_label(self) -> &'static str {
        match self {
            Self::None => "常用手",
            Self::Left => "左手",
            Self::Right => "右手",
        }
    }

    /// 功能面板按钮上的字。
    pub fn feature_glyph(self) -> &'static str {
        match self {
            Self::None => "手",
            Self::Left => "左",
            Self::Right => "右",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct LayoutSpec {
    /// 回车键文案（如「换行」「发送」「搜索」）。
    pub return_label: String,

    /// 双拼键位表（内置或自定义，仅 `KeyboardMode::Shuangpin` 使用）。
    pub shuangpin_layout: Arc<ShuangpinLayout>,

    /// 双拼键帽是否印声韵母提示。
    pub shuangpin_hints: bool,

    /// 当前输入语言（中文 / 英文 / 日语）。
    pub language: InputLanguage,

    /// 点按语言键切到的另一侧配对语言。
    pub partner: InputLanguage,

    /// 面板常用手排布（标准 / 左手便捷 / 右手便捷）。
    pub thumb_side: ThumbSide,

    /// 候选字号缩放百分比（默认 100；小 88 / 标准 100 / 大 115 / 特大 130）。
    pub text_scale_pct: u16,

    /// 键面字号缩放百分比（默认 100；小 88 / 标准 100 / 大 115 / 特大 130）。
    pub key_text_scale_pct: u16,

    /// 全键盘底排空格右侧是否显示句号键（关掉后宽度并入空格，减少误触，#1370）。
    pub show_period_key: bool,
    /// 九宫格非组句时左侧栏自定义标点（为空时使用内置默认序列，#1017）。
    pub nine_key_punct: Vec<String>,

    /// 顶部浮条（常用语/剪贴板编辑条、快捷翻译条）占用的逻辑高度（点；未打开时为 0）。
    pub top_bar_height_pt: f32,

    /// 分体键盘配置（开关模式、重复 G/V 与中缝宽度）。
    pub split: SplitConfig,

    /// 是否临时抑制分体键盘（如悬浮游戏键盘等窄容器场景）。
    pub split_suppressed: bool,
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

    /// 当前容器逻辑宽度下是否启用分体键盘。
    pub fn is_split_enabled(&self, width_pt: f32) -> bool {
        !self.split_suppressed && self.split.mode.is_active(width_pt)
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
            shuangpin_layout: Arc::new(ShuangpinScheme::Xiaohe.layout().clone()),
            shuangpin_hints: true,
            language: InputLanguage::Chinese,
            partner: InputLanguage::English,
            thumb_side: ThumbSide::None,
            text_scale_pct: 100,
            key_text_scale_pct: 100,
            show_period_key: true,
            nine_key_punct: Vec::new(),
            top_bar_height_pt: 0.0,
            split: SplitConfig::default(),
            split_suppressed: false,
        }
    }
}
