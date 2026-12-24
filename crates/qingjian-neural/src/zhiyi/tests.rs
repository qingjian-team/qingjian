//! 对拍模型包附带的测试向量（fp32 ONNX 的输出）。要设 `QINGJIAN_ZHIYI_DIR` 指向解压的模型目录，没设就跳过。

use std::collections::HashMap;
use std::path::PathBuf;

use candle_core::{Device, Tensor};

use super::ChoiceScorer;

#[test]
fn matches_the_reference_vectors() {
    let Some(dir) = std::env::var_os("QINGJIAN_ZHIYI_DIR").map(PathBuf::from) else {
        eprintln!("没设 QINGJIAN_ZHIYI_DIR，跳过");
        return;
    };
    let scorer = ChoiceScorer::load(&dir).unwrap();
    let has_q4 = std::fs::read_to_string(dir.join("config.json"))
        .map(|s| s.contains("q4_0"))
        .unwrap_or(false);
    let score_tol = if has_q4 { 0.8 } else { 0.6 };
    let compose_tol = if has_q4 { 2.0 } else { 1.0 };
    let compose_differ = if has_q4 { 2 } else { 1 };
    let vectors: HashMap<String, Tensor> =
        candle_core::safetensors::load(dir.join("test_vectors.safetensors"), &Device::Cpu).unwrap();
    let ints = |name: String| -> Vec<u32> {
        vectors[&name]
            .to_vec1::<i64>()
            .unwrap()
            .into_iter()
            .map(|v| v as u32)
            .collect()
    };
    let best = |v: &[f32]| {
        v.iter()
            .enumerate()
            .max_by(|a, b| a.1.total_cmp(b.1))
            .map(|(i, _)| i)
    };
    let mut checked = 0;
    for case in (0..).take_while(|case| vectors.contains_key(&format!("{case}.input_ids"))) {
        let (ids, units, markers) = (
            ints(format!("{case}.input_ids")),
            ints(format!("{case}.unit_ids")),
            ints(format!("{case}.marker_pos")),
        );
        if let Some(expected) = vectors.get(&format!("{case}.logits")) {
            let expected: Vec<f32> = expected.to_vec1().unwrap();
            let got = scorer.score_ids(&ids, &units, &markers).unwrap();
            eprintln!("case {case}: expected {expected:?} got {got:?}");
            assert_eq!(best(&expected), best(&got), "case {case}");
            for (e, g) in expected.iter().zip(&got) {
                assert!(
                    (e - g).abs() < score_tol,
                    "case {case}: {expected:?} vs {got:?}"
                );
            }
            checked += 1;
        }
        // 整句：按行 int8（及部分模型 Q4_0 嵌入）与 fp32 每个槽位的最佳字允许偏一个，分差在 1.5 内
        if let Some(expected) = vectors.get(&format!("{case}.char_logits")) {
            let expected: Vec<Vec<f32>> = expected.squeeze(0).unwrap().to_vec2().unwrap();
            let got = scorer
                .char_logits_ids(&ids, &units, &markers)
                .unwrap()
                .expect("model has a composition readout");
            assert_eq!(expected.len(), got.len(), "case {case}");
            let differ = expected
                .iter()
                .zip(&got)
                .filter(|(e, g)| best(e) != best(g))
                .count();
            let gap = expected
                .iter()
                .flatten()
                .zip(got.iter().flatten())
                .map(|(e, g)| (e - g).abs())
                .fold(0f32, f32::max);
            eprintln!("case {case}: {differ} slots differ, max gap {gap}");
            assert!(
                differ <= compose_differ && gap < compose_tol,
                "case {case}: differ={differ} gap={gap}"
            );
            checked += 1;
        }
    }
    assert!(checked > 0, "no test vectors");
}

