//! 字节偏移音节 DAG 上的统一 Viterbi：多种边界切法共用一张词图与一次动态规划，
//! 按词库前缀存在性剪枝多音节扩展，不再把切分截成少数形状分别转换。

use std::collections::HashSet;
use std::sync::Arc;

use qingjian_dictionary::{AuxCodeLookup, Match, SyllablePattern};

use super::super::{
    Conversion, EMITTED_SPAN_POOL, LatticeEdge, MAX_WORD_SYLLABLES, Personal, SECONDARY_PENALTY,
    SearchInput, SearchLimits, SpanCache, SpanWord, fallback_log_prob, kept_hits, reading_cost,
};
use super::{NoModel, Node, UNKNOWN_LOG_PROB, backtrack, best_predecessor, populate_histories};
use crate::ranking::path_weight_bonus;

/// DAG 词图搜索返回的一条路径：除了整句结果外，附带沿路走过的音节边与覆盖到的最远顶点。
#[derive(Debug, Clone)]
pub struct LatticePath {
    /// 整句转换结果。
    pub conversion: Conversion,

    /// 沿路按顺序走过的每条音节边 `(起点顶点下标, 该起点边表下标)`。
    pub edges: Vec<(usize, usize)>,

    /// 这条路径覆盖到的终止顶点下标（全图连通时等于 `graph.len()`，存在不可解析尾段时小于 `graph.len()`）。
    pub end: usize,
}

