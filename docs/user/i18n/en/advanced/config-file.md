---
title: Editing the configuration file
order: 1
description: "All of Qingjian's settings live in one text configuration file: where it is and how to open it, how changes take effect, what happens when it contains a mistake, how its entries map to the settings window, and common entries on Linux."
---

Anything you can change in the settings window doesn't require touching the configuration file. This page is for people who want to edit the configuration file directly, or need options the settings window doesn't have.

## Location and opening

All settings are kept in one TOML text file, `config.toml`, with a note for every entry:

- **macOS**: `~/Library/Application Support/Qingjian/config.toml`
- **Windows**: `%APPDATA%\Qingjian\config.toml`
- **Linux**: `~/.config/qingjian/config.toml` (under `qingjian/` in `XDG_CONFIG_HOME` if that's set)

在编辑器中打开 (Open in editor) under 设置 → 高级 → 配置文件 (Settings → Advanced → Configuration file) opens it directly, and 打开数据目录 (Open data folder) opens the folder it's in.

## How changes take effect

- Changes take effect within a second of saving, with no need to switch input methods again. On Linux, `preedit` and `input_log` under `[general]` are the exception: restart Qingjian after changing them.
- If the file contains a mistake, the last valid settings stay in use and the input method keeps running; on macOS the input method menu shows an extra grey line describing the error. Fix it as described and save.
- Custom phrases are stored in `custom-phrases.tsv` in the same folder; any `[[custom_phrases]]` you write in the configuration file are moved there once read. Blocked words are likewise stored in `blocked-words.tsv`.
- A mistake in one custom phrase (a weight outside 1–999, content that isn't text, the same code and content as an earlier entry and so on) skips only that phrase; the rest still apply, and the runtime log notes which entry was skipped and why. When you save phrases in the settings window, skipped entries are left in the file as they are.
- Each section (such as `[general]`) is written only once; put the entries you want to change under the existing section.

## Entries and the settings window

| Entry | Settings window | Notes |
|---|---|---|
| `[general] scheme` | 输入 → 拼音 (Input → Pinyin) | `pinyin` (full pinyin), `xiaohe`, `ziranma`, `microsoft`, `sogou`, `abc`, `xiaolang`, `shoudao`, `jiajia`, `ziguang`, `zhuyin`, or the folder name of a custom scheme |
| `[general] hold_selections` | 输入 → 整段确认后上屏 (Input → Commit split selections together) | `true` / `false` |
| `[general] u_mode_stroke_hint` | 问字（`u` 模式）→ 候选旁的笔顺提示 (Character lookup (`u` mode) → Stroke-order hint next to candidates) | `true` / `false`, default `true`: while a character is looked up by stroke order and one stroke is off, the small line next to the candidate spells out that character's standard stroke order so you can see which stroke was wrong; off hides that line |
| `[fuzzy]` section | 输入 → 模糊音 (Input → Fuzzy pinyin) | The ten built-in pairs `z_zh` … `eng_ong` are each `true` / `false`; `custom` lists your own rules, e.g. `["ian=iang", "fa=hua"]`, and `custom_off` lists the ones turned off; see [Custom rules](../input/fuzzy-and-shuangpin.md#Custom-rules) |
| `[auto_phrase] enabled` | Input → Automatic Wubi phrases → Learn new Wubi phrases automatically | `true` (default) / `false`; only controls consecutive Wubi learning, without affecting Pinyin, Shuangpin, existing words or frequency learning |
| `[auto_phrase] max_chars` | Input → Automatic Wubi phrases → Maximum phrase length | 2–10 Chinese characters for Wubi phrases, default 4; out-of-range values are clamped; code length is unchanged and Pinyin/Shuangpin phrase memory is unaffected |
| `[aux_code] enabled`, `scheme` | 输入 → 辅码 (Input → Auxiliary code) | `scheme` is the code table's file name or the scheme's folder name; the bundled stroke code is `stroke` and first component is `first-component` |
| `[general] aux_code_mode` | 输入 → 辅码模式 (Input → Auxiliary code mode) | `trigger` (default) or `direct` (Wanxiang-style direct auxiliary code for shuangpin; full pinyin falls back to `trigger`) |
| `[general] aux_code_gather_key` | 输入 → 聚拢键 (Input → Gather key) | Key pressed after 4 shuangpin keys to lock a 2+2 character in direct mode, default `"/"` |
| `[general] calendar_shortcuts` | 快捷键 → 日历快捷缩写 (Shortcuts → Calendar shortcuts) | `true` (default) / `false`: whether `rq`, `sj`, `xq`, `jq` and `jr` bring up dates, times, weekdays, solar terms and festivals |
| `[shortcut] expression`, `question` | 快捷键 → 表达式、问字 (Shortcuts → Expressions, Character lookup) | `"v"`, `"u"` or `"i"`, not the same; `""` turns it off |
| `[general] v_mode_clipboard_cb` | 快捷键 → v 模式用系统剪贴板作参数 (Shortcuts → Use system clipboard in v mode) | `true` / `false`, default `false`: with it on, the `cb` in `vstat;cb`, `vcol;cb`, `vtrans;sort;cb` becomes the current text of the system clipboard (newlines, spaces, semicolons, commas and tabs split the arguments); off leaves `cb` as an ordinary argument |
| `[general] aux_code_keep_empty` | 输入 → 码删空后留在辅码 (Input → Stay in auxiliary code when empty) | `false` leaves as soon as the code is empty |
| `[general] traditional_variant` | 候选 → 输出字形 (Candidates → Output characters) | `off`, `taiwan`, `hongkong`, `standard`; `traditional = true` from 0.2.1 and earlier is read as `taiwan` |
| `[general] emoji`, `kaomoji`, `symbols` | 候选 → emoji / 颜文字 / 符号 (Candidates → emoji / Kaomoji / Symbols) | `0`–`3`, default 3 / 1 / 1; the older `emoji = true / false` means 3 / 0 |
| `[general] learning` | 候选 → 学习输入习惯 (Candidates → Learn typing habits) | `true` / `false` |
| `[general] vocabulary` | 生词本 → 记录生词本 (Vocabulary book → Record to vocabulary book) | `true` (default) / `false`: off stops recording new words; glosses still show beside candidates |
| `[general] learning_language` | 候选 → 译文 (Candidates → Gloss) | `off` hides glosses |
| `[general] english_in_chinese` | 候选 → 打拼音时也给英文词 (Candidates → English words while typing pinyin) | `true` / `false` |
| `[general] english_max_in_chinese` | 候选 → 英文候选最多几个 (Candidates → Maximum English candidates) | `1`–`4`, default `4` |
| `[general] english_min_position` | 候选 → 英文词从第几位排 (Candidates → Start English words at position) | `1`–`9`, default `1` (no limit) |
| `[general] candidate_diff_highlight` | 外观 → 候选差异字高亮 (Appearance → Highlight differing characters) | `true` (default) / `false`; colours differing characters in 4+ character choices; off shows every candidate in one colour (macOS, Windows, Qingjian renderer) |
| `[model] enabled` | 候选 → 本地整句模型 (Candidates → Local sentence model) | `true` / `false` (default) |
| `[model] name`, `zhiyi_model`, `zhiyi_tier` | 实验功能 (Experimental features) → which model, Zhiyi tier, Zhiyi performance mode | `name`: `tongbian` (default), `zhiyi`; if the chosen model isn't downloaded, no model is used (an old `zhiwei` reads as `tongbian`). `zhiyi_model`: `zhiyi-feather` (Zhiyi Feather, recommended), `zhiyi-flash` (Zhiyi Flash), `zhiyi-pumpkin` (Zhiyi Pumpkin); legacy `zhiyi` (1.4V2-Long-L12, deprecated) remains compatible. `zhiyi_tier`: `auto` (macOS: `accurate` on AC, `balanced` on battery, `saver` in Low Power Mode; falls back to `balanced` on other platforms), `saver`, `balanced` (default), `accurate` |
| `[model] context_memory_seconds` | Configuration file only | When an app doesn't share the text before the cursor, how long what you just typed counts as context; default 60, 0 means always |
| `[general] english_mode` | 输入法切换 → 英文模式 (Input Method Switching → English mode) | `false` keeps it in Chinese |
| `[shortcut] switch_mode` | 输入法切换 → 切换键 (Input Method Switching → Switch key) | A list, such as `["shift", "control"]` |
| `[general] mode_hint_at_caret` | Input Method Switching → Show mode changes at the caret (macOS) | `true` / `false`, off by default |
| `[general] default_english`, `remember_mode_per_app` | 输入法切换 → 默认英文模式, 按应用记住中英模式 (Input Method Switching → Start in English mode, Remember mode per app) | `true` / `false` |
| `[general] shift_letter` | 输入法切换 → Shift + 字母 (Input Method Switching → Shift + letter) | `passthrough` (to the app, default) or `compose` (join the input) |
| `[general] zero_initial_abbreviation` | 输入 → 零声母简写 (Input → Zero-initial abbreviations) | `true` / `false` (default off). 全拼下零声母音节用一个字母代表 (In full pinyin a zero-initial syllable may be typed with one letter): `aquan` 出「安全」、`e'liao` 出「饵料」. Off, segmentation is exactly as without this option |
| `[general] half_width_period_after_digit` | 输入法切换 → 数字后的句点保持半角 (Input Method Switching → Keep periods after digits half-width) | `true` (default) / `false`; when off, `.` after a digit gives 。 too |
| `[general] punct_commits` | 输入法切换 → 标点先上屏候选 (Input Method Switching → Punctuation commits the candidate first) | `true` / `false` |
| `[general] page_punct_inline` | 输入法切换 → 翻页标点留在组句里 (Input Method Switching → Keep page-key punctuation in composition) | `false` (default; paging keys only page) / `true` (keep punctuation in the composition when continuing to type after paging, same as the native Windows IME); Windows only |
| `[general] preedit` | 外观 → 拼音显示位置 (Appearance → Pinyin position) | `both`, `inline`, `window` |
| `[general] grid_page_keys_by_row` | 外观 → 矩阵展开后翻页键逐行移动（不翻整屏） (Appearance → Page keys step one row at a time when expanded) | `true` / `false` (default); once the horizontal grid is expanded, paging keys move one row at a time instead of turning a whole screen (macOS, Windows) |
| `[general] page_keys` | 快捷键 → 翻页键 (Shortcuts → Paging keys) | `"[]"`, `",."`, `"-="` |
| `[shortcut] extra_page_keys` | 快捷键 → 额外翻页键 (Shortcuts → Extra paging keys) | A list, such as `["[]", ",.", "-="]`; empty by default |
| `[shortcut] highlight_keys` | 快捷键 → 高亮移动键 (Shortcuts → Highlight keys) | Up/down or left/right |
| `[shortcut] toggle_punctuation` | 快捷键 → Ctrl + . 切换全半角标点 (Shortcuts → Ctrl + . switches punctuation width) | An empty string turns it off, `"ctrl+."` is Ctrl + full stop; modifiers plus a letter, digit or full stop also work, such as `"ctrl+shift+."` |
| `[shortcut] next_word` | 快捷键 → 按词跳快捷键 (Shortcuts → Next-word key) | While typing a long sentence, press it to keep the first word of the top sentence and list choices for the next word; Backspace undoes it. Default `"ctrl+v"`, an empty string turns it off; modifiers plus a letter or digit also work. It is only taken while you are typing, so it still passes through to the app otherwise. macOS and Windows |
| `[shortcut] delete_syllable` | 快捷键 → 删除音节快捷键 (Shortcuts → Delete syllable shortcut) | Delete backward as with `⌥ + Backspace` while composing, e.g. `"ctrl+w"`. Empty by default (off). macOS only |
| `[shortcut] cancel_composition` | 快捷键 → 清空组句快捷键 (Shortcuts → Cancel composition shortcut) | Cancel the entire composition, including selected words and auxiliary codes, e.g. `"ctrl+u"`. Empty by default (off). If both shortcuts are the same, the delete action takes priority. macOS only |
| `[shortcut] syllable_jump` | 快捷键 → 按音节首字母跳光标 (Shortcuts → Jump to syllable by initial) | `true` (default) / `false`; while typing pinyin, press `Ctrl + letter` (`⌃ + letter` on macOS) to jump the cursor before a matching syllable and cycle on repeated presses. Configured shortcuts take priority, and unmatched keys pass through to the app. macOS and Windows |
| `[shortcut] pick_char` | 快捷键 → 以词定字 (Shortcuts → Pick one character from candidate) | Key combination (such as `"ctrl+e"`), empty by default (off); commits the first character of the highlighted candidate, or the last with `Shift`, ending that word's pinyin; cannot share a key with the paging keys. Windows and Linux |
| `[shortcut] single_chars` | 快捷键 → 单字模式快捷键 (Shortcuts → Single-character mode) | While typing pinyin, press it to list only single characters; press again to go back, and normal candidates return after you commit. Default `"ctrl+d"`, an empty string turns it off; modifiers plus a letter or digit also work. It is only taken while you are typing. Windows only |
| `[shortcut] toggle_traditional` | 快捷键 → Ctrl + Shift + F 切换简繁输出 (Shortcuts → Ctrl + Shift + F switches Simplified/Traditional) | An empty string turns it off (default), `"ctrl+shift+f"` is Ctrl + Shift + F; modifiers plus a letter or digit also work. Windows only |
| `[clipboard] enabled`, `edge` | 实验功能 (Experimental features) → Qingjian Clipboard | `enabled` defaults to `false`. `edge`: `top`, `bottom` (default), `left`, `right` |
| `[clipboard] history_limit` | 实验功能 (Experimental features) → Keep up to | Default `1000`; the oldest items go first. Lowering it deletes them right away |
| `[clipboard] paused`, `excluded_apps` | 实验功能 (Experimental features) → Pause recording, Don't record these apps | `paused` defaults to `false`. `excluded_apps` lists app names, case-insensitive; the default is common password managers |
| `[clipboard] sync_enabled`, `sync_neon` | 实验功能 (Experimental features) → Local network sync, Neon glow while syncing | `sync_enabled` defaults to `false`, `sync_neon` to `true` |
| `[clipboard] device_name` | Clipboard panel → Devices → Name of this device | An empty string uses the random default name |
| `[shortcut] clipboard` | 实验功能 (Experimental features) → Open clipboard | Default `"ctrl+alt+v"` on Windows, `"cmd+shift+v"` on macOS; at least two modifier keys (macOS, Windows) |
| `[shortcut] translate_selection` | 快捷键 → 翻译选中文字 (Shortcuts → Translate selected text) | Such as `"alt+shift+t"` |
| `[shortcut] predict` | 快捷键 → 按需 AI 联想 (Shortcuts → On-demand AI suggestions) | The full key combination; the settings window only changes the modifiers |
| The `[predict]` section | 云服务 (Cloud services) | See below |
| `[general] input_log` | 高级 → 记录输入日志 (Advanced → Record input log) | `true` / `false` |

### The app list for English candidates

Which apps get candidates in English mode is decided by the list in the `apps` part of the configuration file (when 设置 → 输入法切换 → 只在写字的应用里给 (Settings → Input Method Switching → Only in writing apps) is on). Each entry in the list has a note; add or remove apps as described.

## AI services

The `[predict]` section corresponds to 设置 → 云服务 (Settings → Cloud services):

```toml
[predict]
enabled = true
base_url = "https://api.deepseek.com"
model = "deepseek-v4-flash"
api_key = "your API key"
```

- `automatic`: automatic suggestions; with `false`, requests are made only when you press the on-demand suggestion key combination.
- `debounce_ms`: pause before request, default 300. `min_interval_ms`: minimum interval between requests, default 3000.
- `slots`: how many slots at the end of the first page AI candidates take, 0 to 4.
- A key entered in the settings window is stored separately in `.env` in the data folder, not in `config.toml`. On Linux you can also set the `QINGJIAN_API_KEY` environment variable before starting Qingjian.
- Changing the switch, address, model or key switches over automatically and cancels old requests.

If a Linux configuration upgraded from an earlier version still has the old translation shortcut, change it to `translate_selection = "alt+shift+t"` and save; installing updates doesn't overwrite settings you've written.

## Linux

Linux has the Qingjian settings app, and you can also edit the configuration file directly. A few common entries:

- Double pinyin: `scheme = "xiaohe"` under `[general]`.
- Traditional Chinese: `traditional_variant = "taiwan"` under `[general]`; configurations upgraded from 0.2.1 or earlier don't have this line, so add it under `[general]`.
- Paging keys: `page_keys = "-="` under `[general]`. Changing Fcitx5's global candidate paging hotkeys doesn't replace it.
- No glosses: `learning_language = "off"` under `[general]`.
- No input records at all (for example when Fcitx4 can't recognize private input fields): `input_log = false` and `learning = false` under `[general]`, then restart Qingjian.

```toml
[general]
scheme = "xiaohe"
page_keys = "-="
```
