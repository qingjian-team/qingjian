//! 框的填充：纯色（颜色写法同 `color`，可带条件）、线性 / 径向渐变、图片（拉伸或九宫格）。
//!
//! - 线性：`{ "linear": 90, "stops": ["@a", "@b"] }`，角度同 CSS（0 自下而上、90 自左而右），渐变线长到盒子对角。
//! - 径向：`{ "radial": [0.5, 0.5], "stops": [...] }`，圆心按盒子宽高的比例，半径到最远的角。
//! - 色标：颜色（均分），或 `["@a", 0.3]` 带位置（0–1）。
//! - 图片：`{ "image": "images/bg.png", "slice": [24, 24, 24, 24], "scale": 2 }`，路径相对 `theme.json`；
//!   `slice` 是九宫格四边切进去的图片像素（上右下左），不写就整张拉伸；`scale` 是一个点对几个图片像素（2 倍图写 2），缺省 1；
//!   `"repeat": "round"` 让四边与中间按整块平铺（不写 `slice` 时整张图平铺），缺省 `"stretch"` 拉伸。
//! - 按外观分开：`{ "light": 填充, "dark": 填充 }`，两边各是上面任一种写法。

use serde::Deserialize;

use crate::theme::file::ColorSpec;

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(untagged)]
pub(crate) enum FillSpec {
    Linear {
        /// 角度（度）。
        linear: f32,

        stops: Vec<StopSpec>,
    },

    Radial {
        /// 圆心，盒子宽高的比例。
        radial: [f32; 2],

        stops: Vec<StopSpec>,
    },

    Image {
        /// 相对 `theme.json` 的路径。
        image: String,

        /// 九宫格切边（图片像素，上右下左）。
        slice: Option<[f32; 4]>,

        /// 一个点对几个图片像素。
        #[serde(default = "default_scale")]
        scale: f32,

        /// 四边与中间拉伸还是平铺。
        #[serde(default)]
        repeat: RepeatSpec,
    },

    Color(ColorSpec),

    /// 浅色、深色外观各一种填充。
    Adaptive {
        light: Box<FillSpec>,

        dark: Box<FillSpec>,
    },
}

/// 渐变的一个色标。
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(untagged)]
pub(crate) enum StopSpec {
    /// 带位置（0–1）。
    At(ColorSpec, f32),

    /// 不带位置，按顺序均分。
    Even(ColorSpec),
}

/// 九宫格四边与中间怎么铺满。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum RepeatSpec {
    #[default]
    Stretch,

    /// 按整块平铺，块数取整、每块略微伸缩铺满。
    Round,
}

fn default_scale() -> f32 {
    1.0
}

impl FillSpec {
    /// 用到的全部颜色（校验用）。
    pub(crate) fn colors(&self) -> Vec<&ColorSpec> {
        match self {
            Self::Linear { stops, .. } | Self::Radial { stops, .. } => {
                stops.iter().map(StopSpec::color).collect()
            }
            Self::Image { .. } => Vec::new(),
            Self::Color(color) => vec![color],
            Self::Adaptive { light, dark } => {
                let mut colors = light.colors();
                colors.extend(dark.colors());
                colors
            }
        }
    }

    /// 用到的全部图片路径（预加载用）。
    pub(crate) fn images(&self) -> Vec<&str> {
        match self {
            Self::Image { image, .. } => vec![image.as_str()],
            Self::Adaptive { light, dark } => {
                let mut images = light.images();
                images.extend(dark.images());
                images
            }
            Self::Linear { .. } | Self::Radial { .. } | Self::Color(_) => Vec::new(),
        }
    }

    /// 按外观取出实际用的那种填充。
    pub(crate) fn for_appearance(&self, dark: bool) -> &Self {
        match self {
            Self::Adaptive { light, dark: night } => {
                if dark { night } else { light }.for_appearance(dark)
            }
            other => other,
        }
    }
}

impl StopSpec {
    pub(crate) fn color(&self) -> &ColorSpec {
        match self {
            Self::At(color, _) | Self::Even(color) => color,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_every_fill_form() {
        let parse = |json: &str| serde_json::from_str::<FillSpec>(json).unwrap();
        assert!(matches!(parse(r#""@accent""#), FillSpec::Color(_)));
        assert!(matches!(
            parse(r#"{ "if": "highlighted", "then": "@a", "else": "@b" }"#),
            FillSpec::Color(ColorSpec::Switch { .. })
        ));
        let FillSpec::Linear { linear, stops } =
            parse(r##"{ "linear": 90, "stops": ["#ff0000", ["@b", 0.3]] }"##)
        else {
            panic!("not linear");
        };
        assert_eq!(linear, 90.0);
        assert!(matches!(stops[1], StopSpec::At(_, position) if position == 0.3));
        assert!(matches!(
            parse(r#"{ "radial": [0.5, 0.2], "stops": ["@a", "@b"] }"#),
            FillSpec::Radial { .. }
        ));
        let FillSpec::Image { slice, scale, .. } =
            parse(r#"{ "image": "images/bg.png", "slice": [8, 8, 8, 8] }"#)
        else {
            panic!("not image");
        };
        assert_eq!((slice, scale), (Some([8.0; 4]), 1.0));
        let FillSpec::Image { repeat, .. } =
            parse(r#"{ "image": "images/edge.svg", "slice": [8, 8, 8, 8], "repeat": "round" }"#)
        else {
            panic!("not image");
        };
        assert_eq!(repeat, RepeatSpec::Round);
    }

    #[test]
    fn adaptive_fill_picks_by_appearance() {
        let parse = |json: &str| serde_json::from_str::<FillSpec>(json).unwrap();
        let fill = parse(
            r##"{ "light": { "image": "images/day.svg" }, "dark": { "linear": 180, "stops": ["#000000", "#111111"] } }"##,
        );
        assert!(matches!(fill.for_appearance(false), FillSpec::Image { .. }));
        assert!(matches!(fill.for_appearance(true), FillSpec::Linear { .. }));
        assert_eq!(fill.images(), ["images/day.svg"]);
    }
}