/// 在音节 DAG 上做一次统一 bigram Viterbi，返回得分最高的整句路径。
pub fn convert_lattice<W, C>(
    input: &SearchInput<'_, W, C>,
    graph: &[Vec<LatticeEdge<'_>>],
    beam_width: usize,
    cache: &mut SpanCache,
) -> Option<Conversion>
where
    W: Fn(&str) -> u32,
    C: Fn(usize, &str) -> f64,
{
    convert_lattice_paths(input, graph, beam_width, 1, cache)
        .into_iter()
        .next()
}

/// 在音节 DAG 上做一次统一 bigram Viterbi，返回得分最高的前 `k` 条去重整句路径。
///
/// `graph` 按顶点下标 `0..end` 排列，`graph[start]` 是从 `start` 出发的单音节边（`edge.to <= end`）。
/// 从每个可达顶点按词库 `has_longer` 剪枝向外展开最多 [`MAX_WORD_SYLLABLES`] 个音节，
/// 命中的词直接在 `nodes[start] -> nodes[edge.to]` 上松弛；词库无更长词的前缀原地停下。
pub fn convert_lattice_paths<W, C>(
    input: &SearchInput<'_, W, C>,
    graph: &[Vec<LatticeEdge<'_>>],
    beam_width: usize,
    k: usize,
    cache: &mut SpanCache,
) -> Vec<Conversion>
where
    W: Fn(&str) -> u32,
    C: Fn(usize, &str) -> f64,
{
    convert_lattice_paths_detailed(input, graph, beam_width, k, true, cache)
        .into_iter()
        .map(|path| path.conversion)
        .collect()
}

/// 同 [`convert_lattice_paths`]，返回每条路径走过的边与终止顶点；`allow_placeholder` 为假时不填占位音节，
/// 终态不可达时退回最远可达顶点（供双拼直接辅码处理锁码无命中或不可解析尾段）。
pub fn convert_lattice_paths_detailed<W, C>(
    input: &SearchInput<'_, W, C>,
    graph: &[Vec<LatticeEdge<'_>>],
    beam_width: usize,
    k: usize,
    allow_placeholder: bool,
    cache: &mut SpanCache,
) -> Vec<LatticePath>
where
    W: Fn(&str) -> u32,
    C: Fn(usize, &str) -> f64,
{
    let end = graph.len();
    if end == 0 || beam_width == 0 || k == 0 {
        return Vec::new();
    }
    let total: f64 = input
        .dictionaries
        .iter()
        .map(|d| d.total_frequency() as f64)
        .sum::<f64>()
        .max(1.0);
    let log_total = total.ln();

    let supports_ids = input.model.lookup_word_id("").is_some();

    let mut nodes: Vec<Vec<Node>> = (0..=end).map(|_| Vec::new()).collect();
    let mut steps: Vec<Vec<Vec<(usize, usize)>>> = (0..=end).map(|_| Vec::new()).collect();
    nodes[0].push(Node {
        start: 0,
        text: String::new(),
        syllables: Vec::new(),
        score: 0.0,
        back: 0,
        placeholder: false,
        penalty: 0.0,
        fallback: 0.0,
        word_id: None,
        history: None,
    });
    steps[0].push(Vec::new());

    let mut span: Vec<Vec<SyllablePattern<'_>>> = Vec::with_capacity(MAX_WORD_SYLLABLES);
    let mut aux_span: Vec<Option<&str>> = Vec::with_capacity(MAX_WORD_SYLLABLES);
    let mut edge_path: Vec<(usize, usize)> = Vec::with_capacity(MAX_WORD_SYLLABLES);
    for start in 0..end {
        prune_lattice(&mut nodes[start], &mut steps[start], beam_width);
        if nodes[start].is_empty() || graph[start].is_empty() {
            continue;
        }
        if supports_ids && start > 0 {
            populate_histories(&mut nodes, start, input.model);
        }
        let mut any = false;
        let mut ctx = ExpandContext {
            input,
            graph,
            end,
            start,
            log_total,
            supports_ids,
            cache,
            nodes: &mut nodes,
            steps: &mut steps,
            any: &mut any,
        };
        expand(
            &mut ctx,
            start,
            1,
            0.0,
            0,
            &mut span,
            &mut aux_span,
            &mut edge_path,
        );
        if allow_placeholder
            && !any
            && let Some(edge) = graph[start].first()
        {
            let text = edge.patterns.first().map_or("", |p| p.text);
            let (score, back) = best_predecessor(
                &nodes,
                start,
                text,
                None,
                false,
                &NoModel,
                Personal::NONE,
                UNKNOWN_LOG_PROB,
            );
            let penalty = nodes[start][back].penalty + edge.penalty;
            let word_id = if supports_ids {
                input.model.lookup_word_id(text).flatten()
            } else {
                None
            };
            nodes[edge.to].push(Node {
                start,
                text: text.to_owned(),
                syllables: vec![text.to_owned()],
                score: score - edge.penalty,
                back,
                placeholder: true,
                penalty,
                fallback: UNKNOWN_LOG_PROB,
                word_id,
                history: None,
            });
            steps[edge.to].push(vec![(start, 0)]);
        }
    }
    let target = if !nodes[end].is_empty() || allow_placeholder {
        end
    } else {
        (1..=end)
            .rev()
            .find(|&vertex| !nodes[vertex].is_empty())
            .unwrap_or(0)
    };
    if target == 0 {
        return Vec::new();
    }
    prune_lattice(&mut nodes[target], &mut steps[target], beam_width);
    let mut paths: Vec<LatticePath> = Vec::with_capacity(k.min(nodes[target].len()));
    for index in 0..nodes[target].len() {
        if paths.len() >= k {
            break;
        }
        let conversion = backtrack(&nodes, target, index, input.model);
        if !paths.iter().any(|p| p.conversion.text == conversion.text) {
            let edges = backtrack_edges(&nodes, &steps, target, index);
            paths.push(LatticePath {
                conversion,
                edges,
                end: target,
            });
        }
    }
    paths
}

struct ExpandContext<'ctx, 'g, 'b, W, C> {
    input: &'ctx SearchInput<'b, W, C>,
    graph: &'g [Vec<LatticeEdge<'g>>],
    end: usize,
    start: usize,
    log_total: f64,
    supports_ids: bool,
    cache: &'ctx mut SpanCache,
    nodes: &'ctx mut [Vec<Node>],
    steps: &'ctx mut [Vec<Vec<(usize, usize)>>],
    any: &'ctx mut bool,
}

#[allow(clippy::too_many_arguments)]
fn expand<'ctx, 'g, 'b, W, C>(
    ctx: &mut ExpandContext<'ctx, 'g, 'b, W, C>,
    vertex: usize,
    depth: usize,
    edge_penalty: f64,
    paid_aux_edges: usize,
    span: &mut Vec<Vec<SyllablePattern<'g>>>,
    aux_span: &mut Vec<Option<&'g str>>,
    edge_path: &mut Vec<(usize, usize)>,
) where
    W: Fn(&str) -> u32,
    C: Fn(usize, &str) -> f64,
{
    let limits = ctx.input.limits;
    for (edge_index, edge) in ctx.graph[vertex].iter().enumerate() {
        span.push(edge.patterns.clone());
        aux_span.push(edge.aux);
        edge_path.push((vertex, edge_index));
        let penalty_sum = edge_penalty + edge.penalty;
        let paid_aux = paid_aux_edges + usize::from(edge.aux.is_some() && edge.penalty > 0.0);
        // 多音节词库词同时命中 ≥2 条未锁定直接辅码边（如双字词 `ABxCDy` 的 `3+3`）时，
        // 偶然撞车的概率极低，只收一条辅码边的均衡代价，其余额外辅码边按 `aux_word_relief` 减免
        // （不减免模糊音等非辅码代价；两字拆成两个散单字仍按两条边全额计罚）。
        let effective_penalty = if depth >= 2 && paid_aux >= 2 && ctx.input.aux_word_relief > 0.0 {
            let relief = (paid_aux - 1) as f64 * ctx.input.aux_word_relief;
            (penalty_sum - relief).max(0.0)
        } else {
            penalty_sum
        };
        let limit = lattice_span_limit(span, &limits);
        let compute = || span_candidates_step(ctx.input, span, aux_span, limit + EMITTED_SPAN_POOL);
        // 没有辅码约束时按格子模式查缓存（复用键缓冲，命中零分配）；带辅码的格子另起一串键
        let (hits, has_longer) = if aux_span.iter().all(Option::is_none) {
            ctx.cache.get_or_insert_step_toned(span, &[], compute)
        } else {
            ctx.cache
                .get_or_insert_step(SpanCache::aux_key(span, aux_span), compute)
        };
        if !hits.is_empty() {
            *ctx.any = true;
            for (_, hit) in kept_hits(&hits, limit, ctx.start, ctx.input.emission) {
                let bonus = path_weight_bonus((ctx.input.weight)(&hit.text), hit.syllables.len());
                let fallback =
                    fallback_log_prob(&hit.text, hit.frequency, hit.secondary, ctx.log_total);
                let emitted = (ctx.input.emission)(ctx.start, &hit.text, &hit.syllables);
                let word_id = if ctx.supports_ids {
                    ctx.input.model.lookup_word_id(&hit.text).flatten()
                } else {
                    None
                };
                let (score, back) = best_predecessor(
                    ctx.nodes,
                    ctx.start,
                    &hit.text,
                    word_id,
                    ctx.supports_ids,
                    ctx.input.model,
                    ctx.input.personal,
                    fallback,
                );
                let penalty = ctx.nodes[ctx.start][back].penalty + hit.penalty + effective_penalty;
                ctx.nodes[edge.to].push(Node {
                    start: ctx.start,
                    text: hit.text.clone(),
                    syllables: hit.syllables.clone(),
                    score: score + bonus - hit.penalty - hit.tone - hit.reading - effective_penalty
                        + emitted,
                    back,
                    placeholder: false,
                    penalty,
                    fallback,
                    word_id,
                    history: None,
                });
                ctx.steps[edge.to].push(edge_path.clone());
            }
        }
        if has_longer
            && depth < MAX_WORD_SYLLABLES
            && edge.to < ctx.end
            && !ctx.graph[edge.to].is_empty()
        {
            expand(
                ctx,
                edge.to,
                depth + 1,
                penalty_sum,
                paid_aux,
                span,
                aux_span,
                edge_path,
            );
        }
        edge_path.pop();
        aux_span.pop();
        span.pop();
    }
}

