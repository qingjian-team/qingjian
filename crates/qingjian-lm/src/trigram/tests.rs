use std::path::PathBuf;

use super::TrigramModel;

/// 测试用的临时文件，用完删掉。
struct TempFile(PathBuf);

impl TempFile {
    fn new(name: &str, bytes: &[u8]) -> Self {
        let path = std::env::temp_dir().join(format!(
            "qingjian-trigram-{}-{name}.ngram",
            std::process::id()
        ));
        std::fs::write(&path, bytes).unwrap();
        Self(path)
    }

    fn path(&self) -> &std::path::Path {
        &self.0
    }
}

impl Drop for TempFile {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// 按 `.ngram` 格式拼一个小模型：词表（会按字节序排好）、一元 (log10 P, 回退)、二元 (前, 后, log10 P, 回退)、三元 (前前, 前, 后, log10 P)。
fn build(
    words: &[&str],
    unigrams: &[(f64, f64)],
    bigrams: &[(&str, &str, f64, f64)],
    trigrams: &[(&str, &str, &str, f64)],
    name: &str,
) -> TempFile {
    let mut sorted: Vec<(&str, (f64, f64))> = words
        .iter()
        .copied()
        .zip(unigrams.iter().copied())
        .collect();
    sorted.sort_by(|a, b| a.0.as_bytes().cmp(b.0.as_bytes()));
    let id = |w: &str| sorted.iter().position(|(t, _)| *t == w).unwrap() as u32;
    let q = |v: f64| (v * 2048.0).round() as i16;
    let mut bi: Vec<(u32, u32, i16, i16)> = bigrams
        .iter()
        .map(|&(v, w, p, b)| (id(v), id(w), q(p), q(b)))
        .collect();
    bi.sort();
    let bi_index = |v: u32, w: u32| {
        bi.iter()
            .position(|&(a, b, _, _)| (a, b) == (v, w))
            .unwrap() as u32
    };
    let mut tri: Vec<(u32, u32, i16)> = trigrams
        .iter()
        .map(|&(u, v, w, p)| (bi_index(id(u), id(v)), id(w), q(p)))
        .collect();
    tri.sort();

    let mut out: Vec<u8> = Vec::new();
    let align = |out: &mut Vec<u8>| out.resize(out.len().div_ceil(8) * 8, 0);
    out.extend_from_slice(b"ZYNGRAM1");
    for n in [sorted.len(), bi.len(), tri.len(), 0] {
        out.extend_from_slice(&(n as u32).to_le_bytes());
    }
    let n1 = sorted.len() as u32;
    let starts = |keys: &[u32], count: u32| -> Vec<u32> {
        (0..=count)
            .map(|k| keys.iter().filter(|&&key| key < k).count() as u32)
            .collect()
    };
    let mut offset = 0u32;
    let mut offsets = vec![0u32];
    for (w, _) in &sorted {
        offset += w.len() as u32;
        offsets.push(offset);
    }
    let sections: Vec<Vec<u8>> = vec![
        offsets.iter().flat_map(|v| v.to_le_bytes()).collect(),
        sorted
            .iter()
            .flat_map(|(w, _)| w.as_bytes().to_vec())
            .collect(),
        sorted
            .iter()
            .flat_map(|(_, (p, _))| q(*p).to_le_bytes())
            .collect(),
        sorted
            .iter()
            .flat_map(|(_, (_, b))| q(*b).to_le_bytes())
            .collect(),
        starts(&bi.iter().map(|b| b.0).collect::<Vec<_>>(), n1)
            .iter()
            .flat_map(|v| v.to_le_bytes())
            .collect(),
        bi.iter().flat_map(|b| b.1.to_le_bytes()).collect(),
        bi.iter().flat_map(|b| b.2.to_le_bytes()).collect(),
        bi.iter().flat_map(|b| b.3.to_le_bytes()).collect(),
        starts(
            &tri.iter().map(|t| t.0).collect::<Vec<_>>(),
            bi.len() as u32,
        )
        .iter()
        .flat_map(|v| v.to_le_bytes())
        .collect(),
        tri.iter().flat_map(|t| t.1.to_le_bytes()).collect(),
        tri.iter().flat_map(|t| t.2.to_le_bytes()).collect(),
    ];
    for section in sections {
        align(&mut out);
        out.extend_from_slice(&section);
    }
    TempFile::new(name, &out)
}

fn model(name: &str) -> (TempFile, TrigramModel) {
    let file = build(
        &["<unk>", "灾害", "在", "还", "这次", "是"],
        &[
            (-6.0, 0.0),
            (-4.0, -0.5),
            (-2.0, -0.3),
            (-2.5, -0.3),
            (-3.5, -0.2),
            (-1.8, -0.4),
        ],
        &[
            ("这次", "灾害", -1.0, -0.2),
            ("在", "还", -2.0, 0.0),
            ("灾害", "是", -0.8, 0.0),
        ],
        &[("这次", "灾害", "是", -0.3)],
        name,
    );
    let model = TrigramModel::open(file.path()).unwrap();
    (file, model)
}

fn successor_words(model: &TrigramModel, previous: &str, limit: usize) -> Vec<String> {
    model
        .successors_of(previous, limit)
        .into_iter()
        .map(|(word, _)| word)
        .collect()
}

#[test]
fn backs_off_from_trigram_to_bigram_to_unigram() {
    let (_file, model) = model("backoff");
    let id = |w| model.word(w).unwrap();
    let close = |a: f64, b: f64| (a - b).abs() < 1e-3;
    // 三元命中
    assert!(close(
        model.log10(Some(id("这次")), Some(id("灾害")), id("是")),
        -0.3
    ));
    // 二元命中、没有前前词
    assert!(close(model.log10(None, Some(id("这次")), id("灾害")), -1.0));
    // 二元没有：前词的回退权重 + 一元
    assert!(close(
        model.log10(None, Some(id("还")), id("是")),
        -0.3 + -1.8
    ));
    // (还, 是) 不成二元：三元历史不存在，不加回退权重直接退到 P(灾害 | 是) → 一元回退
    assert!(close(
        model.log10(Some(id("还")), Some(id("是")), id("灾害")),
        -0.4 + -4.0
    ));
    assert_eq!(model.word("没有这个词"), None);
}

#[test]
fn a_common_word_after_its_context_beats_two_loose_characters() {
    let (_file, model) = model("score");
    let scores = model.score_texts("这次", &["灾害", "在还"]);
    assert!(scores[0] > scores[1], "{scores:?}");
    // ln P：二元 (这次, 灾害) 是 log10 -1.0
    assert!((scores[0] + std::f64::consts::LN_10).abs() < 1e-3);
}

#[test]
fn rejects_files_that_are_not_ngrams() {
    let file = TempFile::new("bad", b"not an ngram file at all");
    assert!(TrigramModel::open(file.path()).is_err());
}

#[test]
fn as_a_language_model_uses_the_earlier_word_and_ignores_unknown_history() {
    use qingjian_core::sentence::LanguageModel;

    let (_file, model) = model("lattice");
    let ln = |log10: f64| log10 * std::f64::consts::LN_10;
    let close = |a: Option<f64>, b: f64| (a.unwrap() - b).abs() < 1e-3;
    assert!(close(
        model.log_prob_trigram(Some("这次"), Some("灾害"), "是"),
        ln(-0.3)
    ));
    assert!(close(model.log_prob(Some("灾害"), "是"), ln(-0.8)));
    // 前词不在词表：当没有前文，前前词也一并不用
    assert!(close(
        model.log_prob_trigram(Some("这次"), Some("没有这个词"), "是"),
        ln(-1.8)
    ));
    assert_eq!(model.log_prob(None, "没有这个词"), None);
}

#[test]
fn vocabulary_lists_every_word_with_its_unigram() {
    let (_file, model) = model("vocabulary");
    let words: Vec<(&str, f64)> = model.vocabulary().collect();
    assert_eq!(words.len(), 6);
    let (_, log10) = words.iter().find(|(text, _)| *text == "这次").unwrap();
    assert!((log10 + 3.5).abs() < 1e-3, "{log10}");
}

#[test]
fn sentence_start_transitions_and_successors_work_when_bos_exists() {
    use qingjian_core::sentence::LanguageModel;

    let file = build(
        &["<unk>", "<s>", "</s>", "我", "想", "去", "的"],
        &[
            (-6.0, 0.0),
            (-16.0, -0.2),
            (-1.0, 0.0),
            (-2.0, -0.3),
            (-2.5, -0.3),
            (-3.0, -0.2),
            (-1.2, -0.1),
        ],
        &[
            ("<s>", "我", -0.6, -0.1),
            ("<s>", "的", -3.5, 0.0),
            ("我", "想", -0.9, -0.1),
            ("我", "去", -1.4, 0.0),
            ("我", "</s>", -0.2, 0.0),
        ],
        &[("<s>", "我", "想", -0.4)],
        "bos",
    );
    let model = TrigramModel::open(file.path()).unwrap();
    let ln = |log10: f64| log10 * std::f64::consts::LN_10;
    let close = |a: Option<f64>, b: f64| (a.unwrap() - b).abs() < 1e-3;
    let blend = |a: f64, b: f64| (0.5 * 10.0_f64.powf(a) + 0.5 * 10.0_f64.powf(b)).log10();

    // 句首二元与句首三元按 0.5 与无 <s> 平滑概率线性插值，兼顾句首偏好与非句首词下界
    let p_wo = blend(-0.6, -2.0);
    let p_xiang = blend(-0.4, -0.9);
    let p_de = blend(-3.5, -1.2);
    assert!(close(model.log_prob(None, "我"), ln(p_wo)));
    assert!(close(model.log_prob_trigram(None, None, "我"), ln(p_wo)));
    assert!(close(
        model.log_prob_trigram(None, Some("我"), "想"),
        ln(p_xiang)
    ));
    // 非句首词「去」（无 <s> 二元）不会因 bow(<s>) 暴跌到一元概率远下方
    assert!(model.log_prob(None, "去").unwrap() > ln(-3.4));
    // 无上文整句打分也走同一句首插值
    let scores = model.score_texts("", &["我想", "的"]);
    assert!((scores[0] - ln(p_wo + p_xiang)).abs() < 1e-3, "{scores:?}");
    assert!((scores[1] - ln(p_de)).abs() < 1e-3, "{scores:?}");

    // 后继联想按二元概率降序并过滤 </s> / <unk> 等控制记号
    assert_eq!(successor_words(&model, "我", 5), ["想", "去"]);
    assert_eq!(successor_words(&model, "我", 1), ["想"]);
    assert!(model.successors("我", 0).is_empty());
    assert!(model.successors("不存在", 5).is_empty());
}

#[test]
fn qjm_round_trip_preserves_metadata_and_scores() {
    use qingjian_core::sentence::LanguageModel;
    use qingjian_format::Metadata;

    let raw = build(
        &["<unk>", "<s>", "我", "想", "去"],
        &[
            (-6.0, 0.0),
            (-16.0, -0.2),
            (-2.0, -0.3),
            (-2.5, -0.3),
            (-3.0, -0.2),
        ],
        &[("<s>", "我", -0.6, -0.1), ("我", "想", -0.9, -0.1)],
        &[("<s>", "我", "想", -0.4)],
        "qjm-src",
    );
    let source = TrigramModel::open(raw.path()).unwrap();
    assert!(source.metadata().is_none());

    let packed_path = std::env::temp_dir().join(format!(
        "qingjian-trigram-{}-roundtrip.qjm",
        std::process::id()
    ));
    let metadata = Metadata {
        name: "青简·章句".to_owned(),
        license: "Apache-2.0".to_owned(),
        version: "2026-12-01".to_owned(),
        ..Metadata::default()
    };
    source.write_qjm(&packed_path, &metadata).unwrap();
    let packed = TrigramModel::open(&packed_path).unwrap();
    let _ = std::fs::remove_file(&packed_path);

    let got_meta = packed.metadata().expect("qjm should carry metadata");
    assert_eq!(got_meta.name, "青简·章句");
    assert_eq!(got_meta.license, "Apache-2.0");
    assert_eq!(got_meta.version, "2026-12-01");
    assert_eq!(
        got_meta.entries,
        (source.unigram_count() + source.bigram_count() + source.trigram_count()) as u64
    );
    assert_eq!(packed.bytes(), source.bytes());
    assert_eq!(packed.log_prob(None, "我"), source.log_prob(None, "我"));
    assert_eq!(
        packed.log_prob_trigram(None, Some("我"), "想"),
        source.log_prob_trigram(None, Some("我"), "想")
    );
    assert_eq!(packed.successors("我", 5), source.successors("我", 5));
    assert_eq!(
        packed.score_texts("", &["我想", "我去"]),
        source.score_texts("", &["我想", "我去"])
    );
}

#[test]
fn successors_merge_bigrams_and_compound_word_prefixes() {
    // 词表含复合词「谢谢你」「谢谢您」，二元表含「谢谢 大家」：合并后高频复合词后缀「你」排最前，
    // 二元「大家」校准后与「您」正确穿插排序，且不重复。
    let file = build(
        &["<unk>", "大家", "谢谢", "谢谢你", "谢谢大家", "谢谢您"],
        &[
            (-6.0, 0.0),
            (-3.0, 0.0),
            (-4.2, -0.3),
            (-4.8, 0.0),
            (-6.8, 0.0),
            (-5.9, 0.0),
        ],
        &[("谢谢", "大家", -2.1, 0.0)],
        &[],
        "compound-successors",
    );
    let model = TrigramModel::open(file.path()).unwrap();
    assert_eq!(successor_words(&model, "谢谢", 5), ["你", "大家", "您"]);
    // 词表里不存在的前词也能凭前缀复合词补全
    assert_eq!(successor_words(&model, "谢", 2), ["谢", "谢你"]);
}

#[test]
fn cached_word_id_and_history_matches_log_prob_trigram_for_all_contexts() {
    use qingjian_core::sentence::LanguageModel;

    let file = build(
        &["<unk>", "<s>", "今天", "天气", "真好", "下雨"],
        &[
            (-6.0, 0.0),
            (-1.0, -0.2),
            (-2.5, -0.3),
            (-3.0, -0.4),
            (-3.5, 0.0),
            (-4.0, 0.0),
        ],
        &[
            ("<s>", "今天", -1.2, -0.25),
            ("今天", "天气", -1.5, -0.35),
            ("天气", "真好", -1.1, 0.0),
        ],
        &[
            ("<s>", "今天", "天气", -0.9),
            ("今天", "天气", "真好", -0.7),
        ],
        "id-cache-parity",
    );
    let model = TrigramModel::open(file.path()).unwrap();

    let vocab = [
        None,
        Some("今天"),
        Some("天气"),
        Some("真好"),
        Some("下雨"),
        Some("未知词"),
    ];
    let words = ["今天", "天气", "真好", "下雨", "未知词"];

    for earlier in vocab {
        for previous in vocab {
            if previous.is_none() && earlier.is_some() {
                continue;
            }
            let prev_id = previous.and_then(|p| model.lookup_word_id(p).unwrap());
            let earlier_id = earlier.and_then(|e| model.lookup_word_id(e).unwrap());
            let at_sentence_second = previous.is_some() && earlier.is_none();
            let history =
                prev_id.and_then(|pid| model.trigram_history(earlier_id, pid, at_sentence_second));
            for word in words {
                let expected = model.log_prob_trigram(earlier, previous, word);
                let wid = model.lookup_word_id(word).unwrap();
                let actual = model.log_prob_trigram_by_id(
                    previous.is_some(),
                    at_sentence_second,
                    prev_id,
                    history,
                    wid,
                );
                match (expected, actual) {
                    (Some(a), Some(b)) => assert!(
                        (a - b).abs() < 1e-12,
                        "mismatch for ({earlier:?}, {previous:?}, {word}): {a} vs {b}"
                    ),
                    (None, None) => {}
                    _ => panic!(
                        "presence mismatch for ({earlier:?}, {previous:?}, {word}): {expected:?} vs {actual:?}"
                    ),
                }
            }
        }
    }
}
