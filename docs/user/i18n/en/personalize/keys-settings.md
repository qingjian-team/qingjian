---
title: Changing keys
order: 2
description: "The 快捷键 (Shortcuts) page in Settings: paging keys, extra paging keys, the keys that commit the candidate or the letters, highlight keys, the shortcuts for full-width/half-width punctuation and for Simplified/Traditional, prefix letters for calculations and asking about characters, modifiers for glosses, shortcuts for translation and AI suggestions."
---

All changeable keys are in 设置 → 快捷键 (Settings → Shortcuts), and changes take effect immediately. 恢复默认 (Restore defaults) at the bottom of the page resets the keys on this page, and below it are the keys that are fixed while typing pinyin and can't be changed. The full table of default keys is in the [Key reference](../getting-started/keys.md).

## Paging keys

翻页键 (Paging keys) can be `[` `]` (default), `,` `.` or `-` `=`: the first goes to the previous page, the second to the next. `PageUp` / `PageDown` always work.

- With `,` `.`, comma and full stop page while you're typing pinyin, instead of committing the candidate and adding punctuation.
- With `-` `=`, **the two keys type normally when there's nowhere to page to**: with no previous page while typing pinyin, `-` is just `-` (entering direct English input); with no next page, `=` is just `=`. The same goes for `-` among English candidates: on the first page, `-` is the hyphen in a word (`well-known`).
- On Linux, `+` (`Shift + =`) also pages to the next page; `_` still does not. On macOS and Windows, `-` `=` do not include `+`.
- With `[` `]` or `,` `.`, the keys still act as paging keys when there's nowhere to page to, and no punctuation is inserted into your text.

macOS and Windows also have 额外翻页键 (Extra paging keys): three sets you can combine, used together with the paging keys above. While typing pinyin these keys page first; operators in calculations, direct English input and the auxiliary code trigger key keep their usual roles.

## Commit keys (Windows, Linux)

While typing pinyin, 上屏高亮候选 (Commit the highlighted candidate) is Space by default and 上屏敲的字母 (Commit the letters as typed) is Enter by default; both can be re-recorded with their buttons in the 候选 (Candidates) group:

- Either can be Space or Enter (each optionally with `Shift`), or one symbol key such as `;` `/`; `Ctrl`, `Alt` and `Win` combinations, letters, digits and the apostrophe can't be used.
- The two can't share keys, nor clash with a paging key or the auxiliary-code key; recording tells you which one it clashes with. For example, to make Enter commit the candidate, first record 上屏敲的字母 as `Shift + Enter`, then record 上屏高亮候选 as Enter.
- To bind multiple keys (for example, both Space and Enter committing the highlighted candidate), edit the configuration file directly as an array: `commit_candidate = ["space", "enter"]`, `commit_raw = "shift+enter"` (`commit_raw` also accepts an array).
- If Space or Enter is moved away and not given to the other item, pressing it while typing pinyin does nothing (no space or line break goes into the app). When you're not typing pinyin they go to the app as usual.
- In Dachen Zhuyin, Space is the first tone and Enter and `Shift + Enter` keep their own rules; these two settings don't affect it.

## Highlight keys (macOS, Windows)

By default `↑` / `↓` move the highlight and `←` / `→` move the pinyin cursor. If you choose `←` / `→` instead, `←` / `→` move between candidates:

- **Horizontal layout**: `↑` moves into the pinyin (the candidates show no highlight then), where `←` / `→` move the pinyin cursor; `↓` goes back to the candidates. With 横排时 ↑ / ↓ 展开成多行 (Expand to rows with ↑ / ↓ in horizontal layout) ticked, `↓` on the candidates expands them; once expanded `↑` / `↓` move between rows, and `↑` on the first row goes back into the pinyin. `↑` again in the pinyin opens the symbol panel.
- **Vertical layout**: the highlight and the pinyin cursor form one line: only when the pinyin cursor is at the end does `→` move to the next candidate, and only when the first candidate is highlighted does `←` go back into the pinyin; `↑` / `↓` do nothing while typing pinyin.

When you're not typing, the arrow keys go to the app as usual. This applies in both Chinese and English mode.

## Full-width/half-width punctuation shortcut (macOS, Windows)

With Ctrl + . 切换全半角标点 (Ctrl + . switches punctuation width) on, `Ctrl + .` (`⌃ + .` on macOS) switches punctuation between full-width and half-width for the current Chinese/English mode, without changing letters or digits and without switching Chinese/English.
It's off by default so it doesn't take over the app's own shortcut. On macOS, English-mode punctuation is always half-width, so the shortcut doesn't switch there and the key goes to the app.
To use a different key combination, see [Editing the configuration file](../advanced/config-file.md).

## Delete a syllable or cancel composition (macOS)

In Settings → Shortcuts → Candidates, turn on either shortcut and click its key combination to change it. Both are off by default. If a preset is already in use, record a different combination below the switch. These settings are currently available only on macOS.

Both shortcuts work while composing with pinyin, Wubi, Zhuyin or English candidates. They also work with inline English text, calculations and character queries. When there is no composition, the app receives the keys.

- **Delete syllable** starts with `⌃ + W`. It deletes the same amount of text before the cursor as `⌥ + Backspace`. In Xiaohe double pinyin, pressing it at the end of `tmqi` (天气) leaves `tm` (天). If you have typed only `tmq`, it removes just the final `q`. In a calculation, pressing it at the end of `v12+34` leaves `v12+`.
- **Cancel composition** starts with `⌃ + U`. It clears all of `tmqi` even when the cursor is between `tm` and `qi`. This also clears selected words and auxiliary codes. Text already committed stays in place.