/// 同 `span_candidates`，同时合并全部词库的 `has_longer`，给 DAG 词图剪枝。
/// 带辅码约束时在排序与截断名额之前先逐字核对辅码前缀，避免冷门同音字被词频预截淘汰。
fn span_candidates_step<W, C>(
    input: &SearchInput<'_, W, C>,
    span: &[Vec<SyllablePattern<'_>>],
    aux_span: &[Option<&str>],
    limit: usize,
) -> (Vec<SpanWord>, bool)
where
    W: Fn(&str) -> u32,
    C: Fn(usize, &str) -> f64,
{
    let filter_aux = !input.aux_codes.is_empty() && aux_span.iter().any(Option::is_some);
    let mut has_longer = false;
    // 边查边截：超过 `compact_at` 条就按得分去重留前 `keep` 条，留量是最终 `limit` 的两倍，多出的一半留给后面的同字去重
    let keep = limit.saturating_mul(2).max(16);
    let compact_at = keep.saturating_mul(8).max(512);
    let mut scored: Vec<(f64, Match<'_>)> = Vec::new();
    for dictionary in input.dictionaries {
        let longer = dictionary.visit_exact_alt_step(span, |m| {
            let seen = (input.weight)(m.text) + input.personal.count(m.text);
            if m.frequency == 0 && seen == 0 {
                return;
            }
            if filter_aux && !matches_word_aux(input.aux_codes, m.text, aux_span) {
                return;
            }
            let secondary = if m.secondary { -SECONDARY_PENALTY } else { 0.0 };
            let score =
                f64::from(m.frequency.max(1)) * (1.0 + f64::from(seen)) * (-secondary).exp();
            scored.push((score, m));
            if scored.len() >= compact_at {
                scored.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
                scored.dedup_by(|a, b| a.1.text == b.1.text);
                scored.truncate(keep);
            }
        });
        has_longer |= longer;
    }
    scored.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
    scored.dedup_by(|a, b| a.1.text == b.1.text);
    scored.truncate(limit);
    let words = scored
        .into_iter()
        .map(|(_, hit)| SpanWord {
            text: hit.text.to_owned(),
            syllables: hit.syllables().map(str::to_owned).collect(),
            frequency: hit.frequency,
            secondary: hit.secondary,
            penalty: 0.0,
            tone: 0.0,
            reading: reading_cost(&hit),
        })
        .collect();
    (words, has_longer)
}

/// 逐字校验 `word` 是否满足 `aux_span` 中每个非空位置的辅码前缀约束。
pub(super) fn matches_word_aux(
    aux_codes: &[Arc<dyn AuxCodeLookup>],
    word: &str,
    aux_span: &[Option<&str>],
) -> bool {
    let mut chars = word.chars();
    for opt_prefix in aux_span {
        let Some(ch) = chars.next() else {
            return false;
        };
        if let Some(prefix) = opt_prefix {
            let mut buf = [0u8; 4];
            let s = ch.encode_utf8(&mut buf);
            if !aux_codes
                .iter()
                .any(|table| table.code_with_prefix(s, prefix).is_some())
            {
                return false;
            }
        }
    }
    chars.next().is_none()
}

/// DAG 格子的候选名额：有简拼位置时走 `abbreviated_span_candidates`；完整音节格按该格覆盖的
/// 同码读法组合数等比放大（最多 3 倍），避免单码 1 种读法（如 `ding` / `xiang`）混入生僻同音字，
/// 同时让 4–5 种读法共享一格的码（如 `7426` / `98`）不至于把次高频音节挤出词图。
fn lattice_span_limit(span: &[Vec<SyllablePattern<'_>>], limits: &SearchLimits) -> usize {
    if span.iter().any(|p| p.iter().any(|t| !t.complete)) {
        return limits.abbreviated_span_candidates;
    }
    let combinations = span
        .iter()
        .map(|p| p.len().max(1))
        .fold(1usize, usize::saturating_mul)
        .min(3);
    limits.span_candidates * combinations
}

/// 回溯节点链上沿途走过的全部音节边。
fn backtrack_edges(
    nodes: &[Vec<Node>],
    steps: &[Vec<Vec<(usize, usize)>>],
    mut pos: usize,
    mut index: usize,
) -> Vec<(usize, usize)> {
    let mut chunks: Vec<&[(usize, usize)]> = Vec::new();
    while pos > 0 {
        let node = &nodes[pos][index];
        chunks.push(&steps[pos][index]);
        pos = node.start;
        index = node.back;
    }
    chunks.reverse();
    chunks
        .into_iter()
        .flat_map(|chunk| chunk.iter().copied())
        .collect()
}

/// 按得分降序留前 `beam_width` 条，同结尾词只留最高分的一条：
/// DAG 上不同起点的边可能落在同一字节偏移上且词形相同，后续二元转移分一样，去重可省出束宽给别的词。
fn prune_lattice(nodes: &mut Vec<Node>, steps: &mut Vec<Vec<(usize, usize)>>, beam_width: usize) {
    let mut order: Vec<usize> = (0..nodes.len()).collect();
    order.sort_by(|&a, &b| {
        nodes[b]
            .score
            .partial_cmp(&nodes[a].score)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    let mut seen: HashSet<String> = HashSet::with_capacity(beam_width);
    let mut kept_indices: Vec<usize> = Vec::with_capacity(beam_width.min(nodes.len()));
    for idx in order {
        if kept_indices.len() >= beam_width {
            break;
        }
        if seen.insert(nodes[idx].text.clone()) {
            kept_indices.push(idx);
        }
    }
    let mut old_nodes: Vec<Option<Node>> = nodes.drain(..).map(Some).collect();
    let mut old_steps: Vec<Option<Vec<(usize, usize)>>> = steps.drain(..).map(Some).collect();
    for idx in kept_indices {
        if let (Some(node), Some(step)) = (old_nodes[idx].take(), old_steps[idx].take()) {
            nodes.push(node);
            steps.push(step);
        }
    }
}
