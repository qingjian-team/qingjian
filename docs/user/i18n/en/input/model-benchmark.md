---
title: Model benchmark methodology
order: 9
description: How the five local model tiers shown on the homepage and in the docs are measured — corpus selection, text cleaning, context simulation, keystroke latency, extra RAM, and statistical checks.
---

All five-tier numbers shown on the homepage and on [Sentences, abbreviation and correction](sentence.md#Choosing-between-Zhiyi-and-Hanzhang-Tongbian) come from Qingjian's unified offline benchmark pipeline. This page explains how those numbers are collected and verified so you can judge what they mean in practice.

## 1. Corpus principles

Testing an input method on text that already appears in training data or dictionaries inflates scores. Qingjian picks its benchmark set by three rules:

- **Recent text**: All 5,000 sentences come from public text published between late November and early December 2026, which makes it less likely that a model saw them in training. The exact date ranges of the models' training data are not on record, so some overlap cannot be ruled out.
- **No tuning on the benchmark**: The benchmark set is strictly read-only — never used for model training, dictionary edits, or weight tuning.
- **No cherry-picking**: After deterministic cleaning, sentences are sampled with a fixed random seed (`20261207`), keeping hard sentences intact.

> To respect community content rights, raw public posts and comments are not redistributed in the repository; this page documents the full cleaning, conversion, and measurement protocol.

## 2. How collected text becomes test cases

Raw online comments and Q&A posts contain URLs, emoji codes, mixed scripts, and noise that real Chinese typing does not produce. Every source item goes through four automated steps:

1. **Denoising & script filtering**: Strip URLs, `@` mentions, hashtag labels, bracketed emoji tags, repeated spam, and low-quality ads. Filter out strictly traditional-only characters (using Unicode `Unihan_Variants.txt`) as well as Japanese kana and Korean hangul so script mismatches never skew accuracy.
2. **Natural clause splitting**: Split on standard Chinese punctuation and line breaks, keeping complete Simplified Chinese sentences of **4 to 20 characters**.
3. **Preserving real preceding context**: When text precedes the target clause in the same post or comment, up to **64 characters** immediately before it are kept as **left context** before the cursor (70.8% of the 5,000 sentences carry real preceding context). A matching no-context variant is also generated to measure cold-start performance separately.
4. **Neutral pinyin conversion**: Convert every target sentence into standard Mandarin pinyin with a third-party converter plus objective grammar rules for common polyphonic characters (`了` / `地`), verifying that every syllable is valid. Xiaohe Shuangpin benchmarks use the exact same 5,000 sentences mapped to Xiaohe keystrokes.

## 3. Keeping all five tiers on equal footing

- **Same binary and dictionary**: Every tier runs with the exact same release-built CLI binary and dictionary build; the only variable is the active model tier.
- **Clean neutral config**: Personal learning and user history are disabled, and engine context resets between sentences so no model warms up on earlier items.
- **Pure local CPU inference**: No cloud APIs, no discrete GPU, and no NPU — matching real offline desktop usage.

## 4. Accuracy metrics & statistical checks

| Metric | Meaning |
|---|---|
| **Top-1** | Share of sentences ranked #1 — commits directly with a single `Space`. |
| **Top-3** | Share of sentences appearing in the first 3 candidates — selectable without paging via number keys or `;`/`'`. |
| **Character accuracy** | Average character-level match (`1 - edit_distance / length`) of the top candidate, measuring how little editing is needed when Top-1 misses. |

To verify that gaps between tiers are real rather than sampling noise:

- **Bootstrap 95% confidence intervals** (1,000 resamples): at 5,000 sentences, single-point uncertainty is roughly ±1.2%.
- **Paired McNemar tests**: on both Full Pinyin and Xiaohe Shuangpin, the top-1 differences between the built-in model and Tongbian, Tongbian and Feather, and Flash and Pumpkin are statistically significant (`p < 0.0001`). **Feather and Flash don't differ significantly** (0.5 points on Full Pinyin, `p = 0.22`), so treat them as the same level.

## 5. Keystroke latency & extra RAM (`ΔRSS`)

Running one cold forward pass per whole sentence hides incremental KV-cache / prefix-cache wins and misses real typing tail latency. Instead, Qingjian replays actual keystrokes:

1. **Length-stratified sample & warmup**: **300 sentences** (7,996 keystrokes) are drawn across sentence lengths from the 5,000-sentence set and replayed key by key as full-pinyin input (without extra left context) in a single serial process, preventing multi-process CPU contention from distorting tail latency. The first **10 sentences** warm up caches and are discarded; the remaining **290 sentences (7,729 real keystrokes)** are recorded.
2. **End-to-end latency per key**: Each keystroke measures the full wall-clock time from key input through parsing, lattice lookup, ranking, completion of asynchronous neural scoring, and candidate annotation — reporting **median (P50)** and **95th-percentile (P95)** latency alongside the **16.7 ms (60 Hz frame)** and **30 ms** perceptual reference lines.
3. **Model load time**: Recorded separately at startup, reflecting the brief pause when enabling or switching a model.
4. **Extra RAM (`ΔRSS`)**: Peak resident memory across the entire single-process typing run (`/usr/bin/time -l` maximum resident set size on macOS; Win32 `PeakWorkingSetSize` on Windows), **minus the built-in Hanzhang Zhangju baseline**, isolating only the additional memory consumed by turning on that model.

Reference hardware (pure CPU):

- **macOS**: Apple M5 Pro
- **Windows**: AMD Ryzen AI 9 H 465

## 6. Limitations & notes

- **Hardware variance**: Keystroke latency varies substantially across CPU generations, power modes, and background load. The macOS and Windows numbers serve as reference points for Apple Silicon and modern x86 laptops; if typing ever feels sluggish, switch to a lighter tier or lower Zhiyi's performance mode.
- **Why no per-domain breakdown yet**: While the 5,000 sentences span everyday chat, tech, Q&A, medical, legal, and finance topics, natural source volumes vary widely and several smaller buckets have too few samples for a reliable public breakdown. We therefore publish the statistically solid 5,000-sentence aggregate here and plan a larger, domain-balanced set in a future cycle.
- **Pinyin and Shuangpin only**: Pure shape-code schemes such as Wubi look up codes directly without neural sentence reranking and are excluded from this comparison.
- **Credits**: The three Zhiyi tiers (Feather / Flash / Pumpkin) are trained and licensed by our partner [Zhiyi IME](https://github.com/dd1000001000/zhiyi_ime); Hanzhang Zhangju and Hanzhang Tongbian are trained by Qingjian.
