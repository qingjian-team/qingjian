//! 选词模型按音节出的字分布（知意的 composition 头）：每个音节一行，各字的 log 概率。整句词图拿它给路径上的字打分。

use std::collections::HashMap;
use std::sync::Arc;

/// 一次输入的字分布。
#[derive(Debug, Clone)]
pub struct CharTable {
    /// 字 → 列号，同一个模型的所有表共用。
    pub index: Arc<HashMap<char, u32>>,

    /// 每个音节一行，长度与模型字表相同。
    rows: Vec<Vec<f32>>,

    /// 每行的最大值：词图按「比这个位置最好的字差多少」打分，各位置一样公平。
    best: Vec<f32>,

    /// 字分布得分在整句词图里的权重，模型不给就是 [`DEFAULT_EMISSION_WEIGHT`]。
    weight: f64,

    /// 字分布里一个字的最低分（字表外、概率极小的字按它算）。
    floor: f64,

    /// 读音被敲错边、模糊音改过的字固定扣的分（乘权重前）。
    altered: f64,
}

/// 字分布得分的缺省权重。
pub(super) const DEFAULT_EMISSION_WEIGHT: f64 = 0.5;
const DEFAULT_EMISSION_FLOOR: f64 = -12.0;
const DEFAULT_ALTERED_EMISSION: f64 = -4.0;

impl CharTable {
    pub fn new(index: Arc<HashMap<char, u32>>, rows: Vec<Vec<f32>>) -> Self {
        let best = rows
            .iter()
            .map(|row| row.iter().copied().fold(f32::NEG_INFINITY, f32::max))
            .collect();
        Self {
            index,
            rows,
            best,
            weight: DEFAULT_EMISSION_WEIGHT,
            floor: DEFAULT_EMISSION_FLOOR,
            altered: DEFAULT_ALTERED_EMISSION,
        }
    }

    /// 这个模型的字分布在整句词图里占多重：同一套打分规则下，各版模型的字分布准头不一样，权重按模型在开发集上扫出来。
    pub fn with_weight(self, weight: f64) -> Self {
        Self { weight, ..self }
    }

    /// 一次性按 [`super::ChoiceProfile`] 套用字分布的权重、下限与改读扣分。
    pub fn with_profile(self, profile: super::ChoiceProfile) -> Self {
        Self {
            weight: profile.emission_weight,
            floor: profile.emission_floor,
            altered: profile.altered_emission,
            ..self
        }
    }

    pub fn weight(&self) -> f64 {
        self.weight
    }

    pub fn floor(&self) -> f64 {
        self.floor
    }

    pub fn altered(&self) -> f64 {
        self.altered
    }

    /// 第 `slot` 个音节读成 `ch` 比这个位置最好的字差多少（≤ 0）。
    pub fn relative(&self, slot: usize, ch: char) -> Option<f32> {
        Some(self.log_prob(slot, ch)? - *self.best.get(slot)?)
    }

    /// 第 `slot` 个音节读成 `ch` 的 log 概率；越界或字表里没有这个字返回 `None`。
    pub fn log_prob(&self, slot: usize, ch: char) -> Option<f32> {
        let column = *self.index.get(&ch)? as usize;
        self.rows.get(slot)?.get(column).copied()
    }
}
