//! 按词表打分的解码：每个候选词依次连起各字母键的中心是它的「理想路径」，与实际轨迹比形状与位置，再加上词频先验。
//!
//! 只比起点、终点附近那几个键开头结尾的词（词表按首尾字母分了桶），按「先验减起终点差」这个总分上限从高到低逐个打分，
//! 上限已经比不过前几名就停，一个词算到一半超出也停；随包词表上一次解码在电脑上不到 1 ms，最慢几毫秒。
//! 形状差是下面几项距离平方之和，距离都按键的宽高归一（一个键宽 = 1）：
//! - 两条线各按长度重采样成同样多的点，逐点比的均方：顺序、位置、比例都要对得上；
//! - 词的每个字母按顺序在轨迹上找最近的点（动态规划），均方：直线划过的字母也算经过；
//! - 轨迹离理想路径最远的那一点：轨迹拐去的地方词里也得有字母（`nihao` 不是 `niao`）；
//! - 起点、终点各自离首尾字母多远：终点差一个键（`hello` 与 `help`）比中间差一点要紧得多。
//!
//! 同一个键连着两次（`ll`）在路径上是同一个点，靠词频分：`hello` 比 `helo` 常用。设计见 `docs/design/voice-and-swipe.md`「滑行」。

use super::{CornerDecoder, SwipeDecoder, SwipeKey, SwipeLexicon, SwipePoint};

#[derive(Debug, Clone, Copy, Default)]
pub struct ShapeDecoder;

/// 键宽高归一后的坐标。
type Point = (f32, f32);

impl SwipeDecoder for ShapeDecoder {
    fn decode(
        &self,
        trace: &[SwipePoint],
        keys: &[SwipeKey],
        lexicon: &SwipeLexicon,
    ) -> Vec<String> {
        if trace.is_empty() || keys.is_empty() {
            return Vec::new();
        }
        if lexicon.is_empty() {
            return CornerDecoder.decode(trace, keys, lexicon);
        }
        let width = keys.iter().map(|key| key.width).sum::<f32>() / keys.len() as f32;
        let height = keys.iter().map(|key| key.height).sum::<f32>() / keys.len() as f32;
        let unit = |x: f32, y: f32| (x / width.max(1.0), y / height.max(1.0));
        let mut centres: [Vec<Point>; 26] = Default::default();
        for key in keys {
            let letter = key.letter.to_ascii_lowercase();
            if letter.is_ascii_lowercase() {
                centres[(letter as u8 - b'a') as usize].push(unit(key.x, key.y));
            }
        }
        let points: Vec<Point> = trace.iter().map(|point| unit(point.x, point.y)).collect();
        let trace_length = path_length(&points);
        let mut sampled = Vec::with_capacity(SAMPLES);
        resample(&points, &mut sampled);
        // 每个字母只查一次桶，但起笔和落笔可以命中它的不同键帽。
        let near = |at: Point| -> Vec<_> {
            (b'a'..=b'z')
                .filter_map(|letter| {
                    let keys = &centres[(letter - b'a') as usize];
                    let centre = nearest(keys, at)?;
                    (distance(*centre, at) <= END_REACH).then_some((letter, squared(*centre, at)))
                })
                .collect()
        };
        let starts = near(sampled[0]);
        let ends = near(sampled[SAMPLES - 1]);

        // 起点、终点的差只看首尾字母，先验减去它是这个词总分的上限：按上限从高到低比，上限已经不如第几名就停
        let mut bounded = Vec::new();
        for &(first, start_cost) in &starts {
            for &(last, end_cost) in &ends {
                let ends_cost = start_cost + end_cost;
                bounded.extend(lexicon.ending(first, last).map(|(code, prior)| {
                    (prior * PRIOR_WEIGHT - ends_cost * MISMATCH_WEIGHT, code)
                }));
            }
        }
        bounded.sort_by(|a, b| b.0.total_cmp(&a.0));

        let mut best: Vec<(f32, &str)> = Vec::with_capacity(RESULTS + 1);
        let (mut path, mut ideal) = (Vec::new(), Vec::new());
        let (mut letters, mut rows) = (Vec::new(), Vec::new());
        for (bound, code) in bounded {
            // 进得了前几名、又不比第一名差太远的最低分
            let floor = match (best.first(), best.get(RESULTS - 1)) {
                (Some(&(top, _)), Some(&(last, _))) => last.max(top - SPREAD),
                (Some(&(top, _)), None) => top - SPREAD,
                _ => f32::NEG_INFINITY,
            };
            if bound < floor {
                break;
            }
            if !letter_keys(code, &centres, &sampled, &mut letters) {
                continue;
            }
            let covered = letter_path(&letters, &sampled, &mut path, &mut rows);
            let length = path_length(&path);
            if length > trace_length * LENGTH_SLACK + 1.0
                || length * LENGTH_SLACK + 1.0 < trace_length
            {
                continue;
            }
            let budget = (bound - floor) / MISMATCH_WEIGHT;
            let Some(rest) = mismatch(&sampled, &path, budget, &mut ideal, covered) else {
                continue;
            };
            let score = bound - rest * MISMATCH_WEIGHT;
            let at = best.partition_point(|&(other, other_code)| {
                other > score || (other == score && other_code < code)
            });
            if at < RESULTS {
                best.insert(at, (score, code));
                best.truncate(RESULTS);
            }
        }
        if best.is_empty() {
            return CornerDecoder.decode(trace, keys, lexicon);
        }
        best.into_iter().map(|(_, code)| code.to_owned()).collect()
    }
}

