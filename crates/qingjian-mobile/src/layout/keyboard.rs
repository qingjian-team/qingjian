//! 软键盘与候选条几何排版引擎：与 Android `KeyboardLayout.kt` / `KeyboardMetrics.kt` 对齐，
//! 统一按 10 单位网格排布全键盘、九宫格与数字键盘，并按平台参数预留地球键槽位。

use super::{KeySlot, KeyboardMode, LayoutSpec, SideSlot, SurfaceMetrics};
use crate::layout::build::fourteen_key::build_fourteen_key;
use crate::layout::build::japanese::build_japanese;
use crate::layout::build::nine_key::NINE_KEY_SIDE_PUNCT_FULL;
use crate::layout::build::nine_key::NINE_KEY_SIDE_PUNCT_HALF;
use crate::layout::build::nine_key::build_nine_key;
use crate::layout::build::numeric::NUMERIC_SIDE_SYMBOLS;
use crate::layout::build::numeric::build_numeric;
use crate::layout::build::qwerty::build_qwerty;
use crate::layout::build::shuangpin::build_shuangpin;
use crate::layout::build::stroke::build_stroke;
use crate::layout::build::symbols::build_symbols;
use crate::layout::build::zhuyin::build_zhuyin;
use crate::layout::half_of_full;
use crate::session::InputLanguage;
use bamboo_slip::DirtyRect;

/// 候选条逻辑高度（点），与安卓候选条的 62dp 同值。
pub const STRIP_HEIGHT_PT: f32 = 62.0;

/// 每一行的标准宽度单位（与安卓 `KeyboardLayout.UNITS_PER_ROW` 同值）。
pub(in crate::layout) const UNITS_PER_ROW: f32 = 10.0;

/// 九宫格 / 数字键盘左侧栏的单位宽度（与安卓 `SIDE_WIDTH` 同值）。
pub(in crate::layout) const SIDE_WIDTH_UNITS: f32 = 1.5;

/// 九宫格左侧栏跨越的行数（前三行）。
pub(in crate::layout) const SIDE_ROWS: usize = 3;

/// 左侧栏一屏可见条目数（与安卓 `SideColumn.VISIBLE_ITEMS = 4f` 同值）。
pub(in crate::layout) const SIDE_VISIBLE_ITEMS: f32 = 4.0;

/// 键盘区边缘与键间距（逻辑点）。
pub(in crate::layout) const EDGE_PT: f32 = 2.0;

pub(in crate::layout) const GAP_X_PT: f32 = 2.5;

pub(in crate::layout) const GAP_Y_PT: f32 = 4.0;

pub(in crate::layout) const TOP_PADDING_PT: f32 = 4.0;

pub(in crate::layout) const BOTTOM_PADDING_PT: f32 = 4.0;

#[derive(Debug, Clone)]
pub struct KeyboardLayout {
    /// 当前布局模式。
    pub mode: KeyboardMode,

    /// 当前输入语言（中文 / 英文 / 日语）。
    pub language: InputLanguage,

    /// 构造本次布局使用的容器参数。
    pub metrics: SurfaceMetrics,

    /// 画布总像素宽。
    pub width_px: u32,

    /// 画布总像素高。
    pub height_px: u32,

    /// 像素缩放倍数。
    pub scale: f32,

    /// 顶部浮条（常用语编辑条 / 快捷翻译条）像素高度；未打开时为 0。
    pub top_bar_height_px: f32,

    /// 候选条像素高度。
    pub strip_height_px: f32,

    /// 所有键帽槽位。
    pub keys: Vec<KeySlot>,

    /// 九宫格 / 数字键盘左侧栏容器区域 `(x, y, width, height)`；全键盘为 `None`。
    pub side_bounds: Option<SideBounds>,

    /// 面板常用手排布（影响目录面板分类栏、候选展开操作列与各面板表头返回键位置）。
    pub thumb_side: crate::layout::ThumbSide,

