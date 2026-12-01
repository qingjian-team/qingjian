---
title: Dictionaries
order: 4
description: "The bundled core, general and idiom dictionaries; downloading topic dictionaries and glossaries; importing your own pinyin and Wubi dictionaries, turning them on and off, and removing them."
---

## Bundled dictionaries

The core dictionary, the general dictionary and the idiom dictionary ship with Qingjian; all three are listed under 设置 → 词库 → 随包词库 (Settings → Dictionaries → Bundled dictionaries), are on by default, and can be turned on or off.

- **基础词库 (Core dictionary)**: about 340,000 entries (130,000 common words plus 210,000 supplementary ones). With it off, its words no longer appear but single characters can still be typed; words, including those in sentences, then come only from dictionaries you imported or downloaded. This is for when you want to switch entirely to your own dictionaries.
- **通用词库 (General dictionary)**: 1.27 million entries of 2 to 30 characters, compiled from public text and still being cleaned up as it's used.
  When readings are the same, words from the core dictionary come before it; its long words also don't show up before you've finished typing: `anzhao` doesn't give 按照相关, only the full input does.

**领域词库 (Topic dictionaries)** are installed from 下载 (Download) below: law, medicine, place names, famous lines of poetry, IT, finance, food, animals, cars, historical figures.
Topic dictionaries only decide whether a word exists; they don't change how sentences are built.

The core dictionary includes 36,000 rare characters (extended characters outside the standard character table, plus characters rarely used in Taiwan). They can be typed in pinyin, come last among characters with the same sound, and aren't used in sentences:
`fiao` gives 覅, `biangbiangmian` gives 𰻝𰻝面. Characters missing from the system fonts are shown as boxes.

## Downloading dictionaries

The lower part of 设置 → 词库 (Settings → Dictionaries) lists the dictionaries and glossaries you can download from the Qingjian dictionary repository. On macOS and Windows they are in two sections, 可下载的词库 (Dictionaries to download) and 可下载的释义表 (Glossaries to download); on Linux, 词库 ｜ 释义表 (Dictionaries | Glossaries) at the top switches between the two; dictionaries are grouped by language when there is more than one. Each shows a description, its author, size and license; click an author's name, when it is a link, to open their homepage. Ones put together by others are marked 第三方 (Third-party) next to the name.
The list is fetched once when Settings opens; when offline, the last list fetched is shown, with the time it was fetched above it. Click 刷新 (Refresh) to fetch it again. 下载 (Download) installs a dictionary into your data folder; it then appears under 我的词库 (My dictionaries) alongside imported ones, turned on by default; it can be turned on or off there, and removed.
In the download list an installed one says ✓ 已安装 (Installed) (not on Linux), with 删除 (Delete) next to it, which needs two clicks; when the repository has a newer version, 更新 (Update) appears as well. If you start several downloads, they run one after another; the ones waiting show 排队中 (Queued) and can be cancelled.

When you upgrade from an older version, the domain dictionaries that used to ship with Qingjian and that you had turned on, plus the glossary your learning language uses, are downloaded again one by one the next time you open Settings, so things work as they did before the upgrade.

Glossaries are the tables behind the glosses beside candidates; the one 候选 → 译文 (Candidates → Glosses) is using is marked 当前译文语言 (Current translation language) (learning languages such as Japanese or Spanish, and the Chinese beside English candidates). Once downloaded, the input method switches to them without a restart. They don't appear under 我的词库 (My dictionaries), and a downloaded table takes precedence over the bundled one for the same language.
## Automatic phrases

Settings → Input → Automatic Wubi phrases provides a learning switch and a maximum length of 2–10 Chinese characters (default: 4). These settings only control consecutive Wubi phrases, including consecutive Wubi picks in mixed input. They do not change Pinyin or Shuangpin learning rules.

- Picking a Pinyin composition in several steps learns it on the first occurrence, up to 20 characters. Accepting a sentence made only of multi-character words learns it once, up to 6 characters. Words typed in separate compositions still require 3 repetitions. None of these rules are limited by the Wubi switch or maximum length.
- Wubi learns consecutive committed words on the first occurrence. Phrase codes use full character codes even when you type shortcuts. A phrase of up to 10 characters still uses four letters. Only complete committed words are combined.
- Punctuation, English, raw commits, focus changes and edits interrupt Wubi phrase formation. Mixed input keeps Pinyin readings separate from Wubi codes.
- Turning automatic phrases off keeps learned words and frequency-based ranking. Disabling learning or using private input prevents new phrase learning.

Custom code schemes must explicitly declare compatible Wubi phrase rules. These controls are available on macOS, Windows and Linux. Android uses the same learning rules; its settings do not yet offer separate automatic-phrase controls.

## Importing your own dictionaries

设置 → 词库 → 导入词库 (Settings → Dictionaries → Import dictionary) lets you select several files at once and accepts five kinds:

