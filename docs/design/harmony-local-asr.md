# 鸿蒙端本地语音识别：模型按需下载

本文只定 HarmonyOS NEXT 输入法上的**本地离线语音识别**：用哪个模型、从哪里下、怎么校验与安装、设置页放什么、识别方怎么切换、怎么验证。云端识别（火山引擎）与系统识别器照旧，本文不重复；两者共用的入口、面板与 `Transcriber` 接口见 [voice-and-swipe.md](voice-and-swipe.md)，界面规格见 [harmony-ui.md](harmony-ui.md)。其他平台不涉及。

## 为什么按需下载

离线识别的模型包 128 MB（解压后约 172 MB），随 HAP 发出去会让安装包涨一个数量级，而且多数用户不用语音。按项目已有的路子：模型不进包，用户在设置里点了才下，下完自己启用；下载与安装失败都能重试，不挡打字。

前提：`Engine` 的识别方是 `qingjian_core::Transcriber`，本地实现与云端实现同接口、`available()` 为假时入口只提示不能用。`Transcriber` 在 Core 里，模型加载放在鸿蒙壳的 Rust crate 里，Core 不碰文件系统和网络。

## 模型

选 `sherpa-onnx-x-asr` 的**流式 Zipformer Transducer，中英双语、自带标点恢复、int8**，2026-06-05 发布。两个延迟档，界面上按延迟命名，用户能看懂：

| 档位 | 界面名 | 用途 |
|---|---|---|
| 160ms | 低延迟 | 缺省。按住空格说话时中间结果跟手 |
| 480ms | 高准确率 | 网络与算力富余时换用；准确率是否真的更好要实测，不先承诺 |

两个档位**只下一个**：设置页是单选，切档要删旧的再下新的，避免同时占两份 172 MB。

两档不是同一份权重的参数切换，不能共用一个包。已解包核对：只有 `decoder` / `joiner` / `tokens` / `bpe` 相同，`encoder.int8.onnx` 的字节不同——160ms 的元数据是 `decode_chunk_len=16, T=29`，480ms 是 `decode_chunk_len=48, T=61`。同一份压缩包里两档的六个文件**大小**恰好相同，别用文件大小判断装的是哪一档，要读 encoder 元数据或记目录名。

### 文件来源与校验

主源 GitHub Release，备源 ModelScope（国内可能更快）。两处是同一个文件，SHA-256 一致。

- Release 页：<https://github.com/k2-fsa/sherpa-onnx/releases/tag/asr-models>
- ModelScope：<https://www.modelscope.cn/models/adaada88/sherpa-onnx-x-asr-480ms-streaming-zipformer-transducer-zh-en-punct-int8>

| 档位 | 文件名 | 字节 | SHA-256 |
|---|---|---:|---|
| 160ms | `sherpa-onnx-x-asr-160ms-streaming-zipformer-transducer-zh-en-punct-int8-2026-06-05.tar.bz2` | 133,898,007 | `8a6fca056e1a342546edd78be4d50274e2c01898e7b8ae8fc336f6410319c399` |
| 480ms | `sherpa-onnx-x-asr-480ms-streaming-zipformer-transducer-zh-en-punct-int8-2026-06-05.tar.bz2` | 133,895,136 | `fa5f63d618e5a01526e275a358bb7772e403f84808a4769fba52cffd8160bf74` |

下载 URL：Release 是 `https://github.com/k2-fsa/sherpa-onnx/releases/download/asr-models/<文件名>`，ModelScope 是 `https://www.modelscope.cn/models/adaada88/sherpa-onnx-x-asr-480ms-streaming-zipformer-transducer-zh-en-punct-int8/resolve/master/<文件名>`（仓库只存 480ms 那一个文件，160ms 没有镜像，回主源）。

许可 Apache-2.0（ModelScope 模型卡写明，上游是 k2-fsa 官方发布）。「关于 → 数据来源」加一行：本地语音模型 sherpa-onnx X-ASR，k2-fsa，Apache-2.0。

### 包内文件

两个档位的文件名相同，只内容不同。以 160ms 为例：

| 文件 | 字节 | 作用 |
|---|---:|---|
| `encoder.int8.onnx` | 155,278,641 | 流式编码器，主体积 |
| `decoder.onnx` | 11,309,084 | 解码器（非量化） |
| `joiner.int8.onnx` | 2,581,422 | joiner |
| `tokens.txt` | 58,806 | 词表 |
| `bpe.model` | 119,265 | BPE 分词 |
| `test_onnx.py` / `test_wavs/` / `README.md` | — | 上游测试与说明，安装时跳过 |

包里**没有 VAD**。`Transcriber` 由壳控制一段录音的起止（按住空格、面板圆钮），不需要 VAD 断句；如果以后要长语音自动断句，再单独下 `silero_vad.int8.onnx`（Release 里有，约 0.2 MB），本次不做。

## 下载与安装流程

设置应用（`EntryAbility`）里做，状态画在 bamboo-slip 的 `DownloadRow` 上，与词库下载同一套：未下载「下载」、下载中「取消」+ 进度、解压中灰字、失败「重试」+ 原因、装好「删除」（点两下）。一次只下一个，别的排队、排着的能取消。