/// ONNX 版与 candle 版对拍：同样的输入首选一致、分差不大。要设 `QINGJIAN_ZHIYI_DIR`（safetensors 版）、
/// `QINGJIAN_ZHIYI_ONNX_DIR`（ONNX 版）与 `QINGJIAN_ONNXRUNTIME`（运行库路径），缺一个就跳过。
#[cfg(feature = "zhiyi-onnx")]
#[test]
fn onnx_agrees_with_candle() {
    let var = |name| std::env::var_os(name).map(PathBuf::from);
    let (Some(dir), Some(onnx_dir), Some(runtime)) = (
        var("QINGJIAN_ZHIYI_DIR"),
        var("QINGJIAN_ZHIYI_ONNX_DIR"),
        var("QINGJIAN_ONNXRUNTIME"),
    ) else {
        eprintln!("没设知意的两个模型目录与运行库，跳过");
        return;
    };
    let candle = ChoiceScorer::load(&dir).unwrap();
    let onnx = ChoiceScorer::load_onnx(&onnx_dir, &runtime, 2).unwrap();
    let cases: [(&str, &str, &[&str], &[&str]); 4] = [
        (
            "今天天气",
            "henhao",
            &["hen", "hao"],
            &["很好", "很号", "恨好"],
        ),
        ("", "shi", &["shi"], &["是", "时", "事", "十", "使"]),
        (
            "我们一起去",
            "chifan",
            &["chi", "fan"],
            &["吃饭", "迟饭", "池帆"],
        ),
        ("He said", "hello", &[], &["hello", "help", "held"]),
    ];
    for (context, keys, syllables, candidates) in cases {
        let syllables: Vec<String> = syllables.iter().map(|s| (*s).to_owned()).collect();
        let typed = |scorer: &ChoiceScorer| {
            scorer
                .align(keys, &syllables)
                .unwrap_or_else(|| scorer.letter_units(keys))
        };
        let a = candle.score(context, &typed(&candle), candidates).unwrap();
        let b = onnx.score(context, &typed(&onnx), candidates).unwrap();
        eprintln!("{keys}: candle {a:?} onnx {b:?}");
        let best = |v: &[f32]| {
            v.iter()
                .enumerate()
                .max_by(|x, y| x.1.total_cmp(y.1))
                .map(|(i, _)| i)
        };
        assert_eq!(best(&a), best(&b), "{keys}");
        assert!((a[0] - b[0]).abs() < 1.0, "{keys}: {a:?} vs {b:?}");
    }
}

/// 自己的分词与 `tokenizers` 逐个 token 一致：几条边角输入，加上仓库 `docs/` 里每篇文档的每一行与全文
/// （中英混排、代码、换行）。要设 `QINGJIAN_ZHIYI_DIR` 或 `QINGJIAN_ZHIYI_ONNX_DIR`，都没设就跳过。
#[test]
fn tokenizes_like_the_reference_tokenizer() {
    let Some(dir) = std::env::var_os("QINGJIAN_ZHIYI_DIR")
        .or_else(|| std::env::var_os("QINGJIAN_ZHIYI_ONNX_DIR"))
        .map(PathBuf::from)
    else {
        eprintln!("没设知意的模型目录，跳过");
        return;
    };
    let path = dir.join("tokenizer.json");
    let ours = super::tokenizer::Tokenizer::load(&path).unwrap();
    let reference = tokenizers::Tokenizer::from_file(&path).unwrap();
    let mut texts: Vec<String> = [
        "",
        " ",
        "  两个空格",
        "今天天气很好",
        " 上海",
        "He said hello,  world!",
        "第一行\n第二行\n\n\n第三行\t制表",
        "<mask>前后 <mask>  <eos>x<pad>",
        "▁▁已有的▁",
        "emoji 😀👍🏽 与生僻字 𠀀𪚥 和 \u{200b}零宽",
        r#"C:\Users\x\a.txt "引号" 'single'"#,
    ]
    .into_iter()
    .map(String::from)
    .collect();
    let docs = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs");
    let mut stack = vec![docs];
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(dir).unwrap().flatten() {
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
            } else if path.extension().is_some_and(|e| e == "md") {
                let text = std::fs::read_to_string(&path).unwrap();
                texts.extend(text.lines().map(String::from));
                texts.push(text);
            }
        }
    }
    let mut mismatches = 0;
    for text in &texts {
        let expected = reference.encode(text.as_str(), false).unwrap();
        let got = ours.encode(text);
        if got != expected.get_ids() {
            mismatches += 1;
            if mismatches <= 5 {
                eprintln!("{text:?}\n  ours {got:?}\n  ref  {:?}", expected.get_ids());
            }
        }
    }
    eprintln!("对拍 {} 条，不一致 {mismatches} 条", texts.len());
    assert_eq!(mismatches, 0);
}