/// 同样近时按坐标打破平局，不依赖键帽的传入顺序。
fn nearest(keys: &[Point], at: Point) -> Option<&Point> {
    keys.iter().min_by(|&&a, &&b| {
        squared(a, at)
            .total_cmp(&squared(b, at))
            .then_with(|| a.0.total_cmp(&b.0))
            .then_with(|| a.1.total_cmp(&b.1))
    })
}

/// 连续重字合为一个位置，首尾键帽按计算分数上限时的规则固定。
fn letter_keys<'a>(
    code: &str,
    centres: &'a [Vec<Point>; 26],
    sampled: &[Point],
    letters: &mut Vec<&'a [Point]>,
) -> bool {
    letters.clear();
    for run in code.as_bytes().chunk_by(|a, b| a == b) {
        let keys = &centres[(run[0] - b'a') as usize];
        if keys.is_empty() {
            return false;
        }
        letters.push(keys);
    }
    let last = letters.len() - 1;
    let start = nearest(letters[0], sampled[0]).unwrap();
    let end = nearest(letters[last], sampled[SAMPLES - 1]).unwrap();
    if last == 0 && start != end {
        return false;
    }
    letters[0] = std::slice::from_ref(start);
    letters[last] = std::slice::from_ref(end);
    true
}

/// 重采样过的轨迹与词的理想路径 `path` 除起点、终点之外的形状差（见文件头）；算的过程中超过 `budget` 就回 `None`，
/// 便宜的项先算。词中选过键帽时直接复用有序匹配的均方差。
fn mismatch(
    sampled: &[Point],
    path: &[Point],
    budget: f32,
    ideal: &mut Vec<Point>,
    covered: Option<f32>,
) -> Option<f32> {
    resample(path, ideal);
    let mut total = sampled
        .iter()
        .zip(ideal.iter())
        .map(|(&a, &b)| squared(a, b))
        .sum::<f32>()
        / SAMPLES as f32;
    if total > budget {
        return None;
    }
    total += covered.unwrap_or_else(|| coverage(path, sampled));
    if total > budget {
        return None;
    }
    let wander = sampled
        .iter()
        .map(|&point| polyline_distance(point, path))
        .fold(0.0, f32::max);
    total += wander * wander;
    (total <= budget).then_some(total)
}

