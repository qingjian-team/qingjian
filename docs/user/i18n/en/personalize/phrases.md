---
title: Custom phrases
order: 3
description: "Typing a fixed phrase, address or long reply with a short input code, ordered by weight under the same code; phrases can be imported and exported; on macOS, the system's text replacements work too."
---

In 设置 → 词库与短语 → 自定义短语 (Settings → Dictionaries & Phrases → Custom phrases), give a piece of text you use often an input code; when you type that code, the text comes first among the candidates, or at the position you choose.

## Adding and editing

Phrases are shown in a scrollable table (input code, text, slot, note) holding up to 100,000 entries. The checkboxes on the left select rows, and the one in the header selects them all; selected rows can be enabled, disabled, or deleted together. The switch on the right turns a single phrase on or off. You can also click to select, hold Shift or Ctrl/⌘ for multi-select, press Ctrl+A/⌘A to select all, use arrow keys to move, double-click or press Enter to edit, and press Delete to remove. Deleting a single row takes effect right away, while multi-row deletion asks for confirmation first; up to 50 steps of changes can be undone with `Ctrl+Z` / `⌘Z` or the Undo link.
A single search box matches input codes, text, and notes, ranking exact input-code matches first.

Adding and editing happen in a dialog:

- **输入码 (Input code)**: 1–32 lowercase English letters, such as `dz`. No digits: while typing, digit keys pick candidates. To give a numbered symbol like ⑪ a code, spell it in letters, such as `yqsy`; circled numbers and circled ideographs (㊣) can also be found in the [symbol panel](../input/punctuation.md#Symbol-panel) by searching 序号 or 带圈汉字.
- **上屏内容 (Text)**: can span several lines and contain spaces, addresses, long replies or punctuation, and is committed exactly as written. An empty box hints at date variables.
- **候选位置 (Candidate slot)**: 1–9, defaulting to 1 (first candidate); choosing another slot fixes the phrase at that place among the candidates, or at the end if there are fewer candidates.
- **权重 (Weight)**: a whole number from 1 to 999, shown only when another phrase shares the same input code and slot. Heavier phrases come first; equal weights keep their order.
- **备注 (Note)**: optional; shown with the candidate (to its right in a vertical list, below the highlighted one in a horizontal list) and never committed.

Click 保存 (Save) to apply, or press Enter in the input code, weight, or note box; `Esc` or 取消 (Cancel) discards the changes.

For example, add two phrases for `ee`: `：` with weight 20 and `；` with weight 10. Type `ee` and press Space to get ：, or press 2 to get ；.

In the candidate window, a multi-line phrase is shown on one line (line breaks drawn as `↵`), and a very long one shows only its first 30 or so Chinese-character widths followed by …; the full content is still what gets committed.

## Time variables

The content can contain time variables, replaced with the current time when the candidate appears, so what you see in the candidate window is what gets committed:

| Write | Becomes | Example |
|---|---|---|
| `{year}` | Year, four digits | 2026 |
| `{year:02}` / `{year_yy}` | Year, two digits | 26 |
| `{month}` `{day}` `{hour}` | Month, day, hour, no leading zero | 3, 8, 9 |
| `{minute}` `{second}` | Minute, second, two digits | 05, 07 |
| `{weekday}` | Day of the week, 一 to 日 | 日 |

Add `:02` after a number variable to pad it to two digits: `{year}-{month:02}-{day:02} {hour:02}:{minute}` gives 2026-03-08 09:05, which sorts neatly and works in file names; use the width you need (`:03` pads to three). `{year:02}` and `{year_yy}` give a two-digit year (2026 gives 26, 2005 gives 05).

For example, give `jt` the content 今天是{year}年{month}月{day}日，星期{weekday} and typing `jt` gives 今天是2026年3月8日，星期日; `{weekday}` is a single character, so you can put 星期 or 周 in front of it.
To output braces as they are, double them: `{{year}}` gives `{year}`. Anything not recognized (such as `{abc}`) stays as written. These variables are also replaced in macOS system text replacements.

## Importing and exporting

To move to another computer or keep a backup, click 导出… (Export…) under ⋯ to save all phrases (including switched-off ones) as a `.tsv` file; on the other computer, click 导入… (Import…) under ⋯ and pick that file.

- Imported phrases are added after your existing ones, keeping the weights and switches from the file; a phrase whose content already exists under the same input code is not added again, so importing the same file twice is harmless.
- You can also import a text file you write yourself; see [Writing a file to import](#Writing-a-file-to-import). `.toml` files exported earlier can still be imported.
- The configuration file `config.toml` can't be imported here: settings and phrases are imported and exported separately, settings on the 高级 (Advanced) page; see [Moving to another computer](../advanced/data-files.md#Moving-to-another-computer).
- Entries written wrongly in the file are skipped; afterwards a line above the list says how many were added, how many already existed and how many were wrong, and points out the line of the first wrong one and what is wrong with it.

The exported `.tsv` has one phrase per line and can be edited in a text editor. Its columns are separated by Tabs, in this order: input code, content, weight, enabled (1 or 0), candidate position, comment; the last two can be empty. Within the content, write a line break as `\n`, a Tab as `\t` and a backslash as `\\`. The first line identifies the file; don't change or delete it.

### Writing a file to import

Create a `.txt` file in UTF-8 with one phrase per line: the content first, then the input code, with a `Tab` between them:

```text
北京市海淀区中关村大街 1 号	dz
好的，收到	hd	20
青简	qj	20	我在用的输入法
```

- The first column is the content and the second is the input code; both are required. Note that the order is the reverse of the exported `.tsv`, which puts the input code first.
- The third column is the weight. It's optional and defaults to 10; values outside 1–999 count as 1 or 999.
- The fourth column is a note, also optional, shown with the candidate.
- Lines starting with `#` are comments and aren't imported. A phrase can't contain line breaks here; add multi-line phrases in Settings.
- Several phrases for one input code can go on one line: `vv: [ü, ǖ, ǘ]`, kept in that order; put content that contains a comma in quotes.
- Rime's `custom_phrase.txt` is written this way and can be imported as it is.

## Ordering rules

- Phrases without a candidate position come before the ordinary candidates, and ordinary pinyin candidates follow; a phrase with a position is inserted there, and when several share a position the heavier one comes first. Neither your typing habits nor the local sentence model moves a phrase. AI candidates come after the phrases.
- If there are more phrases than fit on a page, they continue on the next page; you pick by the number on the current page.
- The same input code can't have two phrases with the same content; on a conflict, the card explains why and keeps your draft.
- Positions set before 0.3 become weights automatically: position 1 becomes 10, position 2 becomes 9, and so on, so the order stays the same.
- Choosing 置顶 (Pin to top) from a candidate's right-click menu while typing also adds an entry here, weighted above every existing phrase for that input code (999 at most); see [Candidate right-click menu](habits.md#Candidate-right-click-menu).

They also work in English mode, but only phrases whose content has no Chinese in it come through: once the whole code is typed, the phrase comes before the English word candidates (`dont` → `don't`). A phrase with Chinese content (including one added by right-clicking 置顶 (Pin to top) in Chinese mode) won't appear in English mode, so `Space` there can't commit Chinese. With Traditional Chinese output on they're still committed as written.
If a phrase is changed in another settings window while you're editing it, saving warns you and keeps your draft instead of overwriting.

## System text replacements (macOS)

With 也用系统的文本替换 (Also use system text replacements) on (the default), entries in System Settings → Keyboard → Text Replacements also work while you type pinyin:
once you've typed the whole shortcut, the phrase comes before the candidates (it counts as weight 10, and phrases from this page come first at equal weight), and `Space` or a number key commits it.
Only entries whose shortcut is all lowercase English letters work; entries added or changed in System Settings take effect the next time you switch to Qingjian. They aren't listed on this page; change them in System Settings.
If an unfamiliar phrase keeps coming first for some code and its right-click menu has no Delete, it's most likely an old entry in the system's text replacements: delete it in System Settings, or turn this switch off.

Android's saved phrases are in the clipboard panel; see [Android: tools and AI](../platforms/android-tools.md#Clipboard-and-saved-phrases).