/// 前缀 KV 缓存命中时与冷启动整序列前向结果数值一致（< 1e-4）。
#[test]
fn prefix_cache_matches_uncached() {
    let Some(dir) = std::env::var_os("QINGJIAN_ZHIYI_DIR").map(PathBuf::from) else {
        eprintln!("没设 QINGJIAN_ZHIYI_DIR，跳过");
        return;
    };
    let scorer = ChoiceScorer::load(&dir).unwrap();
    let ctx = "今天早上起床之后外面下起了大雨，我决定先在家泡一杯热茶再出门";
    let syls = [("wo", true), ("men", true), ("chi", true), ("fan", true)];
    let syl_strings: Vec<String> = syls.iter().map(|(s, _)| (*s).to_owned()).collect();
    let typed = scorer.align("womenchifan", &syl_strings).unwrap();
    let cands = ["我们吃饭", "我们迟饭", "我们池帆", "卧们吃饭"];

    // 首次冷启动填充缓存，第二次命中缓存；整句与打分互相验证
    let compose_cold = scorer.compose(ctx, &syls).unwrap();
    let compose_hit = scorer.compose(ctx, &syls).unwrap();
    match (compose_cold, compose_hit) {
        (Some(a), Some(b)) => {
            assert_eq!(a.len(), b.len());
            for (slot_a, slot_b) in a.iter().zip(&b) {
                assert_eq!(slot_a.len(), slot_b.len());
                for (sa, sb) in slot_a.iter().zip(slot_b) {
                    assert!(
                        sa == sb || (sa - sb).abs() < 1e-4,
                        "compose cache diff: {sa} vs {sb}"
                    );
                }
            }
        }
        (None, None) => {}
        _ => panic!("compose availability mismatch"),
    }

    // 用两个不同前缀挤出缓存，确保下一次 score 为冷启动，再立刻命中一次对比
    let _ = scorer.score("挤出缓存前缀一", &typed, &cands).unwrap();
    let _ = scorer.score("挤出缓存前缀二", &typed, &cands).unwrap();
    let score_cold = scorer.score(ctx, &typed, &cands).unwrap();
    let score_hit = scorer.score(ctx, &typed, &cands).unwrap();
    assert_eq!(score_cold.len(), score_hit.len());
    for (a, b) in score_cold.iter().zip(&score_hit) {
        assert!((a - b).abs() < 1e-4, "score cache diff: {a} vs {b}");
    }

    if scorer.has_sentence_decoder() {
        let _ = scorer
            .compose_sentences("挤出整句前缀缓存", &syls, 5, 4)
            .unwrap();
        let dec_cold = scorer.compose_sentences(ctx, &syls, 5, 4).unwrap();
        let dec_hit = scorer.compose_sentences(ctx, &syls, 5, 4).unwrap();
        assert_eq!(dec_cold.len(), dec_hit.len());
        for ((ta, sa), (tb, sb)) in dec_cold.iter().zip(&dec_hit) {
            assert_eq!(ta, tb, "compose prefix cache text mismatch");
            assert!(
                (sa - sb).abs() < 1e-4,
                "compose prefix cache score diff: {sa} vs {sb}"
            );
        }
    }
}

