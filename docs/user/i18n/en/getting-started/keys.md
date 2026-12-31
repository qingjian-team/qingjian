---
title: Key reference
order: 3
description: "Qingjian's default keys on macOS, Windows and Linux: switching, picking, paging, moving the cursor, glosses, the candidate right-click menu, the symbol panel, AI features and prefix keys."
---

This page only lists keys. In the tables, `⌥` is Option, `⌘` is Command, `⌃` is Control and `⇧` is Shift; "—" means the platform has no such key.
For keys you can change, see [Changing keys](../personalize/keys-settings.md); Android uses an on-screen keyboard, see [Android](../platforms/android.md).

## Switching

| Action | macOS | Windows | Linux |
|---|---|---|---|
| Switch Chinese / English | `Caps Lock`; after ticking 单击 Shift (Tap Shift) under 切换键 (Switch key) in 设置 → 输入法切换 (Settings → Input Method Switching), also a tap of `Shift` (`Caps Lock` then only controls capitals). A 中 / 英 (or 越 when a third input method is enabled) hint flashes at the top right by default. Enable 切换提示跟随光标 (Show mode changes at the caret) under Input Method Switching to move it | Tap `Shift`; the system's `Ctrl + Space`; click 中 / 英 on the taskbar or the floating status bar | Tap `Shift` |
| Type uppercase English directly | Hold `⇧` in English mode; with Tap Shift ticked or 英文模式 (English mode) turned off, `Caps Lock` on types capitals directly (they never join the pinyin in Chinese mode) | `Caps Lock` on (in either mode) | `Caps Lock` on |
| Type one capital letter while typing pinyin | `⇧ + letter` | `Shift + letter` | `Shift + letter` |
| Switch full-width / half-width punctuation | `⌃ + .` can be enabled (off by default) | Click the ，。 cell on the floating status bar; `Ctrl + .` can be enabled (off by default) | — |
| Switch Simplified / Traditional output | — | `Ctrl + Shift + F` can be enabled (off by default) | — |
| Switch to another input method | `⌃ + Space` (system) | `Win + Space` (system) | Fcitx's switch hotkey |

On macOS, if you turn on the system option that uses Caps Lock to switch to "ABC", the system takes Caps Lock for switching input methods and Qingjian's own English mode is no longer reachable; see [Chinese and English](../input/english-mode.md).