    /// 九宫格非组句时左侧栏自定义标点（为空时使用内置默认序列，#1017）。
    pub nine_key_punct: Vec<String>,

    /// 按配置与容器宽度判断分体开关是否生效（不含当前模式是否支持分体）。
    pub split_enabled: bool,

    /// 本次布局是否实际按分体排布（与实际生成的键位严格一致）。
    pub is_split: bool,

    /// 分体模式下是否在右半区重复 `G` / `V` 键。
    pub split_duplicate_keys: bool,

    /// 裁剪后的分体中缝宽度百分比（50..=150）。
    pub split_gap_percent: u16,
}

impl KeyboardLayout {
    /// 按模式、容器尺寸和布局配置生成像素级键位布局。
    pub fn build(mode: KeyboardMode, metrics: SurfaceMetrics, spec: &LayoutSpec) -> Self {
        let scale = metrics.clamped_scale();
        let width_px = metrics.width_px();
        let height_px = metrics.height_px();
        let safe_bottom_px = (metrics.safe_bottom_pt.max(0.0) * scale).min(height_px as f32 * 0.2);
        let strip_height_px = (STRIP_HEIGHT_PT * spec.text_scale().max(1.0) * scale)
            .min((height_px as f32 - safe_bottom_px) * 0.38);
        let desired_top = (spec.top_bar_height_pt.max(0.0) * scale).round();
        let max_top =
            (height_px as f32 - strip_height_px - safe_bottom_px - 120.0 * scale).max(0.0);
        let top_bar_height_px = desired_top.min(max_top);
        let kb_top = top_bar_height_px + strip_height_px;
        let kb_height = (height_px as f32 - kb_top - safe_bottom_px).max(120.0 * scale);
        let split_enabled = spec.is_split_enabled(metrics.width_pt);
        let is_split = match mode {
            KeyboardMode::Numeric => false,
            KeyboardMode::Symbols => split_enabled,
            _ if spec.language == InputLanguage::Japanese => split_enabled,
            KeyboardMode::Qwerty | KeyboardMode::Wubi | KeyboardMode::Shuangpin => split_enabled,
            KeyboardMode::FourteenKey
            | KeyboardMode::Zhuyin
            | KeyboardMode::NineKey
            | KeyboardMode::Stroke => split_enabled && !metrics.chinese_mode,
        };
        let split_duplicate_keys = spec.split.duplicate_keys;
        let split_gap_percent = spec.split.clamped_gap_percent();

        let (keys, side_bounds) = match mode {
            KeyboardMode::Numeric => {
                build_numeric(width_px as f32, kb_top, kb_height, scale, metrics, spec)
            }
            KeyboardMode::Symbols => (
                build_symbols(
                    width_px as f32,
                    kb_top,
                    kb_height,
                    scale,
                    metrics,
                    spec,
                    is_split,
                ),
                None,
            ),
            _ if spec.language == InputLanguage::Japanese => (
                build_japanese(
                    width_px as f32,
                    kb_top,
                    kb_height,
                    scale,
                    metrics,
                    spec,
                    is_split,
                ),
                None,
            ),
            KeyboardMode::Qwerty | KeyboardMode::Wubi => (
                build_qwerty(
                    width_px as f32,
                    kb_top,
                    kb_height,
                    scale,
                    metrics,
                    spec,
                    is_split,
                ),
                None,
            ),
            KeyboardMode::Shuangpin => (
                build_shuangpin(
                    width_px as f32,
                    kb_top,
                    kb_height,
                    scale,
                    metrics,
                    &spec.shuangpin_layout,
                    spec.shuangpin_hints,
                    spec,
                    is_split,
                ),
                None,
            ),
            KeyboardMode::FourteenKey => (
                build_fourteen_key(
                    width_px as f32,
                    kb_top,
                    kb_height,
                    scale,
                    metrics,
                    spec,
                    is_split,
                ),
                None,
            ),
            KeyboardMode::Zhuyin => (
                build_zhuyin(
                    width_px as f32,
                    kb_top,
                    kb_height,
                    scale,
                    metrics,
                    spec,
                    is_split,
                ),
                None,
            ),
            KeyboardMode::NineKey => build_nine_key(
                width_px as f32,
                kb_top,
                kb_height,
                scale,
                metrics,
                spec,
                is_split,
            ),
            KeyboardMode::Stroke => build_stroke(
                width_px as f32,
                kb_top,
                kb_height,
                scale,
                metrics,
                spec,
                is_split,
            ),
        };

        Self {
            mode,
            language: spec.language,
            metrics,
            width_px,
            height_px,
            scale,
            top_bar_height_px,
            strip_height_px,
            keys,
            side_bounds,
            thumb_side: spec.thumb_side,
            nine_key_punct: spec.nine_key_punct.clone(),
            split_enabled,
            is_split,
            split_duplicate_keys,
            split_gap_percent,
        }
    }

