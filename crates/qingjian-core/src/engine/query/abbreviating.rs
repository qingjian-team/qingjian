//! 含 `zh` / `ch` / `sh` 歧义的纯简拼整句：走字节偏移音节 DAG，让双字母声母与拆开的两个单字母声母一起竞争。

use crate::engine::Learner;
use crate::sentence::{self, Conversion};
use crate::{Engine, Segmentation};

/// 纯简拼字节偏移 DAG 里双字母声母边（`zh` / `ch` / `sh`，吃 2 键产 1 音节）的均衡代价：
/// 拆成两个单字母声母（`z + h` / `c + h` / `s + h`）会多出 1 个音节（多 0–1 次 bigram 转移，约 −5 到 −7）；
/// 给双字母声母边扣这个代价后，双声母能凑出高频词（`wbsh` → 我不是）时仍稳居第一，
/// 凑不出时拆成两声母的通顺长句（`wxqsh` → 我想去上海、`jtqsh` → 今天去上海）可以胜出。
const DIGRAPH_INITIAL_PENALTY: f64 = 3.0;

/// 纯简拼整句走字节偏移 DAG 的最短按键数：3 字母含 `zh/ch/sh`（`csh`、`bzh`、`dsh`）主要在打 2–3 字词，
/// 词级已按上下文分公平竞争，不必用 DAG 拼出「从上海」「年之后」这类整句压过词级首选。
const MIN_ABBR_LATTICE_LETTERS: usize = 4;

impl Engine {
    /// 含 `zh` / `ch` / `sh` 双字母声母歧义的长全拼纯简拼（≥ 4 键，如 `wxqsh`、`jtqsh`、`jtsmsh`）：
    /// 改走字节偏移音节 DAG，让双字母声母与拆成两个单字母声母的所有组合在一次 Viterbi 里竞争。
    pub(in crate::engine) fn is_ambiguous_abbreviated(&self, best: &Segmentation) -> bool {
        self.shuangpin.is_none()
            && !self.zhuyin
            && best.letters() >= MIN_ABBR_LATTICE_LETTERS
            && best.syllables.len() >= 2
            && best.syllables.iter().all(|s| !s.complete)
            && best
                .syllables
                .iter()
                .any(|s| matches!(s.text.as_str(), "zh" | "ch" | "sh"))
    }

    /// 在字节偏移 DAG 上做含 `zh/ch/sh` 歧义的纯简拼整句转换：每个双字母声母位同时挂
    /// 「跨 2 顶点的双声母边（带 [`DIGRAPH_INITIAL_PENALTY`]）」与「两段跨 1 顶点的单声母边」。
    pub(in crate::engine) fn abbreviated_lattice_paths(
        &self,
        best: &Segmentation,
        want: usize,
    ) -> Vec<Conversion> {
        // 先算顶点总数：双字母声母占 2 格，其余音节占 1 格
        let total_vertices: usize = best
            .syllables
            .iter()
            .map(|s| {
                if matches!(s.text.as_str(), "zh" | "ch" | "sh") {
                    2
                } else {
                    1
                }
            })
            .sum();
        let mut graph: Vec<Vec<sentence::LatticeEdge<'_>>> =
            (0..total_vertices).map(|_| Vec::new()).collect();
        // 每条边对应的模糊音展开模式单独存，再借给 `LatticeEdge`
        let mut expanded_storage: Vec<(usize, usize, f64, crate::fuzzy::Expanded)> = Vec::new();
        let mut pos = 0;
        for syllable in &best.syllables {
            let text = syllable.text.as_str();
            if matches!(text, "zh" | "ch" | "sh") {
                let first = &text[..1];
                let second = &text[1..];
                expanded_storage.push((
                    pos,
                    pos + 2,
                    DIGRAPH_INITIAL_PENALTY,
                    self.fuzzy
                        .expand(&[qingjian_dictionary::SyllablePattern::prefix(text)]),
                ));
                expanded_storage.push((
                    pos,
                    pos + 1,
                    0.0,
                    self.fuzzy
                        .expand(&[qingjian_dictionary::SyllablePattern::prefix(first)]),
                ));
                expanded_storage.push((
                    pos + 1,
                    pos + 2,
                    0.0,
                    self.fuzzy
                        .expand(&[qingjian_dictionary::SyllablePattern::prefix(second)]),
                ));
                pos += 2;
            } else {
                expanded_storage.push((
                    pos,
                    pos + 1,
                    0.0,
                    self.fuzzy.expand(&[syllable.pattern()]),
                ));
                pos += 1;
            }
        }
        for (from, to, penalty, expanded) in &expanded_storage {
            if let Some(patterns) = expanded.positions().into_iter().next() {
                graph[*from].push(sentence::LatticeEdge {
                    to: *to,
                    patterns,
                    penalty: *penalty,
                    aux: None,
                });
            }
        }
        let dictionaries = self.all_dictionaries();
        let input = sentence::SearchInput::new(
            &dictionaries,
            &*self.language_model,
            self.personal(),
            |text| self.learner.weight(text),
            |_, _| 0.0,
        )
        .with_limits(self.search_limits);
        let beam = self.search_limits.beam_width;
        let mut paths = sentence::convert_lattice_paths(
            &input,
            &graph,
            beam,
            want,
            &mut self.span_cache.borrow_mut(),
        );
        // `DIGRAPH_INITIAL_PENALTY` 是跨音节数长度均衡偏置，不是敲错代价，不把原样简拼路径标成 altered
        for path in &mut paths {
            path.penalty = 0.0;
        }
        paths
    }
}
