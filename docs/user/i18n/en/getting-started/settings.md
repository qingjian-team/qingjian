---
title: The settings window
order: 4
description: "How to open Settings, search and the notes under settings, what each of the 13 pages controls, plus the macOS input menu and the legacy settings."
---

The settings window is currently in Chinese only. On this site, its labels are written in Chinese with an English translation in parentheses, so you can match them to what you see.

## Opening Settings

- **macOS**: 设置… (Settings…) in the input method menu (the 中 / 英 item in the menu bar, or Qingjian's entries in the system input source menu).
- **Windows**: 青简设置 (Qingjian Settings) in the Start menu, or the ⚙ on the floating status bar.
- **Linux**: 青简设置 (Qingjian Settings) in the application menu.

Changes take effect immediately: there's no Save button and no need to switch input methods again.

The search box at the top left finds settings by name, option text or words in their descriptions; for example, searching 英语 (English) finds 译文 (Gloss). Clicking a result (or pressing `Enter` for the first one) jumps to its page and marks the setting; `Esc` clears the search.
Settings that need explaining have a short note. On macOS and Windows it sits on the line below the heading, and the 了解更多… (Learn More…) link at its end (了解详细信息, Learn more, on Windows) opens the matching section of this documentation; on Linux the note is behind the ⓘ next to the heading, shown when you hover over it, and clicking the ⓘ opens the matching section.

Settings that exist only on some platforms are hidden on the others; settings that depend on another setting (for example, fonts only apply to Qingjian's own renderer) are greyed out.

## What each page controls

| Page | Contents | Details |
|---|---|---|
| 输入 (Input) | Pinyin scheme (full pinyin, double pinyin, Zhuyin), shape-based input (Wubi), picking in steps, key hints, fuzzy pinyin, auxiliary code | [Pinyin schemes and fuzzy pinyin](../input/fuzzy-and-shuangpin.md), [Wubi and mixed input](../input/wubi.md), [Auxiliary code](../input/aux-code.md) |
| 候选 (Candidates) | Candidates per page, numpad digits (Windows), learning language, part of speech, Traditional Chinese, pinyin with tones, emoji and symbols, learning your habits, local sentence model, English words | [Glosses beside candidates](../learning/translation.md), [Traditional Chinese output](../input/traditional.md), [Sentences, abbreviations and correction](../input/sentence.md) |
| 输入法切换 (Input Method Switching) | English mode, switch key, default mode, remembering per app, English candidates, punctuation, automatic spaces, floating status bar | [Chinese and English](../input/english-mode.md), [Punctuation, symbols and emoji](../input/punctuation.md) |
| 外观 (Appearance) | Theme, light/dark, horizontal/vertical layout, pinyin position, fonts and sizes, animation | [Appearance and themes](../personalize/appearance.md) |
| 快捷键 (Shortcuts) | Paging keys, highlight keys, prefix letters, modifiers for glosses, shortcuts for translation and AI suggestions | [Changing keys](../personalize/keys-settings.md) |
| 自定义短语 (Custom phrases) | Fixed phrases for input codes | [Custom phrases](../personalize/phrases.md) |
| 词库 (Dictionaries) | Turning bundled dictionaries on and off, importing your own | [Dictionaries](../personalize/dictionaries.md) |
| 云服务 (Cloud services) | Turning AI services on, the provider, each AI feature | [AI services](../cloud/index.md) |
| 统计 (Statistics) | Amount typed, speed, vocabulary progress, AI usage | [Statistics](../learning/statistics.md) |
| 生词本 (Vocabulary book) | Timeline and word list, export, clear | [Vocabulary book](../learning/vocabulary.md) |
| 实验功能 (Experimental features) | Qingjian Clipboard's switch, shortcut, direction, history limit, pausing, apps not to record and clearing history (macOS, Windows); download and turn on local sentence models: Zhiyi and Hanzhang Tongbian | [Sentences, abbreviations and correction](../input/sentence.md#Experimental-features) |
| 高级 (Advanced) | Configuration file, logs, input log | [Privacy](../help/privacy.md), [Editing the configuration file](../advanced/config-file.md) |
| 关于 (About) | Version, update check, [downloading and installing new versions](install.md#Upgrading), licenses, data sources, privacy notes | [Privacy](../help/privacy.md#Checking-for-updates) |

## The input method menu (macOS)

Click the 中 / 英 item in the menu bar to open it: the cloud suggestions switch, the fuzzy pinyin submenu, the symbol panel (opens at the cursor), Settings, legacy Settings, Open Log Folder and the version number. New versions are also announced here; clicking opens the About page in Settings.

## The taskbar icon (Windows)

Right-click the 中 / 英 icon on the taskbar: switch to Chinese / English, full-width punctuation, show or hide the floating status bar, open the symbol panel, open Settings or legacy Settings. New versions are also announced here; clicking opens the About page in Settings.

## Legacy settings

This version keeps the old settings window as a fallback; if the new one won't open or a setting doesn't take effect, use the old one: 旧版设置… (Legacy Settings…) in the macOS input method menu; 旧版设置… in the Windows taskbar icon's right-click menu, or 青简旧版设置 (Qingjian Legacy Settings) in the Start menu.
Both change the same settings. The legacy settings will be removed in a later version; if you find you need them, please [report it](../help/feedback.md).
