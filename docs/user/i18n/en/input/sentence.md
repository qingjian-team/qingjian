---
title: Sentences, abbreviations and correction
order: 1
description: "Typing whole sentences, abbreviated pinyin with initials only, correcting mistyped letters and remembering habitual typos, and the local sentence model that ranks sentences on your device."
---

## Sentences

There's no mode to switch: type a whole sentence and then commit it. The first candidate for `jintiantianqihenhao` is 今天天气很好.
When you reach the last character of a sentence, typing just its initial is enough to get the whole sentence early: the first candidate for `youdiandongx` is 有点东西, the same as for the full `youdiandongxi`.

When the top few candidates for a long sentence look alike, the characters in a candidate that differ from the first one are shown in another color (for `shixianyibianshuruzhongwenzhengju`, 政局 is marked in the second candidate 实现一边输入中文政局), so you can see the difference at a glance. Only when the first candidate has four or more characters and the two have the same length; shown on macOS, Windows and Android with the Qingjian renderer, in the theme's color, see [Custom themes](../advanced/custom-themes.md).

When you pick a stretch of pinyin in several steps, the words picked first stay in the input box and the whole stretch is committed together once it's done; see [Picked the wrong word](../getting-started/first-input.md#Picked-the-wrong-word).

### Fixing one word in a long sentence

When only one word in the middle of a long sentence is wrong, press `⌃ + V` on macOS or `Ctrl + V` on Windows: the first word of the top sentence is kept in the input box and the candidates now start from the next word (the rest of the sentence and other ways to write the next word).
Press again to keep the next word; when you reach the wrong one, pick the right form and the rest follows as usual. `Backspace` undoes the last kept word.
This combination is only taken while you are typing and passes through to the app otherwise; you can change or turn it off in 设置 → 快捷键 (Settings → Shortcuts).

You can also press `Ctrl + letter` (`⌃ + letter` on macOS) to jump the cursor directly before a syllable starting with that letter (press repeatedly to cycle), or use `Ctrl + ← / →` (`⌥ + ← / →` on macOS) to move by syllable and `Ctrl + Backspace` (`⌥ + Backspace` on macOS) to delete the syllable before the cursor.

### Units after a number

A unit or measure word typed right after a number ranks higher: `miao` after `3` gives 秒 (seconds) first, and 苗 when there is no number. Full-width digits and decimals (`3.5`) count too. Version numbers (`v1.3`) and names ending in a digit (`HTTP2`) don't, nor does a number separated from the pinyin by a space or a line break, or after you've moved the cursor.
Picking another character for the same pinyin at other times doesn't change this: even if you type 好 a lot, `hao` after `3` still gives 号 first.

## Abbreviated pinyin

Typing only each character's initial works too: `jttqhh` gives 今天天气很好.
Abbreviations of two or three letters are usually still treated as words (`sj` gives 时间); type a few more syllables when you want a sentence.

## Spelling correction

- **When the pinyin doesn't spell anything valid** (an extra letter, a missing letter, two keys swapped, one wrong letter): `nihooma` → 你好吗, `woxiagnqu` → 我想去, `mingtain` → 明天.
  The pinyin line marks the letters being changed with a strikethrough and keeps them in place; all candidates are based on the corrected pinyin.
  You don't have to finish the word when two neighbouring keys are swapped: `mignt` and `migntia` already give 明天, so just keep typing.
  When both kinds of correction make sense, a swap is preferred (`mignti` → 命题, rather than 面体 by changing one letter).
- **When every syllable is valid but the sentence makes no sense**: `meiganxi` still gives 没关系 (`gan` is read as `guan`). This kind of correction only affects sentences, not single-word candidates.

A correction is only made when the corrected sentence is clearly more natural than the original; valid abbreviations (`nhao`, `womend`) aren't "corrected" by mistake, and input that is entirely an English word (`hello`) isn't corrected either.

### When you don't want a correction

`Enter` still commits the letters exactly as typed. A letter string you've committed as typed once is never corrected again.

### Remembering habitual typos

Corrections you accept are remembered: if you habitually type `shuo` as `shou`, after a few times 我说 will naturally move up. Deleting with `Backspace` and picking something else also undoes that record.

There's no correction with double pinyin or Wubi: a wrong key in double pinyin changes a whole initial or final, and Wubi keys are radical codes, so neither is a case of misspelling one letter.

