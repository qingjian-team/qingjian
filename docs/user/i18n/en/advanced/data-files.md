---
title: Data files and logs
order: 2
description: "Where Qingjian's data folder is, what each file records, moving to another computer, where the runtime logs are, and using your own local sentence model."
---

What Qingjian records is summarized in [Privacy](../help/privacy.md#What-it-records-on-your-device); this page lists the actual files.

## Data files

Where the data folder is:

- **macOS**: `~/Library/Application Support/Qingjian/` (in Finder, press `⇧⌘G` and enter this path).
- **Windows**: `%APPDATA%\Qingjian` (type this path straight into the File Explorer address bar); downloaded dictionaries, models and caches are in `%LOCALAPPDATA%\Qingjian`.
- **Linux**: `~/.local/share/qingjian`; the configuration file is in `~/.config/qingjian/`. If `XDG_DATA_HOME` / `XDG_CONFIG_HOME` are set, `qingjian` under them is used.

打开数据目录 (Open data folder) under 设置 → 高级 (Settings → Advanced) opens it directly. Inside, things are sorted into folders by what they are; only the configuration stays at the top. The files are all plain text and can be opened any time.

At the top:

| File | Contents | Includes what you typed |
|---|---|---|
| `config.toml` | Settings; see [Editing the configuration file](config-file.md) | No |
| `blocked-words.tsv` | Blocked words; see [Blocked words](../personalize/dictionaries.md#Blocked-words) | Words you blocked |
| `custom-phrases.tsv` | Custom phrases; see [Custom phrases](../personalize/phrases.md) | Phrases you entered |
| `chinese-gloss.tsv` | Chinese glosses you imported or entered; see [Chinese glosses](../learning/translation.md#Chinese-glosses) | Words and glosses you entered |
| `.env` | The AI service key, only once you've entered one; readable only by your user account | No |

`learning/`: what the input method has learned from your typing.

| File | Contents | Includes what you typed |
|---|---|---|
| `user.tsv` | How many times each word was picked | Words you picked |
| `user-words.tsv` | Words you created and AI candidates you picked | Words you picked |
| `user-code-words.tsv` | Automatic code phrases by scheme (scheme key, word, code) | Consecutive words and codes |
| `user-choices.tsv` | Words picked for a given stretch of pinyin | Pinyin and words you picked |
| `user-demoted.tsv` | Words demoted from the candidate right-click menu (which letters, which word, how many times) | Pinyin and words |
| `user-cloud-blocked.tsv` | Deleted cloud suggestions, which cloud suggestions no longer offer | Words and sentences |
| `user-days.tsv` and other `*-days.tsv` | Last-used or recorded dates for the tables above (frequencies, English words, typos, demoted words, dismissed cloud suggestions) | No |
| `user-english.tsv` | English words committed as typed | English words |
| `user-typos.tsv` | Spelling corrections you accepted (what you typed and what you meant) | Pinyin syllables |
| `user-ngram.tsv` | Which words follow which | Words typed in sequence |
| `user-glossary-<language>.tsv` | Glosses filled in by AI or edited by you | Words and glosses |

`records/`: statistics and records.

| File | Contents | Includes what you typed |
|---|---|---|
| `vocab-log.tsv` | The vocabulary book timeline: one line per commit of Chinese with a gloss (time, Chinese, gloss, reading) | Chinese and translations |
| `user-vocab.tsv` | The vocabulary book word list: how often each gloss was seen / committed / output, the latest Chinese and example sentence, and whether it's marked as known | Glosses, Chinese and example sentences |
| `usage-hourly.tsv` | Hourly counts of characters, words, commits, first choices, keystrokes and typing time — numbers only | No |
| `usage.tsv` | Daily typing statistics from before 0.2.2; read only, no longer written | No |
| `panel-usage.tsv` | How often each item in the symbol panel was used | No |
| `api-usage.json`, `api-usage-hourly.tsv` | AI service request counts and tokens — numbers only | No |
| `input-log.jsonl` | The input log; see [Privacy](../help/privacy.md#Input-log) | Keystrokes and committed text |

`custom/`: what you've imported or made yourself.

| Folder | Contents |
|---|---|
| `dicts/` | Imported dictionaries; removed ones are in `dicts/removed/` |
| `code_dicts/` | Imported shape-based dictionaries such as Wubi |
| `codes/` | Imported auxiliary code tables |
| `schemes/` | Custom double pinyin, shape-based and auxiliary code schemes; see [Custom schemes and code tables](custom-schemes.md) |
| `themes/` | Downloaded, imported and custom themes; see [Custom themes](custom-themes.md) |

`downloads/`: what you've downloaded in Settings (under `%LOCALAPPDATA%\Qingjian` on Windows).

| Folder | Contents |
|---|---|
| `dicts/` | Downloaded dictionaries; removed ones are in `dicts/removed/` |
| `glossaries/` | Downloaded glossaries |
| `models/` | Local sentence models, downloaded or added by you; see below |

`cache/`: safe to delete; recreated when needed (under `%LOCALAPPDATA%\Qingjian` on Windows).

| File | Contents |
|---|---|
| `dict-index.json` | The list of downloadable dictionaries fetched last time |
| `theme-index.json` | The list of downloadable themes fetched last time |
| `theme-images/` | Theme covers and pictures you've viewed |
| `update.json` | When updates were last checked and the new version found |
| `updates/` | The installer downloaded from Settings; deleted after it's installed |

`clipboard/` holds the Qingjian Clipboard history and device sync data; see [Clipboard sync](../personalize/clipboard-sync.md).

These files are replaced whole each time, so even if the input method crashes it never leaves a half-written file. Earlier versions kept them all loose in the data folder; after upgrading they're moved into the folders above the first time Qingjian starts. Once moved, going back to an older version means it won't find them.

To start your typing habits over, click 全部清空… (Clear All…) under 设置 → 词库与短语 → 输入习惯 (Settings → Dictionaries & Phrases → Typing Habits) — no need to delete files manually, and a running input method clears its in-memory habits as well. Clear the vocabulary book on the 生词本 (Vocabulary book) page in Settings.

## Moving to another computer

导入、导出设置 (Import, export settings) under 设置 → 高级 (Settings → Advanced) saves your settings as a `.toml` file to import on the other computer:

- The exported file leaves out custom phrases and blocked words (imported and exported separately under 词库与短语 → 自定义短语 and 屏蔽词), typing habits (which can be exported as `.qjz` under 词库与短语 → 输入习惯), the AI service key and the floating status bar's position on screen; importing keeps this computer's own values for those.
- Importing replaces the rest of the settings, and first saves the old configuration as `config.before-import.toml` in the same folder so you can copy it back. If the file's settings can't be read, nothing changes.
- Export typing habits (including your own words) as `.qjz` under 词库与短语 → 输入习惯 and import the file on the same page on the other computer; it merges with what is already there.
- Imported dictionaries, the vocabulary book, statistics and other data files aren't included; to move everything, fully quit Qingjian on both computers and copy the whole data folder (between the same version).

## Runtime logs

- **macOS**: `~/Library/Logs/Qingjian/`; the input method's logs are "qingjian.log.date" and the settings window's are "qingjian-settings.date.log".
- **Windows**: `%LOCALAPPDATA%\Qingjian\logs`; the background program ("server.date.log"), the input method part inside each app ("tsf.date.log") and the settings window ("qingjian-settings.date.log") all log to this one folder.
- **Linux**: `~/.local/state/qingjian/logs` (under `XDG_STATE_HOME` if that's set).

打开日志目录 (Open log folder) under 设置 → 高级 → 日志文件 (Settings → Advanced → Log files) opens it directly; 打包到桌面 (Bundle to desktop) packs the logs together with your settings (keys scrubbed) into a zip to attach to a report; see [Reporting problems](../help/feedback.md).
One file per day, kept for 7 days. What you type isn't recorded by default, only counts such as which app you're typing in, how many keys each composition took and how many characters were committed, plus how many milliseconds each stage took when a key was slow to process; only with 详细日志 (Verbose logging) on is each keystroke recorded.

## Using your own local sentence model

On macOS, Windows and Linux, the local sentence model Hanzhang Tongbian can be downloaded under 设置 → 实验功能 (Settings → Experimental features) into the folders below (the Linux version also bundles a copy, with the downloaded folder taking precedence). To use a model you've trained yourself, put `hanzhang-tongbian-small.qjm` into the folder below; after the input method restarts, it's used first:

- **macOS**: `~/Library/Application Support/Qingjian/downloads/models/hanzhang-tongbian/`
- **Windows**: `%LOCALAPPDATA%\Qingjian\downloads\models\hanzhang-tongbian\`
- **Linux**: `~/.local/share/qingjian/downloads/models/hanzhang-tongbian/`

- The three Zhiyi tiers are downloaded to `zhiyi-feather/`, `zhiyi-flash/` and `zhiyi-pumpkin/` next to it (legacy `zhiyi/` and Windows `zhiyi-onnx/` are deprecated and can be deleted after upgrading). Hanzhang Zhiwei has been retired: `hanzhang-zhiwei/` is no longer read and can be deleted.
- Qingjian now bundles its self-trained Chinese trigram language model Hanzhang Zhangju (full edition on desktop, lite edition on Android) for offline sentence conversion and predictions out of the box. The Zhiyi language model (`zh.ngram`) that older versions read from `%LOCALAPPDATA%\Qingjian\downloads\models\zhiyi-ngram\` is no longer used; the Windows version deletes that folder on startup.
- The three files exported directly, `model.safetensors`, `config.json` and `vocab.json`, are recognized too; if a folder has both kinds, `.qjm` is used first.
