---
title: Punctuation, symbols and emoji
order: 3
description: "Chinese punctuation and switching between full-width and half-width, the two ways punctuation behaves while typing pinyin, the symbol panel, and the emoji, kaomoji and symbols that follow candidates."
---

## Chinese punctuation

When you're not typing pinyin, typing `, . ? ! : ; ( ) [ ] { } < > \ ^ _ $ ~` in Chinese mode gives full-width punctuation; `{` `}` give the corner brackets 「」, `` ` `` gives the interpunct ·, and `"` `'` alternate between opening and closing quotes. A `.` right after a digit stays half-width by default (`3.14`).

### Full-width and half-width

- 中文标点 (Chinese punctuation) in 设置 → 输入法切换 (Settings → Input Method Switching) can be set to half-width; letters and digits aren't affected.
- To keep only a few symbols half-width (say the backtick `` ` `` for code), write them together in 保持半角的符号 (Keep these half-width) on the same page; other punctuation still turns full-width. Available on Windows, macOS and Linux.
- To get 。 right after a digit, turn off 数字后的句点保持半角 (Keep periods after digits half-width) on the same page (on by default). Even when it's on, `.` gives 。 once there's a space or line break after the digit or you've moved the cursor with the arrow keys. The point on the numeric keypad is always half-width.
- On Windows and Linux, English mode has its own 英文标点 (English punctuation), half-width by default; on macOS, English mode is always half-width.
- On Windows, clicking the ，。 cell on the floating status bar switches full-width / half-width for the current mode at any time.
- On macOS and Windows you can enable `Ctrl + .` (`⌃ + .` on macOS) under 设置 → 快捷键 (Settings → Shortcuts) to switch full-width / half-width for the current mode. It's off by default so it doesn't take over the app's own shortcut.

### Paired punctuation

Typing an opening bracket, quote or title mark also adds the closing one, with the cursor in between: `(` gives （|）, `<` gives 《|》, `"` gives “|”.

