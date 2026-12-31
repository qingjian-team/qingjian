---
title: 数据文件与日志
order: 2
description: 青简数据文件夹的位置、每个文件记的是什么、搬到另一台电脑、运行日志的位置，以及换用自己的本地整句模型。
---

青简记下的东西概括在 [隐私](../help/privacy.md#本机记了什么)；本页列出具体的文件。

## 数据文件

数据文件夹的位置：

- **macOS**：`~/Library/Application Support/Qingjian/`（访达中按 `⇧⌘G` 输入此路径）。
- **Windows**：`%APPDATA%\Qingjian`（在资源管理器地址栏中直接输入此路径）；下载的词库、模型与缓存在 `%LOCALAPPDATA%\Qingjian`。
- **Linux**：`~/.local/share/qingjian`；配置文件在 `~/.config/qingjian/`。设置了 `XDG_DATA_HOME` / `XDG_CONFIG_HOME` 时用它们下面的 `qingjian`。

「设置 → 高级」的「打开数据目录」直接打开它。里面按用途分成几个文件夹，根下只留配置。文件都是纯文本，可随时打开查看。

根下：

| 文件 | 内容 | 含输入内容 |
|---|---|---|
| `config.toml` | 设置，见 [直接编辑配置文件](config-file.md) | 否 |
| `blocked-words.tsv` | 屏蔽词，见 [屏蔽词](../personalize/dictionaries.md#屏蔽词) | 你屏蔽的词 |
| `custom-phrases.tsv` | 自定义短语，见 [自定义短语](../personalize/phrases.md) | 你填的短语 |
| `chinese-gloss.tsv` | 自己导入或填写的中文释义，见 [中文词条释义](../learning/translation.md#中文词条释义) | 你填的词与释义 |
| `.env` | AI 服务的密钥，填写后才有；只有当前账户可读 | 否 |

`learning/`：输入法从你打字里学到的。

| 文件 | 内容 | 含输入内容 |
|---|---|---|
| `user.tsv` | 每个词被选择的次数 | 选过的词 |
| `user-words.tsv` | 自己造的词与选过的 AI 候选 | 选过的词 |
| `user-code-words.tsv` | 按方案保存的形码自动组词（三列：方案键、词、编码） | 连续输入过的词与编码 |
| `user-choices.tsv` | 某段拼音下选过的词 | 拼音与选过的词 |
| `user-demoted.tsv` | 候选右键菜单里降权的词（哪段字母、哪个词、降了几次） | 拼音与词 |
| `user-cloud-blocked.tsv` | 删掉的云联想词句，云联想不再推荐 | 词句 |
| `user-days.tsv` 等 `*-days.tsv` | 上面各表（词频、英文词、纠错、降权词、已删除云联想）的最近使用或记录日期 | 否 |
| `user-english.tsv` | 原样上屏过的英文词 | 英文词 |
| `user-typos.tsv` | 被接受的拼写纠正（敲成了什么、本意是什么） | 拼音音节 |
| `user-ngram.tsv` | 词与词之间的接续 | 连续输入过的词 |
| `user-glossary-<语言>.tsv` | AI 补充、自己修改的译词 | 词与译词 |

`records/`：统计与记录。

| 文件 | 内容 | 含输入内容 |
|---|---|---|
| `vocab-log.tsv` | 生词本的时间线：每次上屏有译词的中文一行（时刻、中文、译词、读音） | 中文与译文 |
| `user-vocab.tsv` | 生词本的词表：每条译词被看到 / 上屏 / 输出的次数，最近一次的中文与例句，是否标了认识 | 译词、中文与例句 |
| `usage-hourly.tsv` | 按小时的字数、词数、上屏次数、首选次数、键数、打字时长，只有数字 | 否 |
| `usage.tsv` | 0.2.2 以前按天的输入统计，只读不再写 | 否 |
| `panel-usage.tsv` | 符号面板里各项的使用次数 | 否 |
| `api-usage.json`、`api-usage-hourly.tsv` | AI 服务的请求次数与 Token 数，只有数字 | 否 |
| `input-log.jsonl` | 输入日志，见 [隐私](../help/privacy.md#输入日志) | 按键与上屏的文字 |

`custom/`：你自己导入、自己做的。

| 文件夹 | 内容 |
|---|---|
| `dicts/` | 导入的词库；移除的在 `dicts/removed/` |
| `code_dicts/` | 导入的五笔这类形码词库 |
| `codes/` | 导入的辅码码表 |
| `schemes/` | 自制双拼、形码与辅码方案，见 [自制方案与码表](custom-schemes.md) |
| `themes/` | 下载、导入与自制的主题，见 [自制主题](custom-themes.md) |

`downloads/`：在「设置」里下载的（Windows 在 `%LOCALAPPDATA%\Qingjian` 下）。

| 文件夹 | 内容 |
|---|---|
| `dicts/` | 下载的词库；移除的在 `dicts/removed/` |
| `glossaries/` | 下载的释义表 |
| `models/` | 下载或自己放入的本地整句模型，见下文 |

`cache/`：删掉也没关系，用到时会重新生成（Windows 在 `%LOCALAPPDATA%\Qingjian` 下）。

| 文件 | 内容 |
|---|---|
| `dict-index.json` | 上次取到的可下载词库列表 |
| `theme-index.json` | 上次取到的可下载主题列表 |
| `theme-images/` | 看过的主题封面与截图 |
| `update.json` | 上次检查更新的时间与查到的新版本 |
| `updates/` | 在设置里下载的新版安装包，装完自动删除 |

`clipboard/` 是青简剪贴板的历史与设备同步数据，见 [剪贴板同步](../personalize/clipboard-sync.md)。

这些文件每次整体替换，即使输入法中途崩溃也不会留下写到一半的文件。以前的版本把它们平铺在数据文件夹里，升级后第一次启动时自动挪进上面这些文件夹。挪之前会把学到的、记下的和你导入的文件原样复制一份到 `backup-before-0.3.4/`（下载的词库、模型和缓存能重新下载，不复制）；换回旧版本时，先完全退出青简，把这个文件夹里的东西拷回数据文件夹根下就能接着用。确认新版没问题后，这个文件夹可以删掉。

想让输入习惯从头开始，在「设置 → 词库与短语 → 输入习惯」里点「全部清空…」即可（不需要手动删文件，输入法运行中也会同步清空）；生词本在设置的「生词本」页清空。

## 搬到另一台电脑

「设置 → 高级」的「导入、导出设置」把设置存成一个 `.toml` 文件，在另一台电脑上导入：

- 导出的文件不含自定义短语与屏蔽词（在「词库与短语」的「自定义短语」「屏蔽词」页另行导入导出）、输入习惯（在「词库与短语 → 输入习惯」页可导出为 `.qjz`）、AI 服务的密钥和悬浮状态条在屏幕上的位置；导入时这几样保留这台电脑原来的。
- 导入会整份换掉其余设置，换之前把原来的配置另存为同目录的 `config.before-import.toml`，导错了可以拷回去。文件里的设置读不通时什么都不改。
- 输入习惯（含自造词）在「词库与短语 → 输入习惯」页导出成 `.qjz`，在另一台电脑的同一页导入，会与那边已有的合并。
- 导入的词库、生词本、统计等数据文件不在里面；要全部搬走，在两台电脑都完全退出青简后拷整个数据文件夹（同一版本之间）。

## 运行日志

- **macOS**：`~/Library/Logs/Qingjian/`，输入法为「qingjian.log.日期」，设置窗口为「qingjian-settings.日期.log」。
- **Windows**：`%LOCALAPPDATA%\Qingjian\logs`，后台程序（「server.日期.log」）、各应用里的输入法部分（「tsf.日期.log」）与设置窗口（「qingjian-settings.日期.log」）都在这一个文件夹。
- **Linux**：`~/.local/state/qingjian/logs`（设置了 `XDG_STATE_HOME` 时在它下面）。

「设置 → 高级 → 日志文件」的「打开日志目录」直接打开它；「打包到桌面」把日志连同设置（抹去密钥）打成一个 zip，反馈时附上，见 [反馈问题](../help/feedback.md)。
按天分文件，保留 7 天。缺省不记录输入的内容，只记在哪个应用里打字、每段敲了几个键、上屏了几个字这类计数，以及某个键处理得慢时各环节用了多少毫秒；打开「详细日志」后才逐键记录。

Windows 后台的启动、受控退出及 Rust panic 位置都写入现有 `server.日期.log`，不另建日志文件。panic 正文不会写入。外部强制终止或原生异常仍可能来不及留下记录。

## 换用自己的本地整句模型

本地整句模型含章·通变在 macOS、Windows 与 Linux 上均可从「设置 → 实验功能」下载到下面的目录（Linux 版另随包附带一份，下载目录优先）。要换用自己训练的模型，把 `hanzhang-tongbian-small.qjm` 放进下面的目录，重启输入法后优先使用：

- **macOS**：`~/Library/Application Support/Qingjian/downloads/models/hanzhang-tongbian/`
- **Windows**：`%LOCALAPPDATA%\Qingjian\downloads\models\hanzhang-tongbian\`
- **Linux**：`~/.local/share/qingjian/downloads/models/hanzhang-tongbian/`

- 知意三档下载后在同一层的 `zhiyi-feather/`、`zhiyi-flash/`、`zhiyi-pumpkin/`（旧版 `zhiyi/` 与 Windows 旧版 `zhiyi-onnx/` 已弃用，升级新版后可删）。含章·知微已下线，`hanzhang-zhiwei/` 不再读取，可以删掉。
- 青简现已随包附带自训中文三元语言模型「含章·章句」（桌面端完整版、安卓端轻量版），开箱即用于整句转换与联想。以前放进 `%LOCALAPPDATA%\Qingjian\downloads\models\zhiyi-ngram\` 的知意词库模型（`zh.ngram`）不再读取，Windows 版启动时会自动删掉这个文件夹。
- 直接导出的 `model.safetensors`、`config.json`、`vocab.json` 三个文件也能识别；同一文件夹里两种都有时优先用 `.qjm`。
