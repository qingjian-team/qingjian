//! 设置里的字号：盖过主题候选、拼音、译文、序号的字号，行高按同一比例缩放。
//! 序号（`index`）与拼音（`preedit`）没单独设时仍按原有规则缩放；主题自定义的其它样式不动。

use bamboo_slip::FontSpec;

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct TextSizes {
    /// 候选字字号（点）；`None` 用主题的。
    pub candidate: Option<f32>,

    /// 拼音行字号（点）；`None` 按主题与既有缩放规则。
    pub preedit: Option<f32>,

    /// 译文字号（点）；`None` 用主题的。
    pub annotation: Option<f32>,

    /// 序号与页码字号（点）；`None` 跟着候选字缩放。
    pub index: Option<f32>,
}

impl TextSizes {
    /// 配置里的候选与译文字号：不是正数的当没填，拼音与序号保持默认。
    pub fn new(candidate: f32, annotation: f32) -> Self {
        let positive = |size: f32| (size.is_finite() && size > 0.0).then_some(size);
        Self {
            candidate: positive(candidate),
            preedit: None,
            annotation: positive(annotation),
            index: None,
        }
    }

    /// 全部四项（候选、拼音、译文、序号）字号：不是正数的当没填。
    pub fn all(candidate: f32, preedit: f32, annotation: f32, index: f32) -> Self {
        let positive = |size: f32| (size.is_finite() && size > 0.0).then_some(size);
        Self {
            candidate: positive(candidate),
            preedit: positive(preedit),
            annotation: positive(annotation),
            index: positive(index),
        }
    }

    /// `name` 样式相对主题的缩放比；`theme_size` 是主题里对应基准样式的字号。
    pub(super) fn ratio(&self, name: &str, theme_size: impl Fn(&str) -> Option<f32>) -> f32 {
        let (wanted, base) = match name {
            "candidate" => (self.candidate, "candidate"),
            "index" => match self.index {
                Some(index) => (Some(index), "index"),
                None => (self.candidate, "candidate"),
            },
            "preedit" => match self.preedit {
                Some(preedit) => (Some(preedit), "preedit"),
                None => (self.candidate, "candidate"),
            },
            "annotation" => (self.annotation, "annotation"),
            _ => return 1.0,
        };
        match (wanted, theme_size(base)) {
            (Some(wanted), Some(base)) if base > 0.0 => wanted / base,
            _ => 1.0,
        }
    }
}

/// 字号与行高一起乘。
pub(super) fn scaled(spec: FontSpec, ratio: f32) -> FontSpec {
    FontSpec {
        size: spec.size * ratio,
        line_height: spec.line_height * ratio,
        ..spec
    }
}
