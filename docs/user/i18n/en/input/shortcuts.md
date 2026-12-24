---
title: Dates, calculations and special characters
order: 4
description: "Typing dates, times and weekdays with rq / sj / xq; calculating, writing Chinese numerals and amounts, Chinese dates, timestamps and UUIDs with a v prefix; finding characters by their components or typing them by code point with a u prefix."
---

## Dates, times and weekdays

| Input | Result |
|---|---|
| `rq` / `sj` / `xq` | Today's date, current time and weekday. When typed on their own, the full set appears before ordinary pinyin candidates. |
| `jq` / `jr` | Upcoming solar terms or common festivals, including today, in date order (1901–2099). |
| `riqi` / `shijian` / `xingqi` | When 日期 (date), 时间 (time) or 星期 (weekday) appears, the first three forms follow that candidate. The rest go to the end of the list. |

With double pinyin and Zhuyin these shortcuts are common syllables, so they don't bring up dates; typing 日期, 时间 or 星期 still does.
If you don't want them in full pinyin or Wubi, turn off 日历快捷缩写 (Calendar shortcuts) in 设置 → 快捷键 (Settings → Shortcuts). Dates typed with `v`, and the forms that follow 日期, 时间 and 星期, are not affected.

Use `sji` for 世纪 (century). `vnow` and its day offsets use the same date formats as `rq`. Common formats come first.

| Input | First three | The rest (examples) |
|---|---|---|
| `rq` | `2026年11月9日`, `2026-11-09`, `11月9日` | `2026/11/09`, `2026.11.09`, `20261109`, `26-11-09`, `09/11/2026` (European), `11/09/2026` (US), `2026-W45-1`, `二〇二六年十一月九日` |
| `sj` | `19:06`, `19:06:23`, `19点06分` | with milliseconds, with the date, 12-hour (`下午7:06`, `7:06 PM`), bare digits (`190623`, `20261109190623`), filename-friendly (`20261109_190623`) |
| `xq` | `星期一`, `周一`, `礼拜一` | — |

## Calculations, Chinese numerals and dates

Start with `v`:

| Input | Result |
|---|---|
| `v1+2` | Calculation: gives `3` and `1+2=3`; supports `+ - * / ^`, parentheses and decimals |
| `v123` | Chinese numerals: 一百二十三 and 壹佰贰拾叁; amounts: 一百二十三元整 and 壹佰贰拾叁元整 |
| `v123.5` | Decimal reading: 一百二十三点五 and 壹佰贰拾叁点伍; amounts: 一百二十三元五角 and 壹佰贰拾叁元伍角 (up to two decimal places, i.e. fen) |
| `v1998-3-8` | Chinese date: 一九九八年三月八日; plus 1998年3月8日 and 1998-03-08. The separator can be `-`, `/` or `.` |
| `vnow` | Today's date, in the same formats as `rq` |
| `vnow+4` / `vnow-4` | Four days from now / four days ago. `vnow;4` works too (semicolon or colon; without a sign it counts forward) |
| `v1234.9.9-7` / `v1234.9.9+30` | Seven days before / thirty days after a given date. Only complete dates, and the offset sign must differ from the date separator |

- A date is recognized as **a four-digit year + month + day**; if the year isn't four digits (`v98-3-8`) or the month and day aren't valid (`v1998-2-30`), it's treated as a calculation. A bare year and a year-month also need four digits (`v123` stays a calculation), while a full three-part date drops to three (`v755.4.1`). A date also gets lunar-calendar and reign-title forms, see “Lunar calendar and reign titles” below.
- `-` and `/` can be either date separators or minus: `v1998-3-8` gives both the date forms and the calculation result, date first. Forms that can't be read (`v1-2-3`) are treated as a calculation.
- After a `v`, digits and operators all go into the expression and are no longer used to pick or page; to pick the second item, use `↑` / `↓` and `Space`. `Enter` outputs what you typed as is.
- English words starting with `v` (`very`) aren't affected and still get English candidates.

### Lunar calendar and reign titles

A date after `v` also gets lunar-calendar and reign-title forms at the precision you typed, after the first three Gregorian forms:

| Input | Reign form | Lunar form |
|---|---|---|
| `v1632` (year) | 崇祯五年, 天聪六年 | 农历一六三二年 |
| `v1910.2` (month) | 宣统元年腊月, 宣统二年正月 | 农历一九一〇年正月 |
| `v1910.2.20` (day) | 宣统二年, 宣统二年正月十一 | 农历一九一〇年正月十一 |