These shortcuts take priority over jumping by initial. In TextEdit, once the composition is empty, release the keys and press again to trigger the app’s shortcut.

**Use short presses in terminals.** In macOS Terminal and kitty, holding `⌃ + W` after the composition is empty can delete words from the command line. To clear the composition in one step, tap `⌃ + U`.

## Jump to syllable by initial (macOS, Windows)

按音节首字母跳光标 (Jump to syllable by initial) under 设置 → 快捷键 → 候选 (Settings → Shortcuts → Candidates) is on by default. While typing a long pinyin string, press `Ctrl + letter` (`⌃ + letter` on macOS) to jump the cursor before a matching syllable (such as `wo'jin'tian|'xiang'qu`), recalculating candidates for the pinyin before the cursor; press again to cycle through matching syllables.

- Enabled explicit shortcuts take priority (such as `Ctrl + D` for single-character mode, `Ctrl + V` for next word, or Emacs-style candidate keys on macOS).
- When no syllable starts with that letter, the key passes through to the app.
- In Shuangpin, initials match the decoded pinyin first and fall back to the typed first key (reversed when raw keys are shown in the input box).
- Controlled by `[shortcut] syllable_jump = true` in the configuration file.

## Keys for the 2nd and 3rd candidates

With 选第 2 候选快捷键 (2nd candidate key) or 选第 3 候选快捷键 (3rd candidate key) turned on under 设置 → 快捷键 (Settings → Shortcuts), pressing the chosen symbol key while typing commits the 2nd or 3rd candidate on the current page. Both are off by default; turning one on fills in `;` and `'` respectively, and you can click the key box to pick another single symbol such as `,`.

- Only works while composing Chinese; when you're not typing, the key gives its usual punctuation.
- When the current page has fewer than 2 or 3 candidates, the key does what it normally does (`'` is still the syllable separator).
- The `;` final in Microsoft and Sogou Shuangpin, auxiliary codes, paging keys, English mode, calculations, asking about characters and the Dachen Zhuyin keys all take priority.
- Controlled by `[shortcut] select_second = ""` and `select_third = ""` in the configuration file.

## Manual syllable separator

When adjacent syllables are ambiguous in full pinyin (`xi'an` for 西安, `hui'chao` for 回潮), press the manual syllable separator between them to split them. The default is `'`.

- Under 快捷键 → 候选 (Shortcuts → Candidates) you can turn it off or record another single ASCII symbol such as `\` or `` ` ``; the change takes effect right away.
- If you set 选第 3 候选快捷键 (3rd candidate key) to `'`, move the separator to another symbol so the two don't clash.
- After you move it or turn it off, `'` while typing acts as ordinary punctuation: the highlighted candidate is committed first, then the quote mark. A `'` inside asking about characters (starting with `u`) or calculations (starting with `v`) is unaffected.
- Controlled by `[shortcut] separator = "'"` in the configuration file (an empty string turns it off).

## Shortcut for switching Simplified and Traditional (Windows)

With Ctrl + Shift + F 切换简繁输出 (Ctrl + Shift + F switches Simplified/Traditional) on, `Ctrl + Shift + F` switches output between Simplified and Traditional. Candidates change to the new forms right away, the pinyin you are typing stays, and text already committed doesn't change.
Switching to Traditional uses the variant you had before you last switched away; if you have never used Traditional, it's Taiwan forms. The result is also saved under 候选 → 输出字形 (Candidates → Output characters); for the differences between the variants see [Traditional Chinese output](../input/traditional.md).
It's off by default: while it's on, Qingjian takes this combination in every app, and editors such as VS Code use it for Find in Files. To use a different key combination, see [Editing the configuration file](../advanced/config-file.md).

## Prefixes for calculations and asking about characters

表达式 (Expression) and 问字 (Ask about a character) are the prefix letters for calculations and asking about characters; only v, u and i are allowed, and picking a letter that's already in use swaps the two. See [Dates, calculations and special characters](../input/shortcuts.md#Changing-the-prefix-letters).

With ? 也进问字 (? also asks about a character) on, typing `?` when you're not typing pinyin, followed by pinyin, also asks about a character; see [Asking about a character](../cloud/question-and-translate.md#Asking-about-a-character).

## Glosses

上屏第一个译词 (Commit first gloss) and 上屏第二个译词 (Commit second gloss) are each a modifier key used together with the number keys. Click one, then hold the modifier and press any number to record it.

Defaults:

| Action | macOS | Windows | Linux |
|---|---|---|---|
| Commit first gloss | `⌥` | `Ctrl` | `Alt` |
| Commit second gloss | `⇧⌥` | `Ctrl + Shift` | `Alt + Shift` |

On macOS, avoid `⌃ + number` (the system uses it to switch desktops) and `⌘ + number` (apps use it to switch tabs); on Windows, apps take `Alt + number` as a menu shortcut, which is why `Ctrl` is the default. The two can't be the same; if you record a key that can't be used, the reason is shown below that row. Deleting candidates is now in the candidate right-click menu; see [Typing habits](habits.md#Candidate-right-click-menu).

## Translation and AI suggestions

- **翻译选中文字 (Translate selected text)**: click it, then press the key combination to record it. On Windows, after changing it, switch to another input method and back to Qingjian (or reopen the app) for it to take effect.
- **按需 AI 联想 (On-demand AI suggestions)** (macOS, Windows): the key combination for asking for AI candidates manually while typing pinyin; see [Cloud suggestions and sentence completion](../cloud/predict.md#On-demand-suggestions).

Press `Esc` or click elsewhere to cancel recording.