    /// 候选条顶边像素坐标（等于顶部浮条像素高度）。
    pub fn strip_top_px(&self) -> f32 {
        self.top_bar_height_px
    }

    /// 候选条底边像素坐标（即键盘区顶边）。
    pub fn strip_bottom_px(&self) -> f32 {
        self.top_bar_height_px + self.strip_height_px
    }

    /// 顶部浮条脏矩形（未打开时为空矩形）。
    pub fn top_bar_dirty_rect(&self) -> DirtyRect {
        if self.top_bar_height_px <= 0.0 {
            return DirtyRect::empty();
        }
        DirtyRect::from_bounds(
            0.0,
            0.0,
            self.width_px as f32,
            self.top_bar_height_px,
            self.width_px,
            self.height_px,
        )
    }

    /// 判断点是否落在顶部浮条区域内。
    pub fn in_top_bar(&self, y_px: f32) -> bool {
        self.top_bar_height_px > 0.0 && y_px >= 0.0 && y_px < self.top_bar_height_px
    }

    /// 候选条脏矩形（含底部分隔线）。
    pub fn strip_dirty_rect(&self) -> DirtyRect {
        DirtyRect::from_bounds(
            0.0,
            self.strip_top_px(),
            self.width_px as f32,
            self.strip_bottom_px() + self.scale.ceil(),
            self.width_px,
            self.height_px,
        )
    }

    /// 左侧栏脏矩形；全键盘返回空矩形。
    pub fn side_dirty_rect(&self) -> DirtyRect {
        let Some((x, y, w, h)) = self.side_bounds else {
            return DirtyRect::empty();
        };
        let pad = (2.0 * self.scale).ceil();
        DirtyRect::from_bounds(
            x - pad,
            y - pad,
            x + w + pad,
            y + h + pad,
            self.width_px,
            self.height_px,
        )
    }