/// 词中有多键可选时，按轨迹顺序匹配并回溯出每次用的键帽，不枚举所有组合。
/// 唯一路径不用做这一步，等通过长度与重采样筛选后再算覆盖误差。
fn letter_path(
    letters: &[&[Point]],
    sampled: &[Point],
    path: &mut Vec<Point>,
    rows: &mut Vec<[f32; SAMPLES]>,
) -> Option<f32> {
    path.clear();
    if letters.iter().all(|keys| keys.len() == 1) {
        path.extend(letters.iter().map(|keys| keys[0]));
        return None;
    }

    rows.clear();
    let mut costs = [0.0; SAMPLES];
    for keys in letters {
        match_letter(&mut costs, sampled, keys);
        rows.push(costs);
    }
    // 倒着找每一行能接上下一字母的最小代价，得到各字母实际对应的采样点。
    let mut last = SAMPLES - 1;
    for (keys, row) in letters.iter().zip(rows.iter()).rev() {
        let mut best = 0;
        for i in 1..=last {
            if row[i] < row[best] {
                best = i;
            }
        }
        last = best;
        path.push(*nearest(keys, sampled[last]).unwrap());
    }
    path.reverse();
    Some(costs.into_iter().fold(f32::INFINITY, f32::min) / path.len() as f32)
}

/// 按顺序给每个点在轨迹上找一个不早于前一个的落点，落点距离平方之和最小时的均值。
fn coverage(path: &[Point], sampled: &[Point]) -> f32 {
    let mut costs = [0.0; SAMPLES];
    for letter in path {
        match_letter(&mut costs, sampled, std::slice::from_ref(letter));
    }
    costs.into_iter().fold(f32::INFINITY, f32::min) / path.len() as f32
}

/// 上一字母只能落在当前采样点或它之前，故只需维护上一行的前缀最小值。
fn match_letter(costs: &mut [f32], sampled: &[Point], keys: &[Point]) {
    let mut best_before = f32::INFINITY;
    for (cost, &point) in costs.iter_mut().zip(sampled) {
        best_before = best_before.min(*cost);
        let mut distance_sq = squared(keys[0], point);
        for &key in &keys[1..] {
            distance_sq = distance_sq.min(squared(key, point));
        }
        *cost = best_before + distance_sq;
    }
}

/// 沿折线按长度等分取 [`SAMPLES`] 个点写进 `out`；长度为零（一个点或原地不动）就全是起点。
fn resample(points: &[Point], out: &mut Vec<Point>) {
    out.clear();
    let total = path_length(points);
    if total <= f32::EPSILON {
        out.resize(SAMPLES, points[0]);
        return;
    }
    let step = total / (SAMPLES - 1) as f32;
    out.push(points[0]);
    let mut segment = 0;
    let mut walked = 0.0;
    for index in 1..SAMPLES - 1 {
        let target = step * index as f32;
        while segment + 2 < points.len()
            && walked + distance(points[segment], points[segment + 1]) < target
        {
            walked += distance(points[segment], points[segment + 1]);
            segment += 1;
        }
        let (a, b) = (points[segment], points[segment + 1]);
        let span = distance(a, b);
        let t = if span <= f32::EPSILON {
            0.0
        } else {
            ((target - walked) / span).clamp(0.0, 1.0)
        };
        out.push((a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t));
    }
    out.push(points[points.len() - 1]);
}

fn path_length(points: &[Point]) -> f32 {
    points
        .windows(2)
        .map(|pair| distance(pair[0], pair[1]))
        .sum()
}

/// 点到折线（一个点时就是到那个点）的最近距离。
fn polyline_distance(point: Point, path: &[Point]) -> f32 {
    if path.len() == 1 {
        return distance(point, path[0]);
    }
    path.windows(2)
        .map(|pair| segment_distance(point, pair[0], pair[1]))
        .fold(f32::INFINITY, f32::min)
}

fn segment_distance(point: Point, a: Point, b: Point) -> f32 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let squared = dx * dx + dy * dy;
    let t = if squared <= f32::EPSILON {
        0.0
    } else {
        (((point.0 - a.0) * dx + (point.1 - a.1) * dy) / squared).clamp(0.0, 1.0)
    };
    distance(point, (a.0 + dx * t, a.1 + dy * t))
}