- When you finish typing inside and type the closing mark right away, it steps over the one that was added instead of adding another.
- Pressing Backspace right after the pair is added, before typing anything inside, deletes both; in apps that don't expose the text around the cursor, this only happens within 2 seconds of the pair being added.
- Once you move the cursor yourself or click elsewhere, closing marks are inserted as usual.
- This covers brackets （） 【】 〔〕 ［］ ｛｝ 〖〗, corner quotes 「」 『』, title marks 《》 〈〉 ＜＞ and curly quotes “” ‘’ 〝〞; 「」 『』 in Japanese mode are closed too. On Android, tapping a paired mark in the symbol panel auto-closes it as well.
- 成对符号自动补全 (Auto-close paired punctuation) in 设置 → 输入法切换 (Settings → Input Method Switching) is the master switch covering Chinese and Japanese modes; it's on by default on Windows and Android and off on macOS. 英文模式也补全 (Also in English mode) covers half-width ( ) [ ] { } and " in English mode and is off by default (disabled when the master switch is off): code editors and browser address bars already do this, and doing it twice leaves an extra mark. The single quote ' and < aren't paired (apostrophes in don't, comparison signs).
- Available on macOS, Windows and Android for now.
- On macOS you need to give Qingjian permission first, see [Permission for paired punctuation on macOS](#Permission-for-paired-punctuation-on-macOS); without it only the opening mark is inserted.

### Permission for paired punctuation on macOS

After adding the closing mark, Qingjian presses ← for you to move the cursor back between the pair, so the system has to allow it to control other apps. The permission prompt appears when you turn on 成对符号自动补全 (Auto-close paired punctuation). To change it later, find Qingjian in System Settings.

On macOS 27.3 and later, go to System Settings → Privacy & Security → System & App Protection Override. There are two choices:

| Option | Qingjian can control | Paired punctuation |
|---|---|---|
| Override System Protections | Every app | Closed everywhere |
| Choose Apps | Only the apps you add | Closed in those apps; other apps get just the opening mark |

With Choose Apps, an app you add starts as Ask First. Change it to Always, or pairs won't be closed there.

On earlier versions, turn on Qingjian under System Settings → Privacy & Security → Accessibility. It applies to every app.

## Typing punctuation while typing pinyin

Typing punctuation halfway through some pinyin has one of two effects, set by 标点先上屏候选 (Punctuation commits the candidate first) in 设置 → 输入法切换 (Settings → Input Method Switching):

- **Off (default)**: you enter **direct English input**: the pinyin and everything typed after it are shown as typed, and `Space` / `Enter` commit them as typed. In Chinese mode you can type strings with symbols such as `no-way` or `gpt-6` directly.
- **On**: punctuation that turns full-width (`,` `.` `?` `!` and so on, except paging keys) first commits the highlighted candidate and then adds the full-width punctuation: type `nihao,` in one go to get 你好，.

Either way:

- `'` is the syllable separator (`xi'an`).
- Symbols that don't turn full-width (`-` `/` `@`) always enter direct English input.
- Typing an email: after `qingjian@` the candidates list full addresses at common providers (qq.com, 163.com, gmail.com…); type `g` and only gmail.com is left. Move the highlight onto an address with the arrow keys and press `Space`, or click it, to enter that address without a trailing space; `Enter` still enters what you typed.
- To follow a candidate with half-width punctuation, switch to English mode first, or set Chinese punctuation to half-width.
- If you've chosen a pair of punctuation keys as paging keys (such as `,` `.`), those two keys page while you type pinyin; see [Changing keys](../personalize/keys-settings.md#Paging-keys).
- After paging with `,` `.`, if you **continue typing pinyin** instead of picking a candidate, the punctuation pressed while paging is kept in the composition: type `ceshi`, press `.`, then type `ceshi` to see `ceshi.ceshi` underlined, and press Space to commit it as typed (same as the native Windows IME). If you pick a candidate with Space or a digit after paging, the punctuation is only a paging key. This is **off by default** so existing punctuation-paging behavior is unchanged; on Windows turn on 设置 → 输入法切换 → 标点 → 翻页标点留在组句里, or set `[general] page_punct_inline = true` in the configuration file.

## Symbol panel

macOS and Windows have a symbol panel. Press `↑` after typing (while the highlight is still on the first candidate and hasn't moved) to open it. When you're not typing: on macOS, choose 符号面板… (Symbol panel…) in the input method menu in the menu bar;
on Windows, click the 符 cell on the floating status bar, or right-click the 中 / 英 icon on the taskbar and choose 符号面板…. The panel appears next to the mouse (without the Search group in this case). It has these groups:

- **Translate**: present when AI services are on. Pressing `↑` while typing lands on this group: type a sentence in the box and the translation appears at the cursor in the app; see [Translating in the symbol panel](../cloud/question-and-translate.md#Translating-in-the-symbol-panel). Press `Tab` to get to the Search group.
- **Search**: uses the pinyin you just typed as the search term: `ku` gives 😢 😭 (T_T), `jiantou` gives every arrow, `alpha` gives α. The group is absent when nothing is found.
- **Symbols**: common, Chinese and English punctuation, math, arrows, Greek letters, numbering, circled ideographs, currency and units, fractions, superscripts and subscripts, decorative, geometric and box drawing, Hanyu Pinyin (with tones), Zhuyin, hiragana, katakana, IPA, Latin letters, vertical punctuation, full-width letters, mathematical letters.
- **Emoji**: common emoji, kaomoji, and all emoji grouped by category (smileys, people, animals and nature, food, travel and places, activities, objects, symbols, flags).

`Tab` switches group, `[` `]` switch category, arrow keys move, the mouse wheel or trackpad scrolls a row at a time, and `Space` / `Enter` or a double-click commits; the pinyin you just typed is cleared after committing. `Esc` or the ✕ at the top right returns to the candidates.
The bottom row shows the Chinese name of the highlighted item (😂 笑哭了, € 欧元符号). The panel follows the current theme. Emoji that are too new can't be displayed on older systems, so the panel only goes up to Emoji 15.1.

## Emoji, kaomoji and symbols after candidates

When one of the first few candidates has a matching emoji, kaomoji or symbol, it follows right after that word, labelled with the word on its right:

| Input | Candidates |
|---|---|
| `ku` | 哭 😢 😭 (T_T) |
| `xiaosi` | 笑死 🤣 |
| `yuedengyu` | 约等于 ≈ |
| `du` | 度 ° |
| `dayu` / `xiaoyu` / `wenhao` | 大于 >, 小于 <, 问号 ？ |
| `xuhaosan` / `kuohaosan` / `xiabiaoer` | 序号三 ③, 括号三 ⑶, 下标二 ₂ |
| `sheshidu` / `erfenzhiyi` / `meiyuan` | 摄氏度 ℃, 二分之一 ½, 美元 $ |
| `alpha` (English candidate) | alpha α |
| `delta` (English candidate) | delta δ Δ |
| `smile` in English mode | smile 🙂 😊 |

After the same word they come in the order emoji, kaomoji, symbols. Each has its own limit: under emoji, 颜文字 (Kaomoji) and 符号 (Symbols) in 设置 → 候选 (Settings → Candidates), choose not to show them or to show at most 1–3 (by default 3 emoji and 1 each of kaomoji and symbols). On Android, choose under 输入 → 候选后面 (Input → After candidates) in the Qingjian app.
When you type just the reading of a number from one to ten (`yi`, `er`, `shi`), ① to ⑩ takes the ninth place, so the homophones in front of it stay where they are. It doesn't appear when the number itself isn't among the first eight, or on the nine-key keyboard. Turning symbols off turns this off too.

Committing these candidates isn't recorded as a typing habit.
