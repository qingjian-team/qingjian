//! 整句转换一次搜索里不变的输入：词库、语言模型、个人数据、打分函数、声调、辅码表、出字分与搜索规模。

use std::sync::Arc;

use qingjian_dictionary::{AuxCodeLookup, Dictionary};

use super::{LanguageModel, Personal, SearchLimits};

/// 每个词各字的额外得分：`(起始音节位置, 词, 词的读音)` → 分。
pub type Emission<'a> = &'a dyn Fn(usize, &str, &[String]) -> f64;

/// 没有选词模型时的出字分：恒 0。
const NO_EMISSION: Emission<'static> = &|_, _, _| 0.0;

/// 整句转换一次搜索的输入，束搜索的每一层都原样往下传。
/// `weight(词)` 是用户选择次数，`cost(位置, 命中的音节)` 是那个位置命中这种写法要扣的分（敲的原样 0）。
pub struct SearchInput<'a, W, C> {
    pub dictionaries: &'a [&'a Dictionary],

    pub model: &'a dyn LanguageModel,

    /// 个人 n-gram 与插值参数；没有个人数据就是 [`Personal::NONE`]。
    pub personal: Personal<'a>,

    pub weight: W,

    pub cost: C,

    /// 注音每个位置敲的声调（与音节位置对齐，可以更短；全拼 / 双拼为空）。
    pub tones: &'a [Option<u8>],

    /// 辅码表（双拼直接辅码词图逐字校验辅码前缀用；空表示不做辅码校验）。
    pub aux_codes: &'a [Arc<dyn AuxCodeLookup>],

    /// 与音节位置对齐的逐字辅码前缀约束（供固定切分下的多路径 Viterbi 过滤，空表示不约束）。
    pub aux_constraints: &'a [Option<&'a str>],

    /// DAG 词图里多音节词库词同时满足 ≥2 个未锁定直接辅码边时，每条额外辅码边减免的代价（默认 0）。
    pub aux_word_relief: f64,

    /// 选词模型按音节出的字分布给词的分，加在路径上，也决定格子名额外多收哪几个词；没有模型时恒 0。
    pub emission: Emission<'a>,

    pub limits: SearchLimits,
}

impl<'a, W, C> SearchInput<'a, W, C>
where
    W: Fn(&str) -> u32,
    C: Fn(usize, &str) -> f64,
{
    /// 没有声调、没有辅码表、没有出字分、搜索规模用缺省的输入。
    pub fn new(
        dictionaries: &'a [&'a Dictionary],
        model: &'a dyn LanguageModel,
        personal: Personal<'a>,
        weight: W,
        cost: C,
    ) -> Self {
        Self {
            dictionaries,
            model,
            personal,
            weight,
            cost,
            tones: &[],
            aux_codes: &[],
            aux_constraints: &[],
            aux_word_relief: 0.0,
            emission: NO_EMISSION,
            limits: SearchLimits::DEFAULT,
        }
    }

    pub fn with_tones(self, tones: &'a [Option<u8>]) -> Self {
        Self { tones, ..self }
    }

    pub fn with_aux_codes(self, aux_codes: &'a [Arc<dyn AuxCodeLookup>]) -> Self {
        Self { aux_codes, ..self }
    }

    pub fn with_aux_constraints(self, aux_constraints: &'a [Option<&'a str>]) -> Self {
        Self {
            aux_constraints,
            ..self
        }
    }

    pub fn with_aux_word_relief(self, aux_word_relief: f64) -> Self {
        Self {
            aux_word_relief,
            ..self
        }
    }

    pub fn with_emission(self, emission: Emission<'a>) -> Self {
        Self { emission, ..self }
    }

    pub fn with_limits(self, limits: SearchLimits) -> Self {
        Self { limits, ..self }
    }
}