    /// 构造左侧栏条目槽位与最大滚动距离（静止每格占 1/4 高，超出可上下滚动）。
    pub fn build_side_slots_scrolled(
        &self,
        pinyin_choices: &[String],
        scroll_px: f32,
    ) -> (Vec<SideSlot>, f32) {
        let Some((x, y, width, height)) = self.side_bounds else {
            return (Vec::new(), 0.0);
        };
        let (items, is_pinyin): (Vec<String>, bool) = match self.mode {
            KeyboardMode::NineKey | KeyboardMode::Stroke if !pinyin_choices.is_empty() => {
                (pinyin_choices.to_vec(), true)
            }
            KeyboardMode::NineKey | KeyboardMode::Stroke => {
                if self.nine_key_punct.is_empty() {
                    let source = if self.metrics.full_width_punct {
                        &NINE_KEY_SIDE_PUNCT_FULL
                    } else {
                        &NINE_KEY_SIDE_PUNCT_HALF
                    };
                    (source.iter().map(|s| (*s).to_owned()).collect(), false)
                } else {
                    let full = self.metrics.full_width_punct;
                    let mapped = self
                        .nine_key_punct
                        .iter()
                        .map(|s| match half_of_full(s) {
                            Some(half) if !full => half.to_string(),
                            _ => s.clone(),
                        })
                        .collect();
                    (mapped, false)
                }
            }
            KeyboardMode::Numeric => (
                NUMERIC_SIDE_SYMBOLS
                    .iter()
                    .map(|s| (*s).to_owned())
                    .collect(),
                false,
            ),
            KeyboardMode::Qwerty
            | KeyboardMode::FourteenKey
            | KeyboardMode::Shuangpin
            | KeyboardMode::Wubi
            | KeyboardMode::Zhuyin
            | KeyboardMode::Symbols => return (Vec::new(), 0.0),
        };
        if items.is_empty() {
            return (Vec::new(), 0.0);
        }
        let item_h = height / SIDE_VISIBLE_ITEMS;
        let max_scroll = (items.len() as f32 * item_h - height).max(0.0);
        let offset = scroll_px.clamp(0.0, max_scroll);
        let slots = items
            .into_iter()
            .enumerate()
            .map(|(index, label)| SideSlot {
                index,
                label,
                is_pinyin,
                x,
                y: y + index as f32 * item_h - offset,
                width,
                height: item_h,
            })
            .collect();
        (slots, max_scroll)
    }

    /// 构造左侧栏条目槽位（默认零滚动，供无滚动上下文调用）。
    pub fn build_side_slots(&self, pinyin_choices: &[String]) -> Vec<SideSlot> {
        self.build_side_slots_scrolled(pinyin_choices, 0.0).0
    }

    /// 命中测试键帽（先精确命中，未中时在键盘区内按 10pt 缝隙容错找最近键）。
    pub fn hit_key(&self, x_px: f32, y_px: f32) -> Option<usize> {
        if let Some(slot) = self.keys.iter().find(|key| key.contains(x_px, y_px)) {
            return Some(slot.id);
        }
        if y_px < self.strip_bottom_px() {
            return None;
        }
        if let Some((sx, sy, sw, sh)) = self.side_bounds
            && x_px >= sx
            && x_px <= sx + sw
            && y_px >= sy
            && y_px <= sy + sh
        {
            return None;
        }
        let max_dist_sq = (10.0 * self.scale).powi(2);
        self.keys
            .iter()
            .filter_map(|key| {
                let cx = x_px.clamp(key.x, key.x + key.width);
                let cy = y_px.clamp(key.y, key.y + key.height);
                let dist_sq = (x_px - cx).powi(2) + (y_px - cy).powi(2);
                (dist_sq <= max_dist_sq).then_some((key.id, dist_sq))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(id, _)| id)
    }

    /// 命中测试侧栏（支持上下滚动偏移，严格裁切在 `side_bounds` 内）。
    pub fn hit_side_scrolled(
        &self,
        x_px: f32,
        y_px: f32,
        pinyin_choices: &[String],
        scroll_px: f32,
    ) -> Option<SideSlot> {
        let (sx, sy, sw, sh) = self.side_bounds?;
        if x_px < sx || x_px > sx + sw || y_px < sy || y_px > sy + sh {
            return None;
        }
        self.build_side_slots_scrolled(pinyin_choices, scroll_px)
            .0
            .into_iter()
            .find(|slot| slot.contains(x_px, y_px))
    }

    /// 命中测试侧栏（默认零滚动）。
    pub fn hit_side(&self, x_px: f32, y_px: f32, pinyin_choices: &[String]) -> Option<SideSlot> {
        self.hit_side_scrolled(x_px, y_px, pinyin_choices, 0.0)
    }

    /// 判断点是否落在候选条区域内。
    pub fn in_strip(&self, y_px: f32) -> bool {
        y_px >= self.strip_top_px() && y_px <= self.strip_bottom_px()
    }
}

/// 左侧栏像素边界 `(x, y, width, height)`。
pub(in crate::layout) type SideBounds = (f32, f32, f32, f32);