## Common misreadings

When you type a word by a common misreading, Qingjian still offers it and marks the correct pronunciation right after the misread character:

- `tengman` gives 藤蔓(wàn), `dafubianbian` gives 大腹便(pián)便(pián), and `yiqiuzhihao` or `yiqiuzhiluo` gives 一丘之貉(hé).
- Only the word itself is committed (藤蔓). The pronunciation in brackets is just a hint.
- These candidates come after common words that match what you typed: for `bisai`, 比赛 stays first, followed by 鼻塞(sè) and 闭塞(sè). Picking one doesn't teach Qingjian the misreading.
- It works with full pinyin, double pinyin, and the nine-key and 14-key keyboards on phones. To turn it off, use 常见错音容错 (Common misreading tolerance) under 设置 → 输入 → 纠错 (Settings → Input → Correction), or set `[general] misreading_correction = false`.

## Local sentence model

Qingjian bundles its own trigram language model, **Hanzhang Zhangju**, for whole-sentence typing out of the box — fastest, zero extra download, and no extra memory. For higher sentence and context accuracy, you can download an optional local neural model under the experimental features below: **Zhiyi** (Feather / Flash / Pumpkin) or **Hanzhang Tongbian**. All models run completely offline on your local CPU (no GPU or separate runtime required): no network, nothing sent anywhere. The Linux version also bundles Tongbian so you can turn on 本地整句模型 (Local sentence model) under 设置 → 候选 (Settings → Candidates) directly, or download Zhiyi and update Tongbian under 设置 → 实验功能 (Settings → Experimental features).

- While typing or right after a brief pause, the sentence candidate is updated with the model's choice; while the model is still computing, the bundled dictionary sentence is shown immediately without blocking keystrokes.
- For long input (from about six characters), the sentence Tongbian generates is ranked alongside dictionary sentences. For short input, when the last syllable isn't finished yet, or when a typo was corrected, the dictionary's sentence comes first and Tongbian's follows. It also fills in a sentence when you mix Chinese and English or the dictionary can't build a full one.
- Zhiyi also reranks words that cover the entire input. A common word can rank first even before you finish typing the last syllable. For example, `niha` can give 你好 as the first candidate. When you type `shengpi`, Zhiyi can use the preceding text to choose between 生僻 and 生坯, both pronounced `sheng pi`. You can still select 生平, pronounced `sheng ping`, from the candidate list.
- Once you've picked a word or short sentence of three or more characters (including alternate or generated sentences) for the same pinyin, it comes first next time (for example, pick 左上角 for `zuoshangjiao` or 未侵权 for `weiqinquan` once and 做上叫 / 为侵权 no longer comes first). Two-character dictionary words also come ahead of local sentence paths once picked at least twice under the same pinyin, while contextual choice reranking can still adjust them based on the text before the cursor.
- Once you've paged further or moved the highlight with the arrow keys, the model's result no longer replaces the page you're looking at.
- Right after the input method starts, the model is still loading and sentences come from the bundled dictionary.
- Pure Wubi (excluding `z`-key temporary pinyin lookup) doesn't go through pinyin sentence reranking, so Wubi users don't need to download a local neural model.
- Both Zhiyi and Hanzhang Tongbian read the characters before the cursor. When an app doesn't share its text (some terminals and Electron apps), they use what you just typed in that text box instead: switching apps or text boxes starts over, and text older than a minute without typing no longer counts. That time is `context_memory_seconds` in the `[model]` section of the configuration file; 0 means always count it.