fn squared(a: Point, b: Point) -> f32 {
    (b.0 - a.0).powi(2) + (b.1 - a.1).powi(2)
}

fn distance(a: Point, b: Point) -> f32 {
    (b.0 - a.0).hypot(b.1 - a.1)
}

/// 两条线各取多少个点比。
const SAMPLES: usize = 48;

/// 词的首尾字母键离轨迹起点、终点多远以内（键宽）才比：起落在键边上时连邻键也算上。
const END_REACH: f32 = 1.1;

/// 理想路径与轨迹的长度差多少还比：长的不超过短的这么多倍再多一个键宽。抄近路、划过头都常见，放得宽。
const LENGTH_SLACK: f32 = 1.8;

/// 形状差（键宽²）的权重；与词频先验（log10）相减成总分。
const MISMATCH_WEIGHT: f32 = 5.0;

/// 词频先验的权重：词频差十倍抵多少形状差。
const PRIOR_WEIGHT: f32 = 1.0;

/// 比第一名低这么多分的不要了（也不当备选）：最长的词也不用每个都比完。
const SPREAD: f32 = 6.0;

/// 回几个结果。
const RESULTS: usize = 5;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::swipe::fixtures::{keys, trace, trace_offset};

    /// 英文：常用词加上形状相近的干扰（`te` 是 `the` 的直线版，`hell`、`helo` 与 `hello` 只差尾巴或重字）。
    fn english() -> SwipeLexicon {
        SwipeLexicon::new(
            [
                ("the", 7.73),
                ("te", 3.5),
                ("tie", 4.6),
                ("toe", 4.2),
                ("he", 6.8),
                ("hello", 4.72),
                ("hell", 5.1),
                ("helo", 1.5),
                ("help", 5.6),
                ("ho", 4.0),
                ("world", 6.0),
                ("word", 5.6),
                ("good", 6.2),
                ("god", 5.5),
                ("you", 7.3),
                ("yo", 4.5),
                ("a", 7.4),
                ("i", 7.0),
            ]
            .map(|(code, prior)| (code.to_owned(), prior)),
        )
    }

    /// 拼音：音节串与词，`niao`、`nia` 是 `nihao` 划过的字母的子集，`zhongguo` 也比 `zhonggu`、`zhong` 长。
    fn pinyin() -> SwipeLexicon {
        SwipeLexicon::new(
            [
                ("ni", 6.5),
                ("hao", 6.0),
                ("niao", 4.8),
                ("nihao", 4.5),
                ("nia", 2.0),
                ("zhong", 6.0),
                ("zhongguo", 5.0),
                ("zhonggu", 1.0),
                ("zhuo", 4.5),
                ("zhe", 6.2),
                ("ze", 5.0),
                ("women", 5.4),
                ("wo", 6.6),
                ("wen", 5.5),
                ("xiexie", 4.6),
                ("xie", 5.8),
                ("shi", 6.9),
                ("si", 5.6),
            ]
            .map(|(code, prior)| (code.to_owned(), prior)),
        )
    }

    fn first(word: &str, lexicon: &SwipeLexicon) -> String {
        ShapeDecoder
            .decode(&trace(word), &keys(), lexicon)
            .remove(0)
    }

    #[test]
    fn english_words() {
        let lexicon = english();
        for word in [
            "the", "hello", "hell", "help", "world", "word", "good", "you",
        ] {
            assert_eq!(first(word, &lexicon), word);
        }
    }

    #[test]
    fn pinyin_syllables_and_words() {
        let lexicon = pinyin();
        for word in [
            "nihao", "zhongguo", "zhong", "women", "xiexie", "zhe", "shi",
        ] {
            assert_eq!(first(word, &lexicon), word);
        }
    }

    #[test]
    fn letters_passed_in_a_straight_line_count() {
        // q 到 p 一条直线划过 wertyuio：quip 的 u、i 都在线上，比两头的 qp 常用；qwertyuiop 一样形状但没那么常用
        let lexicon = SwipeLexicon::new(
            [("qp", 1.0), ("quip", 3.0), ("qwertyuiop", 2.0)].map(|(c, p)| (c.to_owned(), p)),
        );
        assert_eq!(first("quip", &lexicon), "quip");
        assert_eq!(first("qwertyuiop", &lexicon), "quip");
    }

    #[test]
    fn off_centre_traces_still_decode() {
        let lexicon = english();
        let keys = keys();
        for offset in [(30.0, 0.0), (-25.0, 35.0), (0.0, -40.0)] {
            for word in ["the", "hello", "world"] {
                let decoded = ShapeDecoder.decode(&trace_offset(word, offset), &keys, &lexicon);
                assert_eq!(decoded[0], word, "{offset:?}");
            }
        }
    }

    #[test]
    fn gives_several_results_best_first() {
        let decoded = ShapeDecoder.decode(&trace("hello"), &keys(), &english());
        assert_eq!(decoded[0], "hello");
        assert!(decoded.contains(&"helo".to_owned()));
        assert!(decoded.len() <= RESULTS);
    }

    #[test]
    fn a_single_point_is_a_one_letter_word() {
        let point = SwipePoint { x: 52.0, y: 210.0 };
        assert_eq!(ShapeDecoder.decode(&[point], &keys(), &english())[0], "a");
    }

    #[test]
    fn nearby_copies_do_not_duplicate_words_or_depend_on_key_order() {
        let mut keys = keys();
        let g = *keys.iter().find(|key| key.letter == 'g').unwrap();
        keys.push(SwipeKey { x: g.x + 60.0, ..g });
        let lexicon = SwipeLexicon::new([("gag".into(), 5.0), ("gaag".into(), 4.0)]);
        for _ in 0..2 {
            assert_eq!(
                ShapeDecoder.decode(&trace("gag"), &keys, &lexicon),
                ["gag", "gaag"]
            );
            keys.reverse();
        }
    }

    #[test]
    fn two_interior_occurrences_follow_the_trace_in_order() {
        let (a, left, b, right, c) = ((0., 0.), (1., 1.), (2., 0.), (3., 1.), (4., 0.));
        let expected = [a, left, b, right, c];
        let mut sampled = Vec::new();
        resample(&expected, &mut sampled);
        let mut path = Vec::new();
        let copies = [right, left];
        let letters: [&[Point]; 5] = [&[a], &copies, &[b], &copies, &[c]];
        let cost = letter_path(&letters, &sampled, &mut path, &mut Vec::new());
        assert_eq!(path, expected);
        assert_eq!(cost, Some(coverage(&path, &sampled)));
    }

    #[test]
    fn long_swipe_with_many_duplicate_keys() {
        let mut keys = keys();
        for ch in ['g', 'v'] {
            let key = *keys.iter().find(|key| key.letter == ch).unwrap();
            keys.push(SwipeKey {
                x: key.x + 400.0,
                ..key
            });
        }
        let word = "gv".repeat(20);
        let lexicon = SwipeLexicon::new([(word.clone(), 5.0)]);
        assert_eq!(ShapeDecoder.decode(&trace(&word), &keys, &lexicon), [word]);
    }

    #[test]
    fn without_words_falls_back_to_corners() {
        let empty = SwipeLexicon::default();
        assert_eq!(
            ShapeDecoder.decode(&trace("the"), &keys(), &empty),
            vec!["the".to_owned()]
        );
        // 起终点附近没有词：也退回拐点
        assert_eq!(
            ShapeDecoder.decode(&trace("qp"), &keys(), &english()),
            vec!["qp".to_owned()]
        );
    }

    #[test]
    fn nothing_to_decode() {
        assert!(ShapeDecoder.decode(&[], &keys(), &english()).is_empty());
        assert!(
            ShapeDecoder
                .decode(&trace("hi"), &[], &english())
                .is_empty()
        );
    }
}
