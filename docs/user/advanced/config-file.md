---
title: 直接编辑配置文件
order: 1
description: 青简的全部设置保存在一个文本配置文件里：位置与打开方式、生效方式、写错时的处理、配置项与设置界面的对照，以及 Linux 上常用的写法。
---

设置窗口里能改的，都不必动配置文件。本页写给想直接编辑配置文件，或要用设置窗口里没有的项的人。

## 位置与打开

全部设置保存在一个 TOML 格式的文本文件 `config.toml` 中，文件里每一项都附有说明：

- **macOS**：`~/Library/Application Support/Qingjian/config.toml`
- **Windows**：`%APPDATA%\Qingjian\config.toml`
- **Linux**：`~/.config/qingjian/config.toml`（设置了 `XDG_CONFIG_HOME` 时在它下面的 `qingjian/`）

「设置 → 高级 → 配置文件」的「在编辑器中打开」直接打开它，「打开数据目录」打开它所在的文件夹。

## 生效方式

- 保存后一秒内生效，不用重新切换输入法。Linux 上 `[general]` 的 `preedit` 与 `input_log` 例外，改完要重启青简。
- 写错时沿用上一份可用的设置，输入法不退出；macOS 的输入法菜单会多一条灰色的错误说明，按说明改回并保存即可。
- 自定义短语存在同一文件夹的 `custom-phrases.tsv` 里；写在配置文件里的 `[[custom_phrases]]` 读到后会挪过去。屏蔽词同样存在 `blocked-words.tsv` 里。
- 某一条自定义短语写错（权重不在 1–999、内容不是文字、与前面的条目同码同内容等）只跳过那一条，其余照常生效，运行日志里记下是第几条、错在哪；在设置窗口里保存短语时，跳过的条目原样留在文件里。
- 一个分节（如 `[general]`）只写一次；要改的项写在已有的分节下面。

## 配置项与设置界面