To stop using it, turn the model off under 设置 → 实验功能 (Settings → Experimental features), or turn off 本地整句模型 (Local sentence model) under 设置 → 候选 (Settings → Candidates); ranking goes back to the bundled Hanzhang Zhangju model. This doesn't affect AI services.
To use your own model, see [Data files and logs](../advanced/data-files.md#Using-your-own-local-sentence-model).

### Experimental features

On macOS, Windows and Linux, 设置 → 实验功能 (Settings → Experimental features) offers four downloadable local models across two distinct architectures, all running on the same native CPU inference engine:

- **Zhiyi (Feather / Flash / Pumpkin) · Contextual reranking**: trained and licensed by the author of [Zhiyi IME](https://github.com/dd1000001000/zhiyi_ime). Working on top of dictionary sentence candidates, it reads the preceding text to pick the best sentence — delivering the **highest everyday top-1 accuracy**, especially with context:
  - **Zhiyi Feather** (recommended, ~37 MB download): compact and fast, with everyday accuracy close to Flash; a good fit for most machines.
  - **Zhiyi Flash** (~167 MB download): balanced speed and accuracy for 16 GB+ machines.
  - **Zhiyi Pumpkin** (~194 MB download): highest top-1 sentence accuracy with long context for well-spec'd machines.
  - While Zhiyi is on you can also pick a performance mode: 省电 (Power saver), 均衡 (Balanced) or 准确 (Accurate) — on macOS, 自动 (Auto) switches automatically between Accurate on AC power, Balanced on battery, and Power saver in Low Power Mode.
- **Hanzhang Tongbian (~40 MB download) · P2C direct generation**: trained by Qingjian as an end-to-end pinyin-to-Chinese (P2C) model. Its key difference from Zhiyi is that it **does not rely on dictionary word segmentation** — it generates whole sentences directly from pinyin and preceding context, then ranks them jointly with dictionary paths. This makes it particularly strong when dictionary segmentation breaks down (**out-of-vocabulary terms, mixed Chinese–English clauses, and typos**), using about 50–90 MB of extra RAM.

#### Choosing between Zhiyi and Hanzhang Tongbian

In short: **pick Zhiyi for the highest everyday top-1 accuracy (Feather / Flash / Pumpkin by hardware); pick Hanzhang Tongbian for lexicon-free P2C generation (new words, mixed CN/EN).**

Measured on a 5,000-sentence multi-domain benchmark of recent text (with context) and 300-sentence keystroke latency test (pure local CPU; Apple M5 Pro on macOS, AMD Ryzen AI 9 H 465 on Windows):

| Tier | Approach | Download / Disk | Extra RAM (ΔRSS) | Full Pinyin (Top-1 / Top-3) | Xiaohe Shuangpin (Top-1 / Top-3) | Median Latency / Key (Mac / Win) | Best for |
|---|---|---:|---:|---:|---:|---:|---|
| Built-in Hanzhang Zhangju | Bundled trigram | Bundled | +0 MB | 58.0% / 67.4% | 58.5% / 68.5% | **0.7 ms / 2.9 ms** | Lowest resource usage, older hardware, or pure Wubi |
| Hanzhang Tongbian | P2C generation | ~40 / 44 MB | +51–88 MB | 64.4% / 76.0% | 64.9% / 76.2% | 7.2 ms / 24.0 ms | Lexicon-free generation: new words, mixed CN/EN |
| Zhiyi Feather (recommended) | Context rerank + decoder | ~37 / 42 MB | +76–77 MB | 69.6% / 78.8% | 70.2% / 79.5% | 4.3 ms / 13.8 ms | Compact, the fastest of the models, accuracy close to Flash; fits most machines |
| Zhiyi Flash | Context rerank | ~167 / 209 MB | +165–255 MB | 70.2% / 79.6% | 70.8% / 80.2% | 7.2 ms / 20.3 ms | 16 GB+ machines, slightly higher top-3 than Feather |
| Zhiyi Pumpkin | Context rerank | ~194 / 238 MB | +210–282 MB | **72.2% / 81.0%** | **72.8% / 81.7%** | 11.2 ms / 29.9 ms | Maximum top-1 direct-commit accuracy |

> Note: "Top-1" commits directly with `Space`; "Top-3" appears within the first 3 candidates without paging (selectable with number keys or `;`/`'`). For full corpus cleaning, keystroke latency, and statistical verification details, see [Model benchmark methodology](model-benchmark.md).

Click 下载 (Download) to see a progress bar; you can cancel. Once downloaded, the model is turned on. Only one model is used at a time: turning one on turns the others off, and with all off ranking uses the bundled Hanzhang Zhangju model. Models are fetched from both Gitee and GitHub, from whichever answers first, switching if one drops, and every part is checked against its checksum. When a newer version is available the button switches to 更新 (Update) and updates in place without restarting. Linux also bundles a copy of Hanzhang Tongbian for out-of-the-box use; downloading or updating a model from Experimental features takes precedence over the bundled copy.