On Windows and Linux, the Chinese / English switch can also be a tap of `Ctrl` or `Ctrl + Alt + Space`; see [Chinese and English](../input/english-mode.md#Changing-or-turning-off-the-Chinese-English-switch).

## While typing pinyin

| Action | macOS | Windows | Linux |
|---|---|---|---|
| Commit the highlighted candidate (changeable in Settings on Windows and Linux) | `Space` | `Space` | `Space` |
| Commit candidate N on this page | `1` to `9` | `1` to `9` | `1` to `9` |
| Commit with the mouse | Click a candidate; click its gloss to commit that gloss | Same | Click a candidate |
| Commit the letters as typed (changeable in Settings on Windows and Linux) | `Enter` | `Enter` | `Enter` |
| Delete the letter before the cursor (when picking in steps, undo the last pick first) | `Backspace` | `Backspace` | `Backspace` |
| Delete the letter after the cursor | `Delete` | — | `Delete` |
| Delete the syllable before the cursor (undoes the last pick when no pinyin is left) | `⌥ + Backspace`, plus an optional shortcut such as `⌃ + W` | `Ctrl + Backspace` | — |
| Delete all pinyin and picked words before the cursor | `⌘ + Backspace` | — | — |
| Clear | `Esc` | `Esc` | `Esc` |
| Cancel the entire composition (off by default) | Configurable, e.g. `⌃ + U` | — | — |
| List only single characters (press again to go back; normal candidates return after you commit; can be changed or turned off in Settings) | — | `Ctrl + D` | — |
| Next word: keep the first word of the top sentence and list choices for the next word (can be changed or turned off in Settings) | `⌃ + V` | `Ctrl + V` | — |
| Pick one character: commit the first character of the highlighted candidate (`Shift` for the last one); the whole word's pinyin ends there (off by default, set the combo in Settings) | — | the combo set in Settings | the combo set in Settings |
| Move the highlight (pages automatically at the edge) | `↑` / `↓` | `↑` / `↓` | `↑` / `↓` |
| Page | `[` `]`, `PageUp` / `PageDown`, `⇧ + Tab` (previous page); click the arrows beside the page number | `[` `]`, `PageUp` / `PageDown`, `Shift + Tab` (previous page); click the arrows beside the page number, or scroll the mouse wheel over the candidates | `[` `]`, `PageUp` / `PageDown`, `Shift + Tab` (previous page) |
| Accept the AI sentence completion (next page if there is none) | `Tab` | `Tab` | `Tab` |
| Move the pinyin cursor | `←` / `→` | `←` / `→` | `←` / `→` |
| Move the cursor by syllable | `⌥ + ←` / `⌥ + →` | `Ctrl + ←` / `Ctrl + →` | — |
| Jump to a syllable by its initial (press again to cycle; can be turned off in Settings) | `⌃ + letter` | `Ctrl + letter` | — |
| Move the cursor to the start / end | `⌘ + ←` / `⌘ + →`, or `Home` / `End` | `Home` / `End` | `Home` / `End` |
| Open the symbol panel | `↑` while the first candidate is highlighted (in horizontal layout with highlight keys set to `←` / `→`, press `↑` once to move into the pinyin, then again) | Same | — |
| Enter auxiliary code | `;` (`Ctrl` + `;` works too) | `;` (`Ctrl` + `;` works too) | — |
| Expand to several rows in horizontal layout (enable in Settings) | `↑` / `↓` | `↑` / `↓` | — |
| Expand to several rows with paging keys in horizontal layout (enable in Settings) | Paging keys | Paging keys | — |
| Step one row at a time with paging keys when expanded (enable in Settings; turns a screen by default) | Paging keys | Paging keys | — |

On macOS, the [shortcuts to delete a syllable or cancel composition](../personalize/keys-settings.md#Delete-a-syllable-or-cancel-composition-(macOS)) also work with Wubi, Zhuyin, English composition, inline English text, calculations and character queries. When there is no composition, the app receives the keys.

On Linux, when `page_keys = "-="`, `+` (`Shift + =`) also pages to the next page; `_` still does not.

On Windows, numpad digits also pick candidates by default. Set 小键盘数字 (Numpad digits) under 设置 → 候选 (Settings → Candidates) to 直接输入数字 (Type digits) and numpad digits typed while composing are appended to the letters and committed with them (`wenti`, then numpad `5` and `Space`, gives `wenti5`); the main keyboard digits still pick candidates. Num Lock must be on.

When the cursor is in the middle of the pinyin, candidates are based only on the pinyin before the cursor (`ni|hao` gives 你); after committing, the rest of the pinyin stays and the cursor moves to the end.
A few keys differ with Dachen Zhuyin and Wubi; see [Pinyin schemes and fuzzy pinyin](../input/fuzzy-and-shuangpin.md#Dachen-Zhuyin) and [Wubi and mixed input](../input/wubi.md).

## Pure Wubi

| Action | macOS, Windows, Linux |
|---|---|
| Commit highlighted candidate / candidate N | `Space` / `1` to `9` |
| Auto-commit a unique full code | On by default; can be disabled in Settings |
| Type another letter after a full code | Commit the highlight and start the next code; commit-on-next-code can be disabled |
| Clear an unmatched code / keep raw letters | `Space` or punctuation clears it; `Enter` commits raw letters |

These switches apply only to pure shape-based input. Mixed input keeps pinyin-style selection by default, with separate optional switches for committing a unique full code (Wubi requires exactly four keys and one candidate) and preferring shape codes with continuation (the next letter after a full code commits the highlight and starts a new code). Both options are off by default. See [Wubi and mixed input](../input/wubi.md).

## In the symbol panel

| Action | Keys |
|---|---|
| Move | `↑` `↓` `←` `→` |
| Switch between the Translate / Search / Symbols / Emoji groups | `Tab` / `⇧ + Tab` |
| Switch category | `[` `]` |
| Scroll a screen | `PageUp` / `PageDown` |
| Commit | `Space`, `Enter`, a number key or double-click |
| Back to candidates | `Esc`, `Backspace` or the ✕ at the top right |

Typing a letter closes the panel and continues typing. Details in [Punctuation, symbols and emoji](../input/punctuation.md#Symbol-panel).

The Translate group works differently: letters type pinyin as usual, `Space` / number keys put words into the box, `[` `]` switch the target language, `Enter` commits the translation, `Esc` clears the box (with an empty box it goes back to the candidates), and `Backspace` deletes pinyin first, then the character before the cursor.
While typing pinyin, `←` `→` move the candidate highlight; otherwise `←` `→`, `Home` and `End` move the cursor in the box (with `Shift` held they select), `⌘ + A` (`Ctrl + A` on Windows) selects all, and `Delete` removes the selection or the character after the cursor; clicking in the box places the cursor and dragging selects.
Details in [Translating in the symbol panel](../cloud/question-and-translate.md#Translating-in-the-symbol-panel).

## In English mode

| Action | macOS / Windows / Linux |
|---|---|
| Pick the highlighted candidate | `Space`, `Tab` |
| Pick candidate N (if this page has no candidate N, the digit is appended to what you typed, e.g. `gpt6`; with 10 candidates per page, `0` is the 10th) | Number keys |
| Add a space after picking an English word with a number key (Settings → Input Method Switching, off by default; `Space` keeps its space) | Windows: number keys |
| Move the highlight / page | `↑` / `↓`, paging keys |
| Output the letters as typed | `Enter`, punctuation |

## Glosses and the right-click menu

| Action | macOS | Windows | Linux |
|---|---|---|---|
| Commit the first gloss of candidate N | `⌥ + number` | `Ctrl + number` | `Alt + number` |
| Commit the second gloss (when the entry has one) | `⇧⌥ + number` | `Ctrl + Shift + number` | `Alt + Shift + number` |
| Pin / demote / delete a candidate | Right-click it, or Control-click | Right-click it | Not yet |

These only work while typing pinyin. See [Glosses beside candidates](../learning/translation.md#Committing-the-gloss-directly) and [Typing habits](../personalize/habits.md#Candidate-right-click-menu).

## AI services

All of these require AI services to be turned on first; see [AI services](../cloud/index.md).

| Action | macOS | Windows | Linux |
|---|---|---|---|
| Translate the text selected in an app | `⌃⌥T` | `Ctrl + Alt + T` | `Alt + Shift + T` |
| Translation result: replace the selection | `Enter` / `Space` / `1` | Same | Same |
| Translation result: keep the original | `Esc` | `Esc` | `Esc` |
| Ask for AI candidates manually while typing pinyin | `⌃⌥J` | `Ctrl + Alt + J` | `Ctrl + Alt + J` |
| Open the Translate group of the symbol panel when not typing | `⌃⌥Y` | `Ctrl + Alt + Y` | — |
| Ask about a character | `u`, then type pinyin | Same | Same |

## Prefixes

| Input | Result |
|---|---|
| `rq` / `sj` / `xq` / `jq` / `jr` | Date / time / weekday / solar terms / festivals |
| `v` + expression, number or date | Calculation result, Chinese numerals and amounts, Chinese date |
| `u` + hexadecimal | The character with that code point |
| `u` + pinyin | Ask about a character (requires AI services) |

These are the same on all three platforms; details in [Dates, calculations and special characters](../input/shortcuts.md). With double pinyin and mixed input, `v` and `u` become `Shift + V` and `Shift + U`; either prefix can be turned off in 设置 → 快捷键 (Settings → Shortcuts). The calendar shortcuts are not used with double pinyin or Zhuyin and can be turned off too.