| 配置项 | 设置界面 | 说明 |
|---|---|---|
| `[general] scheme` | 输入 → 拼音 | `pinyin`（全拼）、`xiaohe`、`ziranma`、`microsoft`、`sogou`、`abc`、`xiaolang`、`shoudao`、`jiajia`、`ziguang`、`zhuyin`，或自制方案的文件夹名 |
| `[general] double_shift_input` | 输入法切换 → 连按两次 Shift 切换第三输入法 | `off`（缺省，不启用）或 `vietnamese`（越南语；输入法实现完成后生效） |
| `[general] hold_selections` | 输入 → 整段确认后上屏 | `true` / `false` |
| `[general] zero_initial_abbreviation` | 输入 → 零声母简写 | `true` / `false`（缺省关）。全拼下零声母音节用一个字母代表：`aquan` 出「安全」、`e'liao` 出「饵料」。关着时切分与不带这一项完全一样 |
| `[fuzzy]` 一节 | 输入 → 模糊音 | 十条内置规则 `z_zh` … `eng_ong` 各是 `true` / `false`；`custom` 是自定义规则的列表，如 `["ian=iang", "fa=hua"]`，`custom_off` 列其中暂时关掉的，见 [自定义规则](../input/fuzzy-and-shuangpin.md#自定义规则) |
| `[auto_phrase] enabled` | 输入 → 五笔自动组词 → 自动学习五笔新词 | `true`（默认）/ `false`；只控制五笔连续组词，不影响拼音、双拼、已有词与词频学习 |
| `[auto_phrase] max_chars` | 输入 → 五笔自动组词 → 最大词长 | 五笔组词最多 2～10 个汉字，默认 4；超出范围按边界值读取，不改变五笔码长，不限制拼音与双拼整段记忆 |
| `[aux_code] enabled`、`scheme` | 输入 → 辅码 | `scheme` 写码表的文件名或方案的文件夹名，随包笔画码是 `stroke`、首部件是 `first-component` |
| `[general] aux_code_mode` | 输入 → 辅码模式 | `trigger`（引导键，缺省）或 `direct`（双拼万象式直接辅码；全拼自动回退引导键） |
| `[general] aux_code_gather_key` | 输入 → 聚拢键 | 双拼直接辅码下 4 码后锁定「2+2」单字的键，缺省 `"/"` |
| `[general] aux_code_keep_empty` | 输入 → 码删空后留在辅码 | `false` 为删空即退出 |
| `[general] calendar_shortcuts` | 快捷键 → 日历快捷缩写 | `true`（缺省）/ `false`：`rq`、`sj`、`xq`、`jq`、`jr` 出不出日期、时间、星期、节气、节日 |
| `[shortcut] expression`、`question` | 快捷键 → 表达式、问字 | `"v"`、`"u"`、`"i"`，不能相同；`""` 为关闭 |
| `[general] v_mode_clipboard_cb` | 快捷键 → v 模式用系统剪贴板作参数 | `true` / `false`，缺省 `false`：打开后 `vstat;cb`、`vcol;cb`、`vtrans;sort;cb` 里的 `cb` 换成系统剪贴板当前文本（换行、空格、分号、逗号、制表符都当参数分隔）；关着时 `cb` 只是普通参数 |
| `[general] aux_code_weighting` | 输入 → 码段只调顺序，不筛候选 | `false`（缺省）：码段是过滤器，对不上码的词不出；`true`：码段只调顺序，对不上的词排到后面，一个都对不上时按音节拼出提示词 |
| `[general] traditional_variant` | 候选 → 输出字形 | `off`、`taiwan`、`hongkong`、`standard`；0.2.1 及以前的 `traditional = true` 按 `taiwan` 读 |
| `[general] emoji`、`kaomoji`、`symbols` | 候选 → emoji / 颜文字 / 符号 | `0`–`3`，缺省 3 / 1 / 1；以前写的 `emoji = true / false` 相当于 3 / 0 |
| `[general] learning` | 候选 → 学习输入习惯 | `true` / `false` |
| `[general] vocabulary` | 生词本 → 记录生词本 | `true`（缺省）/ `false`：关掉后不再记新词，候选旁仍显示译词 |
| `[general] learning_language` | 候选 → 译文 | `off` 为不显示译词 |
| `[general] english_in_chinese` | 候选 → 打拼音时也给英文词 | `true` / `false` |
| `[general] english_max_in_chinese` | 候选 → 英文候选最多几个 | `1`–`4`，缺省 `4` |
| `[general] english_min_position` | 候选 → 英文词从第几位排 | `1`–`9`，缺省 `1`（不限） |
| `[general] show_english_pronunciation` | 候选 → 英文候选旁显示音标 | `true` / `false`（缺省） |
| `[general] candidate_diff_highlight` | 外观 → 候选差异字高亮 | `true`（缺省）/ `false`；长候选（4 字及以上）里与首选不同的字换色标出，关掉后整条同色（macOS、Windows，青简渲染器） |
| `[model] enabled` | 候选 → 本地整句模型 | `true` / `false`（缺省） |
| `[model] name`、`zhiyi_model`、`zhiyi_tier` | 实验功能 → 用哪个模型、知意档位、知意性能模式 | `name`：`tongbian`（缺省）、`zhiyi`，选了没下载的不用模型（旧的 `zhiwei` 按 `tongbian` 读）；`zhiyi_model`：`zhiyi-feather`（知意·轻量，推荐）、`zhiyi-flash`（知意·均衡）、`zhiyi-pumpkin`（知意·高精），旧版 `zhiyi`（1.4V2-Long-L12，已弃用）仍兼容；`zhiyi_tier`：`auto`（macOS：插电准确、电池均衡、低电量省电；其它平台回退为 `balanced`）、`saver`、`balanced`（缺省）、`accurate` |
| `[model] context_memory_seconds` | 只在配置文件里 | 应用不给光标前文时，刚打的字算作前文的时长，缺省 60，0 为一直算 |
| `[general] english_mode` | 输入法切换 → 英文模式 | `false` 为固定中文 |
| `[shortcut] switch_mode` | 输入法切换 → 切换键 | 列表，如 `["shift", "control"]` |
| `[general] mode_hint_at_caret` | 输入法切换 → 切换提示跟随光标（macOS） | `true` / `false`，默认关闭 |
| `[general] default_english`、`remember_mode_per_app` | 输入法切换 → 默认英文模式、按应用记住中英模式 | `true` / `false` |
| `[general] shift_letter` | 输入法切换 → Shift + 字母 | `passthrough`（交给应用，缺省）或 `compose`（进组句） |
| `[general] u_mode_stroke_hint` | 问字（`u` 模式）→ 候选旁的笔顺提示 | `true` / `false`，缺省 `true`：`u` 模式按笔顺找字时，候选旁的小字给出这个字的标准笔顺，打错一笔时可以对照着看。关掉后那行小字不出 |
| `[general] half_width_period_after_digit` | 输入法切换 → 数字后的句点保持半角 | `true`（缺省）/ `false`，关掉后数字后面的 `.` 也出「。」 |
| `[general] punct_commits` | 输入法切换 → 标点先上屏候选 | `true` / `false` |
| `[general] menubar_indicator` | 输入法切换 → 菜单栏 → 显示中 / 英状态项 | `true`（缺省）/ `false`，隐藏菜单栏的「中 / 英」状态项（仅 macOS） |
| `[general] preedit` | 外观 → 拼音显示位置 | `both`、`inline`、`window` |
| `[general] grid_page_keys_by_row` | 外观 → 矩阵展开后翻页键逐行移动（不翻整屏） | `true` / `false`（缺省）；横排矩阵已展开时翻页键改为每次上下移动一行而不是一次翻一整屏（macOS、Windows） |
| `[general] page_keys` | 快捷键 → 翻页键 | `"[]"`、`",."`、`"-="` |
| `[shortcut] extra_page_keys` | 快捷键 → 额外翻页键 | 列表，如 `["[]", ",.", "-="]`，缺省为空 |
| `[shortcut] extra_candidate_navigation` | 快捷键 → Emacs 风格候选键（macOS） | `false`（默认）或 `true` |
| `[shortcut] highlight_keys` | 快捷键 → 高亮移动键 | 上下或左右 |
| `[shortcut] toggle_punctuation` | 快捷键 → Ctrl + . 切换全半角标点 | 空串为关闭，`"ctrl+."` 为 Ctrl + 句号；也可写成修饰键加字母、数字或句号，如 `"ctrl+shift+."` |
| `[shortcut] next_word` | 快捷键 → 按词跳快捷键 | 打长句时按它把首选整句的第一个词定下来，候选换成下一个词的，退格撤回；缺省 `"ctrl+v"`，空串为关闭，也可写成修饰键加字母或数字。只在打字时拿走这个组合，没在打字时照常交给应用。macOS、Windows 用 |
| `[shortcut] delete_syllable` | 快捷键 → 删除音节快捷键 | 组句时按 `⌥ + Backspace` 的规则向左删除，如 `"ctrl+w"`。缺省空串为关闭。仅 macOS |
| `[shortcut] cancel_composition` | 快捷键 → 清空组句快捷键 | 取消整段组句（含暂选词和辅码），如 `"ctrl+u"`。缺省空串为关闭。若与删除音节快捷键相同，则仅执行向左删除。仅 macOS |
| `[shortcut] syllable_jump` | 快捷键 → 按音节首字母跳光标 | `true`（缺省）/ `false`；打拼音时按 `Ctrl + 字母`（macOS 为 `⌃ + 字母`）跳到对应首字母音节前，连按循环；已配的快捷键优先，未匹配到音节时交还应用。macOS、Windows 用 |
| `[shortcut] pick_char` | 快捷键 → 以词定字 | 组合键（如 `"ctrl+e"`），缺省空为关闭；按下取高亮候选的第一个字，带 `Shift` 取最后一个字，整段拼音随之结束；不能与翻页键相同。Windows、Linux 用 |
| `[shortcut] single_chars` | 快捷键 → 单字模式快捷键 | 打拼音时按它候选只列单字，再按一次恢复，上屏后自动恢复；缺省 `"ctrl+d"`，空串为关闭，也可写成修饰键加字母或数字。只在打字时拿走这个组合。只有 Windows 用 |
| `[shortcut] symbol_panel` | 快捷键 → 符号面板快捷键 | Windows 缺省 `"ctrl+shift+z"`，空串关闭。用 Ctrl 或 Alt（可加 Shift）搭配字母或数字。若与已有快捷键重复，原快捷键优先 |
| `[general] transpose_hint` | 输入 → 纠错 → 相邻键换位提示 | Windows 缺省 `false`。只在全拼且开启拼写纠错时提示 |
| `[shortcut] accept_transpose_hint` | 快捷键 → 候选 → 采用相邻键换位提示 | Windows 缺省 `"ctrl+shift+j"`，空串关闭。用 Ctrl（可加 Shift）搭配字母、数字或句号。与符号面板键相同时，有效的采用键优先；即使提示总开关关闭也保留该键 |
| `[shortcut] toggle_traditional` | 快捷键 → Ctrl + Shift + F 切换简繁输出 | 空串为关闭（缺省），`"ctrl+shift+f"` 为 Ctrl + Shift + F；也可写成修饰键加字母或数字。只有 Windows 用 |
| `[clipboard] enabled`、`edge` | 实验功能 → 青简剪贴板 | `enabled` 缺省 `false`；`edge`：`top`、`bottom`（缺省）、`left`、`right` |
| `[clipboard] history_limit` | 实验功能 → 最多保留 | 缺省 `1000`，超了删最旧的；改小会立刻删 |
| `[clipboard] paused`、`excluded_apps` | 实验功能 → 暂停记录、不记录这些程序 | `paused` 缺省 `false`；`excluded_apps` 写程序名，不分大小写，缺省是常见的密码管理器 |
| `[clipboard] sync_enabled`、`sync_neon` | 实验功能 → 局域网同步、同步时显示霓虹灯 | `sync_enabled` 缺省 `false`，`sync_neon` 缺省 `true` |
| `[clipboard] device_name` | 剪贴板面板 → 设备 → 这台设备的名字 | 空串用随机的默认名 |
| `[shortcut] clipboard` | 实验功能 → 呼出剪贴板 | 缺省 Windows 是 `"ctrl+alt+v"`，macOS 是 `"cmd+shift+v"`；至少两个修饰键（macOS、Windows） |
| `[shortcut] translate_selection` | 快捷键 → 翻译选中文字 | 如 `"alt+shift+t"` |
| `[shortcut] predict` | 快捷键 → 按需 AI 联想 | 完整的组合键，设置界面只改修饰键 |
| `[shortcut] pronounce` | 快捷键 → 发音（朗读高亮的候选） | 缺省不绑定（关闭），建议 `"ctrl+alt+p"`；空串也关闭。只在组句且有候选时接管，其余时候这个组合照常交给应用。只有 Windows 发声 |
| `[predict]` 一节 | 云服务 | 见下文 |
| `[general] input_log` | 高级 → 记录输入日志 | `true` / `false` |

### 英文候选的应用名单

英文模式只在哪些应用里给候选，由配置文件里 `apps` 一段的名单决定（「设置 → 输入法切换 → 只在写字的应用里给」打开时）。名单里每一项附有说明，按说明增减应用即可。

## AI 服务

`[predict]` 一节对应「设置 → 云服务」：

```toml
[predict]
enabled = true
base_url = "https://api.deepseek.com"
model = "deepseek-v4-flash"
api_key = "你的 API 密钥"
```

- `automatic`：自动联想，`false` 时只在按手动联想的组合键时请求。
- `debounce_ms`：停键等待，缺省 300。`min_interval_ms`：最短请求间隔，缺省 3000。
- `slots`：AI 候选占第一页末尾几格，0 至 4。
- 在设置窗口里填的密钥另存在数据文件夹的 `.env` 里，不写进 `config.toml`。Linux 上也可以在启动青简之前设置 `QINGJIAN_API_KEY` 环境变量。
- 改开关、地址、模型或密钥会自动切换并撤销旧请求。

`reasoning_effort` 留空时不发送推理强度。若接口明确拒绝温度或思考参数，青简会省略被拒的参数重试，并在同一客户端的后续请求中沿用兼容写法，无需按模型名配置。

若接口要求替代的 token 上限写法，青简会保留生成上限，并预留有限的推理额度。首次请求可能因兼容重试而等待更久；若提示超时，可增大同一分节的 `timeout_ms`。模型必须思考时仍可能增加等待时间与用量。

从较早版本升级上来的 Linux 配置若仍写着旧的翻译快捷键，改为 `translate_selection = "alt+shift+t"` 并保存；安装更新不会覆盖你写过的设置。

## Linux

Linux 有青简设置程序，也可以直接改配置文件。几个常用写法：

- 换双拼：`[general]` 下 `scheme = "xiaohe"`。
- 繁体：`[general]` 下 `traditional_variant = "taiwan"`；从 0.2.1 及以前升级上来的配置里没有这一行，在 `[general]` 下加上即可。
- 翻页键：`[general]` 下 `page_keys = "-="`。修改 Fcitx5 的全局候选翻页热键不会替代它。
- 不显示译词：`[general]` 下 `learning_language = "off"`。
- 界面语言：`[general]` 下 `ui_language = "en"`，可选 `zh-Hans`、`zh-Hant`、`en`、`ja`、`es`、`vi`、`de`，`system` 跟随系统；不写时是简体中文。
- 不想留下任何输入记录（例如 Fcitx4 认不出私密输入框时）：`[general]` 下 `input_log = false`、`learning = false`，改完重启青简。

```toml
[general]
scheme = "xiaohe"
page_keys = "-="
```