- **Text dictionaries** (`.tsv` / `.txt`): each line is "word, pinyin, frequency", separated by tabs, with spaces between pinyin syllables: `青简	qing jian	100`. Pinyin can carry numeric tones (`ni3 hao3`, with 5 or 0 for the neutral tone) or not; typing works the same either way. Write ü as `v`; `lue` / `nue` are accepted too.
- **Rime dictionaries** (`.dict.yaml`): the name and entries (each line "word, pinyin, optional weight") are read. Other dictionaries it references, custom column orders and schema settings aren't supported. Lines with only a word and no pinyin get readings as described in the next item.
- **Word lists without readings** (`.txt`, or Rime dictionaries with no pinyin): one word per line, optionally "word, frequency". Readings are filled in from the bundled core and topic dictionaries:
  a reading written in the list wins, then the whole word's reading in the dictionaries, then readings from splitting it by dictionary words (`中华人民共和国` uses 中华, 人民 and 共和国), and finally the most common reading for each remaining character.
  Words whose characters aren't in the bundled dictionaries are skipped; the result says how many were skipped and shows the first few.
- **Sogou cell dictionaries** (`.scel`): dictionaries downloaded from Sogou's dictionary site. Words and pinyin are read; they carry no frequencies (each word counts as 100), and the name comes from the file name.
- **Qingjian dictionaries** (`.qj`, or compressed `.qjz`): dictionary files made by others, with their own name and license. A `.qjz` is unpacked during import; there's no need to decompress it first.

- Imported dictionaries are listed below the bundled ones with their name, entry count and license, and are turned on automatically; the input method usually starts using them within about a second, no restart needed.
- One file failing doesn't affect the others; the result for each file is shown when done. Files with no usable entries can't be imported.
- Each can be turned on or off on its own; 移除 (Remove) only moves the file aside rather than deleting it. To delete it for good, see [Uninstalling](../help/uninstall.md#Clearing-only-some-data).
- 导出… (Export…) saves one as TSV (word, pinyin, frequency; known tones as digits, with the name and license in comment lines at the top), so you can edit it and import it again. Downloaded dictionaries can be exported too.
- Re-importing a dictionary with the same name replaces the old one. Rime dictionaries need to go through 导入词库 (Import dictionary) to be converted; putting them straight into Qingjian's data folder doesn't work.

On Android, dictionaries are imported in the Qingjian app; see [Android: vocabulary book and settings](../platforms/android-settings.md#Dictionaries).

## Importing Wubi dictionaries

Wubi dictionaries are also imported through 导入词库 (Import dictionary). The second column decides: if the second column of multi-character words is letters run together (`gant`), it's a Wubi dictionary; if it has spaces (`kai fa`), it's a pinyin dictionary.
Files whose format can't be recognized give an error right away, rather than reporting success and then not being typeable. A file with only single characters can't be told apart, so it's imported as a pinyin dictionary.

Each line of a Wubi dictionary is "word, code, frequency", separated by tabs; the frequency can be omitted, and lines starting with `#` are comments. Rime Wubi dictionaries work too:

```text
青简	getu	100
```

- Imported words are used together with the bundled Wubi code table; you don't need to replace the whole table. Words with the same code are ranked by frequency, so give your words a higher frequency if you want them first.
- The dictionary belongs to the scheme selected under 设置 → 输入 → 形码 (Settings → Input → Shape-based) when you import it (Wubi, if shape-based input is off). It's inactive under other shape-based schemes and works again when you switch back.
- The list shows the scheme name after the dictionary name, for example 我的五笔词（五笔（86））, and it can be turned on, off and removed like a pinyin dictionary.
- Supported on macOS, Windows and Linux; Android can't import Wubi dictionaries yet. Imports, edits and deletions take effect within about a second on Linux.

## Blocked words

Imported dictionaries sometimes drag in words you never want to see, often with frequencies so high that a typo or two still puts them on the first page. Add them to the blocked words and they stop showing up as candidates.

The easiest way is in Settings:

- Right-click a candidate and pick "Block this word" (both the Windows and the macOS candidate window)
- In "Settings → Dictionaries → Blocked words", type into "New blocked word" at the top and press Return; the words already blocked are listed below it, newest first, each with "Remove"

You can also edit the config file and add one line under `[dictionaries]`:

```toml
[dictionaries]
blocked = ["优惠券"]
```

Matching is by **substring**: blocking "优惠券" also hides "优惠券领取", "优惠券代码" and so on.
Custom phrases are left alone — those are your own text. Save the file and the input method reloads it within about a second; no restart needed.

"Block this word" is offered only for words that come from a dictionary, and only for Chinese candidates of
**three or more characters**: single characters and two-character words are far too common to lose to a
mis-click; add those in Settings by hand. User words and custom phrases are your own text and blocked words don't touch them.

Settings and the config file work on Windows, macOS and Linux; "Block this word" is only in the Windows and macOS candidate windows. Android doesn't support blocked words yet.