#[test]
#[ignore]
fn profile_zhiyi_latency() {
    let dir =
        PathBuf::from(std::env::var_os("QINGJIAN_ZHIYI_DIR").expect("set QINGJIAN_ZHIYI_DIR"));
    let t0 = std::time::Instant::now();
    let scorer = ChoiceScorer::load(&dir).unwrap();
    let load_ms = t0.elapsed().as_secs_f64() * 1000.0;
    let ctx = "今天早上起床之后外面下起了大雨，我决定先在家泡一杯热茶，然后把昨天还没写完的报告整理一下再出门";
    let syllables: Vec<(&str, bool)> = [
        "wo", "men", "zhong", "wu", "yi", "qi", "qu", "gong", "yuan", "san", "bu",
    ]
    .into_iter()
    .map(|s| (s, true))
    .collect();
    let syl_strings: Vec<String> = syllables.iter().map(|(s, _)| (*s).to_owned()).collect();
    let typed = scorer
        .align("womenzhongwuyiqiqugongyuansanbu", &syl_strings)
        .unwrap();
    let cands = [
        "我们中午一起去公园散步",
        "我们中午一起去公园散布",
        "我们中文一起去公园散步",
        "我们种物一起去公园散步",
        "我们中武一起去公园散步",
        "我们中务一起去公园散步",
        "我们忠武一起去公园散步",
        "我们中五一起去公园散步",
        "我们重午一起去公园散步",
    ];
    // Warmup
    let _ = scorer.compose(ctx, &syllables).unwrap();
    let _ = scorer.score(ctx, &typed, &cands).unwrap();

    // Measure tokenization alone
    let iters = 30;
    let t = std::time::Instant::now();
    for _ in 0..iters {
        let _ = scorer.sequence(ctx, &typed, &cands).unwrap();
    }
    let tok_ms = t.elapsed().as_secs_f64() * 1000.0 / iters as f64;

    // Measure score (cached prefix vs cold prefix)
    let t = std::time::Instant::now();
    for _ in 0..iters {
        let _ = scorer.score(ctx, &typed, &cands).unwrap();
    }
    let score_hit_ms = t.elapsed().as_secs_f64() * 1000.0 / iters as f64;

    let t = std::time::Instant::now();
    for i in 0..iters {
        let c2 = format!("{ctx}第{i}句");
        let _ = scorer.score(&c2, &typed, &cands).unwrap();
    }
    let score_miss_ms = t.elapsed().as_secs_f64() * 1000.0 / iters as f64;

    // Measure compose (cached prefix vs cold prefix)
    let t = std::time::Instant::now();
    for _ in 0..iters {
        let _ = scorer.compose(ctx, &syllables).unwrap();
    }
    let compose_hit_ms = t.elapsed().as_secs_f64() * 1000.0 / iters as f64;

    let t = std::time::Instant::now();
    for i in 0..iters {
        let c2 = format!("{ctx}第{i}句");
        let _ = scorer.compose(&c2, &syllables).unwrap();
    }
    let compose_miss_ms = t.elapsed().as_secs_f64() * 1000.0 / iters as f64;

    let seq = scorer.sequence(ctx, &typed, &cands).unwrap();
    let dec_line = if scorer.has_sentence_decoder() {
        let t = std::time::Instant::now();
        let mut top = Vec::new();
        for _ in 0..iters {
            top = scorer.compose_sentences(ctx, &syllables, 4, 4).unwrap();
        }
        let ms = t.elapsed().as_secs_f64() * 1000.0 / iters as f64;
        format!(" | sentences: hit={ms:.2}ms top={:?}", top.first())
    } else {
        String::new()
    };
    eprintln!(
        "dir={} seq_len={} load={load_ms:.1}ms tok={tok_ms:.3}ms | score: miss={score_miss_ms:.2}ms hit={score_hit_ms:.2}ms | compose: miss={compose_miss_ms:.2}ms hit={compose_hit_ms:.2}ms{dec_line}",
        dir.file_name().unwrap().to_string_lossy(),
        seq.ids.len(),
    );
}

/// 测试向量里的简体整句（`comp0` 起，参考实现 fp32 算的）首选一致。
#[test]
fn sentence_decoder_matches_reference_vectors() {
    let Some(dir) = std::env::var_os("QINGJIAN_ZHIYI_DIR").map(PathBuf::from) else {
        eprintln!("没设 QINGJIAN_ZHIYI_DIR，跳过");
        return;
    };
    let scorer = ChoiceScorer::load(&dir).unwrap();
    if !scorer.has_sentence_decoder() {
        eprintln!("模型不带整句解码器，跳过");
        return;
    }
    let vectors: HashMap<String, Tensor> =
        candle_core::safetensors::load(dir.join("test_vectors.safetensors"), &Device::Cpu).unwrap();
    let ints = |name: &str| -> Vec<u32> {
        let values = vectors[name].to_vec1::<i64>().unwrap();
        values.into_iter().map(|v| v as u32).collect()
    };
    // 后面的 comp3、comp4 是繁体
    for case in 0..3 {
        let expected = vectors[&format!("comp{case}.text")]
            .to_vec1::<u8>()
            .unwrap();
        let expected = String::from_utf8(expected).unwrap();
        let got = scorer
            .compose_sentences_ids(
                &ints(&format!("comp{case}.input_ids")),
                &ints(&format!("comp{case}.unit_ids")),
                5,
                8,
            )
            .unwrap();
        assert_eq!(
            got.first().map(|(text, _)| text.as_str()),
            expected.lines().next(),
            "comp{case}: {got:?}"
        );
    }
}