1. 用户点「下载」→ 先发 HEAD 取长度，主源不通换备源；进度按已收字节 / 长度算。
2. 收到临时文件 `models/asr/.download-<档位>.tar.bz2`，收完核对整包 SHA-256（上表）。对不上删临时文件、写「下载失败：校验不通过」，不解压。
3. 解压到临时目录，只取上表六个运行文件（跳过 `test_*`、`README.md`），再逐个核对文件 SHA-256。清单里的哈希在下载前随模型元数据一起取；取不到元数据时不下载。
4. 校验通过后把临时目录改名为 `models/asr/<档位>/`，原子替换；旧的同档目录先挪到 `.old/` 再删。
5. 装完自动把识别方切成 `local` 并把档位写进配置。切档要先删旧的：设置页在另一档上显示「先删除已装的模型」。

下载中断（退出设置、切后台、杀进程）留着临时文件，下次从头下；不留半装的目录。安装失败不碰正在用的模型——用户可能在下载新档位时还在用旧档位语音。

存储位置：应用沙箱数据目录的 `models/asr/`，与词库、学习数据同级；`docs/user/help/privacy.md` 的「全部在本机」说法继续成立，下载是唯一的外联动作，设置页写明「只从上面两个地址下载模型，识别不联网」。

## 配置与识别方切换

配置写在 `voice` 那份 prefs（与云端识别共用，不新开一份），新增三个键：

| 键 | 值 | 说明 |
|---|---|---|
| `provider` | `none` / `volcengine` / `local` | 原有键，加 `local` |
| `local_tier` | `160ms` / `480ms` | 界面单选，缺省 `160ms` |
| `local_ready` | 安装完成时写 `1` | 模型目录被用户清掉时给了假，入口提示重新下载 |

交给 Rust 的 JSON 多两个字段（`local_tier`、模型根目录），`VoiceConfig::toJson()` 按 provider 填；`apps/android/core` 那套解析不在鸿蒙端用，鸿蒙壳自己按同样的字段读。Rust 侧按 provider 造 `Box<dyn Transcriber>`：`volcengine` → 现有实现，`local` → 新实现，`none` 或模型未装 → `NoTranscriber`。

模型加载放在后台线程，首次进语音面板或改配置时触发；加载中不阻塞候选与打字，面板显示「正在加载模型…」，`available()` 在加载完成前为假。加载失败（文件缺失、ONNX Runtime 起不来）给一次「重试」，并退回 `NoTranscriber`，不崩。

## 设置页布局

入口：设置应用「设置主页 → 联网服务 → 语音识别」（`harmony-ui.md` 的 A 系列新增 A11，顶栏「返回箭头 + 居中标题」）。这一页同时管云端与本地，两者并列，选中哪个就显示哪一组：

```
语音识别
┌ 识别方式 ─────────────────────────┐
│ 不启用           ○              │
│ 云端识别         ○              │
│ 本地识别（离线）  ●              │
└──────────────────────────────┘
┌ 本地模型 ─────────────────────────┐
│ 低延迟 160ms   ●  已安装 172 MB   │
│    [删除]                        │
│ 高准确率 480ms ○  128 MB          │
│    [下载]                        │
│ 只下一个；下载后自动启用。         │
│ 模型只从 GitHub / ModelScope 获取，│
│ 识别过程不联网。                  │
└──────────────────────────────┘
┌ 云端识别 ─────────────────────────┐
│ 计费方式 / API 密钥 / 测试连接     │  ← 选云端时才展开
└──────────────────────────────┘
```

- 「识别方式」是分段单选，不是开关；本地与云端的密钥、模型各自独立，切换不互相清。
- 本地两档是带单选圆点的两行卡片，行内给大小与状态，按钮在下一行；进度条嵌在按钮行里。
- 云端那组沿用现有页：计费方式分段、API 密钥密文输入框、测试连接与清除密钥。
- 本机模型已装但当前选了云端时，本地那组照显示状态与「删除」，不灰掉。

## 输入法界面

语音面板本身不改：工具栏话筒、底栏语音键、按住空格进同一入口，面板规格（波形、两块弧、撤回 / 上屏 / 发送）见 [voice-and-swipe.md](voice-and-swipe.md) 与 `harmony-ui.md` 的 K19。本地模型装上后只是把 K19 的「未配置」提示换成正常面板。

中间结果来自 `TranscriptEvent::Partial`，壳用 `setComposingText` 放进输入框；`Final` 经 `Engine::commit_voice` 上屏，繁体输出、输入日志（来源 `voice`）、统计都跟云端一致，不需要为本地模型加分支。标点恢复由模型自带，输出里可能带「，。」，上屏不再另加标点。

## 验证清单

改动要按仓库约定真机验过再提：

- 下载 160ms：进度走动、取消、断网重试、SHA 不符时拒绝安装；解包后五个运行文件齐全。
- 装好后入口从「还不能用」变成可进；按住空格说话，中间结果在说话途中更新，松手后结果上屏，日志来源为 `voice`。
- 切到 480ms（先删 160ms）：卸载旧模型时不影响正在打字；新档位识别可用，读 encoder 元数据确认 `decode_chunk_len=48`。
- 删掉模型目录后重开输入法：`available()` 为假，入口给「重新下载」的提示，不崩。
- 云端与本地来回切：密钥不丢、模型不丢；两者都不选时跟未配置前一样。
- 真机录一次从点下载到上屏的耗时（下载时间除外），记进 `docs/notes/`；模型加载与首句延迟分别记。