- A Gregorian month can span two or three lunar months; all of them are listed, each counted in its own lunar year.
- Reign changes follow the lunar month: 1 May 1644 is still lunar March and belongs to Chongzhen 17; Shunzhi 1 starts in lunar April.
- When several reigns share a day, those of the main Central Plains dynasties come first (`v755.4.1` gives Tianbao 14 before Daxing of Balhae); coexisting regimes and rebel reigns follow.
- The reign table ships with the input method and runs from Jianyuan of the Western Han to Xuantong of the Qing. It is compiled from the Chinese Wikipedia list of Chinese era names and published under CC BY-SA 4.0, see [qingjian-dicts](https://github.com/qingjian-team/qingjian-dicts/tree/main/official/reigns/reigns).

## Timestamps

`vts` gives four candidates: Unix seconds, UTC in RFC 3339 (`2026-09-03T11:06:23Z`), Unix milliseconds and ISO 8601 with your time zone (`2026-09-03T19:06:23+08:00`). Number keys select candidates as usual; the values are taken when you type `vts` and don't change before you pick one.

Put a moment after the semicolon to compute that moment instead: `vts;2024-03-04` is local midnight that day, `vts;2024-03-04.12:09:38` is that instant. The separators `.` `-` `/` `:` are all accepted and can be mixed; **the number of parts sets the precision**:

| Parts | Example | Meaning |
|---|---|---|
| 3 | `vts;2024.3.4` | date (local midnight) |
| 4 | `vts;2024.3.4.12` | down to the hour |
| 5 | `vts;2024.3.4.12.9` | down to the minute |
| 6 | `vts;2024.3.4.12.9.59` | down to the second |
| 7 | `vts;2024.3.4.12.9.59.383` | down to the millisecond |

Only digits and `.` `-` `/` `:` `;` can be typed into the argument; space commits the candidate, so split the parts with one of those symbols. Out-of-range values (`2024.2.30`, `12.9.60`) produce no candidates.

## Bit operations and sub-modes

`v<name>:<statement>`: a name, a colon (half- or full-width; semicolon works too), then the statement.

| Sub-mode | Example | Result |
|---|---|---|
| `vbit:` | `vbit:1<<3` | 64-bit signed; gives decimal, hex, binary and Chinese numerals |
| `vbitu:` | `vbitu:1<<3` | 64-bit unsigned |
| `vbit8:` `vbit16:` `vbit32:` `vbit64:` `vbit128:` | `vbit8:0xff` | A fixed width, read as two's complement (`vbit8:0xff` is -1) |
| with a `u` suffix | `vbit8u:0xff`, `vbit128u:not0` | unsigned |

Operators follow C++: `<<` `>>` `&` `|` `^` `~` `%` `+ - * /`, plus the spelled-out `shl` `shr` `and` `or` `xor` `not` (`1shl10`, `0xffand3`). Hex is `0x`, binary is `0b`.

There is no space key in the middle of an input, so operators go right against the numbers.

An unrecognized name (`vfoo:bar`) falls back to the ordinary calculation instead of raising an error.
## Base conversion and statistics

| Sub-mode | Example | Result |
|---|---|---|
| `vbase;` | `vbase;128;16` | Reads 128 as decimal, gives hex: `80`, `128(10) = 80(16)`, `0x80` |
| `vbase;` | `vbase;255;2` | Binary: `11111111`, `0b11111111` |
| `vstat;` | `vstat;1;2;3;4` | Statistics over a list of numbers |
| `vtrans;` | `vtrans;sort;3;1;2` | Transforms a list of numbers: `1 2 3` |

`vbase` takes the number first and the target base second, bases 2–36. An argument it can't read produces no candidates.

`vstat` gives **plain numbers**, in this order:

```
mean → median → mode → variance → sample variance → standard deviation → range → min and max → sum → count → sorted list
```

The mode (absent when every value appears only once) and the sample variance (absent with a single number)
**take no slot when missing** — later values shift up. So `vstat;1;2;3;4` yields `2.5`, `2.5`, `1.25`,
`1.666667`… where the third is the variance, not the mode.

**One unreadable argument kills the whole set** (`vstat;1;2;x` won't quietly compute over 1 and 2).

`vtrans` takes an operator first, then the numbers to work on. The result is again a list of numbers separated by plain spaces, with the operator's name shown next to the candidate.

| Operator (aliases) | What it does | Result for `3;1;2` |
|---|---|---|
| `sort` (`asc`) | Ascending | `1 2 3` |
| `desc` (`rsort`) | Descending | `3 2 1` |
| `reverse` (`rev`) | Reverses the original order without comparing | `2 1 3` |
| `minmax` (`norm` `mm`) | Min-max normalization to 0–1 | `1 0 0.5` |
| `z` (`std` `zscore`) | Standardization (z-score, population standard deviation) | |
| `log` (`ln`), `log10` (`lg`), `sqrt` | Natural log, base-10 log, square root | |
| `diff` (`d`) | First difference; one number shorter than the input | `-2 1` |
| `smooth` (`ma`) | Three-point moving average | `2 2 1.5` |
| `median` (`med`) | Median filter, window 3 | |
| `low` (`lowpass`) | Low-pass: exponential smoothing, α = 0.5 | |
| `high` (`highpass`) | High-pass: the value minus the low-pass | |
| `bin` (`bin5`) | Five equal-width bins; gives each number's bin, counting from 1 | |
| `uniq` | Removes duplicates, keeping first-seen order | |

- At both ends the moving average and the median filter have no room for three numbers, so they **use only the two that are in range**: the first value of `vtrans;smooth;3;1;2` is `2`, the mean of 3 and 1. The end values are therefore computed differently from the middle ones, and the median of two numbers is their mean.
- Logs and square roots give **no candidate at all** when a number is out of range (zero or negative for a log, negative for a square root), never NaN. A difference over a single number gives none either.
- Without an operator (`vtrans;2;3;4`) you get everything it can compute: ascending, normalization, z-score, difference, moving average, median filter and bins, plus whichever of the logs and square root apply.
- One unreadable argument gives no candidates, as with `vstat`.

Separate arguments with a semicolon (full-width works too). **Not a comma** — in Chinese mode a comma commits the candidate and never reaches the buffer.
## UUID

`vuuid` gives four candidates: a random UUID v4, a time-ordered v7, and the same v4 in uppercase and without hyphens. Number keys select candidates as usual.
With full pinyin you can also just type `uuid`; the UUIDs follow the English word uuid. Every new input gives a fresh set.

## Finding a character by its components

For a character you can't read, type `u` followed by the pinyin of each component: `umumu` gives 林, `uniuniuniu` gives 犇, `uyanshe` gives 话 and 谢. The character's reading is shown next to it (林 lín); number keys select it.

- Type the components left to right, top to bottom; radicals are read as the characters they come from: 讠 is yan, 氵 is shui, 扌 is shou.
- Candidates appear while you type; full matches come first, then by how common the character is.
- No AI services needed. With AI services on, the same pinyin is still sent as a question (see below).
- The splits come from the Chinese character decomposition dictionary of [Kaifangcidian](http://kaifangcidian.com/) (CC BY 3.0).

## Finding a character by stroke order

When you know how a character is written but not how it is read or split, type `u` followed by its strokes. Five keys stand for the five kinds of stroke:

| Key | Stroke |
|---|---|
| `h` | horizontal |
| `s` | vertical |
| `p` | left-falling |
| `n` | dot, right-falling |
| `z` | turning (fold) |

Stroke order follows the Chinese national standard GF 0023-2020: a vertical hook counts as a vertical, a rising stroke as a horizontal, and any stroke with a turn as a fold (打 = `hshhs`).

`uhspn` gives 木 and `uhspnhspn` gives 林. Candidates appear while you type, with exact matches first. Typing the strokes backwards works too: `unpsh` also gives 木.

Readings and strokes can be mixed without a separator: `umuhspn` (木 read as mu, then the strokes of 木) gives 林.

## Typing characters by code point

`u` followed by a hexadecimal character code (a Unicode code point) gives that character: `u4e00` gives 一, `u+1f600` gives 😀.

`u` followed by pinyin also asks about a character; answers require AI services; see [Asking and translating](../cloud/question-and-translate.md#Asking-about-a-character).

## Changing the prefix letters

`v` and `u` can be changed under 表达式 (Expression) and 问字 (Ask about a character) in 设置 → 快捷键 (Settings → Shortcuts). Only v, u and i are allowed (no pinyin syllable starts with them); picking a letter that's already in use swaps the two.

Choose 关闭 (Off) for one you don't use: with 问字 (Character lookup) off, English words starting with `u` (such as `unfortunately`) get candidates and completions as usual, and the same goes for 表达式 (Expressions). In double pinyin this also turns off the matching `Shift + V` or `Shift + U`.
In English mode these letters are always plain letters, so there is nothing to turn off: `un` gives English words such as under right away.

With double pinyin and Wubi–pinyin mixed input, v / u / i are all code keys, so hold `Shift` instead: `Shift + V` followed by a calculation (`V1+2`), `Shift + U` followed by pinyin or a code point (`U4e00`), as in Sogou and Microsoft double pinyin. This only works before you've started typing pinyin; if you've changed the prefix letters, use the new letter with `Shift`.
Wubi on its own has none of these prefixes.
