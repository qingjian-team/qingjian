---
title: Auxiliary code
order: 7
description: "Adding a few letters after the pinyin to narrow the candidates to the word you want: turning it on, trigger mode, shuangpin direct auxiliary code, keys, importing code tables, and showing codes on candidates."
---

Paging through candidates to find a word is tedious. Auxiliary code lets you add a few letters after the pinyin to narrow the candidates straight down to the word you want. Supported on macOS and Windows.

## Turning it on

Turn on 启用 (Enable) under 设置 → 输入 → 辅码 (Settings → Input → Auxiliary code), and choose a code table under 辅码方案 (Auxiliary code scheme). The stroke table is bundled, so you don't need to find one yourself; if you've never chosen, stroke is used. The radical scheme is not in the installers yet (see Generating the bundled schemes below). Only one table is used at a time: mixing several would give the same letter different meanings and the filtering would be less clean.
If it's on but no code table is available, the trigger key does nothing and `;` keeps its usual behaviour.

## How to use it

Type pinyin as usual, then press the trigger key (`;` by default) to enter auxiliary code: the candidates don't change yet, and a `;` appears at the end of the pinyin line.
Then type the code; with each letter the candidates narrow immediately, leaving only words whose code starts with the letters you typed.

For example, with the bundled stroke table 大人's code is `hp` (大 starts with a horizontal, 人 with a left-falling stroke), so typing `daren`, then `;`, then `hp` leaves only 大人.

- The code only filters words; it doesn't change how pinyin is typed and doesn't affect sentences.
- Words not in the code table aren't shown while in auxiliary code.
- You don't need to type the full code: once the candidates are right, press Space or a number to commit.
- `Backspace` deletes the last letter of the code; once the code is empty you're still in auxiliary code with all candidates back, and one more press leaves it (with 码删空后留在辅码 (Stay in auxiliary code when empty) off, it leaves as soon as the code is empty). `Esc` clears the code at once.
- With Shift + 字母 (Shift + letter) set to 进组句 (Join the input), typing a capital letter in auxiliary code is the same as pressing `Esc` first: the code is cleared, you're back to pinyin, and the letter joins the pinyin as usual.
- Words picked in auxiliary code are remembered too, so next time they rank higher with plain pinyin.

## Trigger key

`;` by default; change it under 设置 → 输入 → 辅码 (Settings → Input → Auxiliary code) to any single visible character such as `/` or a backtick.

Microsoft, Sogou and Ziguang double pinyin use `;` for the final ing: when an initial is left on its own at the end of the pinyin, `;` acts as pinyin (`x;` gives xing); only otherwise is it the trigger key.

## Direct auxiliary code

Switch 设置 → 输入 → 辅码 → 辅码模式 (Settings → Input → Auxiliary code → Auxiliary code mode) to 直接辅码 (Direct) for Wanxiang-style direct auxiliary codes in shuangpin without a trigger key:

- **3rd key as a 1-letter auxiliary code**: right after a 2-key shuangpin syllable, the 3rd letter can act directly as a 1-letter auxiliary code for both single characters (`nir` → `ni[r]`) and whole-sentence segmentation/ranking (`nirhc` → `ni[r]'hao`).
- **4 keys + gather key locks a 2+2 character**: for a 2-letter auxiliary code, type 4 keys (2 shuangpin + 2 auxiliary) followed by the gather key (`/` by default, configurable in settings) to lock those 4 keys into a single character and keep typing the rest of the sentence (`nirf/hc` → `ni[rf]'hao`). Typing `/` after 1–3 letters does not trigger locking, so paths such as `src/main` or `a/b` stay untouched.
- **Full pinyin fallback**: direct mode applies only to shuangpin layouts; switching to full pinyin automatically falls back to trigger-key mode.
- **Preedit display**: with expanded pinyin display, direct auxiliary codes are shown in brackets after their syllable (`ni[r]'hao`, `ni[rf]'hao`, or `nǐ[r]'hǎo` with tones on); raw key display keeps the typed keys verbatim.

## Code tables

Two schemes, with their codes and what they are good for:

| Scheme | Single character | Word | Good for |
|---|---|---|---|
| **Stroke** (default, bundled) | first four strokes plus the last: horizontal `h`, vertical `s`, left-falling `p`, dot and right-falling `n`, turning `z` | the first stroke of each character; words of four or more use the first three characters and the last one | Best when homophones are indistinguishable |
| **Radical** (not bundled yet, see below) | the first letter of the radical's reading, the radical being the first piece in the decomposition (你 → 人 → `r`) | the first letter of each character's radical | When you remember the shape and want one letter to pin one character |

Words you've created and words in imported dictionaries get codes by the same rule as the chosen scheme. Stroke is used when you've never chosen.

Other code tables have to be obtained yourself and imported: 设置 → 输入 → 码表 → 导入码表 (Settings → Input → Code tables → Import code table) accepts Rime code table files (`.dict.yaml`) and Qingjian `.qj` files.
When the import finishes, it shows how many entries were read, had codes, had no codes and were skipped, and switches to the table you just imported; to switch back, choose it under 辅码方案 (Auxiliary code scheme). Imported tables are listed in the 码表 (Code tables) group and can be removed.

For how to write a code table file, and how to let a table that only covers single characters filter words too, see [Custom schemes and code tables](../advanced/custom-schemes.md#Auxiliary-code-tables).

## Showing codes on candidates

With 设置 → 输入 → 辅码 → 候选上显示码 (Settings → Input → Auxiliary code → Show codes on candidates) on, the code is shown in square brackets right after the candidate, for example `鹤[rbm] crane`.
You can see it without entering auxiliary code: while typing plain pinyin, each candidate carries its code so you can learn them as you go; in auxiliary code it shows the code that matches what you've typed.

## Generating the bundled schemes

Both are generated by `tools/dict-convert`: first a `character\tcode` table from the source data, then `pack codes` turns it into a `.qj` and writes `schemes/aux-<scheme>/` (`scheme.toml` + `table.qj`) under the **output directory**:

```bash
dict-convert stroke                      # stroke → codes/stroke.tsv
dict-convert radical                     # radical (4th column of the decomposition table) → codes/radical.tsv
dict-convert pack codes --scheme stroke   # → codes/stroke.qj and schemes/aux-stroke/
dict-convert pack codes --scheme radical  # → codes/radical.qj and schemes/aux-radical/
```

By default `pack codes` reads `codes/<scheme>.tsv` from the output directory and writes `codes/<scheme>.qj`; use `--stroke` and `--output` to point elsewhere.

**The installers do not ship these two schemes completely yet**: the packaging list `tools/release/dicts.lock` only contains the stroke table `codes/stroke.qj`; the radical table and the `schemes/aux-<scheme>/` directories are still missing.
So stroke is what works out of the box today; to use radical, generate it with the commands above and either put the whole `schemes/aux-radical/` folder into `custom/schemes/` of the [data folder](../advanced/data-files.md), or import `codes/radical.qj` through 导入码表 (Import code table) as described above.
