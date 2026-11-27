# 鸿蒙端接入 qingjian 内核的任务规划

2026-11-27 定向。目标：把 Rust 内核（`qingjian-core` 及其配套 crate）经 NAPI 接进 `apps/ohos` 的 HarmonyOS NEXT 壳，
功能对标安卓端（`apps/android`）。对标基准与取舍见 [notes/android.md](../notes/android.md)；
界面规格与 NAPI 出口契约见 [design/harmony-ui.md](../design/harmony-ui.md)「与 Rust 帧的对接」，帧 JSON（`Frame`）与
候选条元数据（`StripMeta`）沿用 Android 字段，不另起一套。

## 现状

- 壳 UI 已按原型落地：K1–K20（键盘各形态、符号 / 表情 / 剪贴板 / 常用语 / 功能 / 工具栏 / 高度面板）、设置应用 A1 首页 / A2 主页 / A7 生词本三个 tab；
  A3–A6、A8–A12 未做；桌面模式（D1–D3）未做。见 harmony-ui.md 的页面清单。
- 组字是 ArkTS 兜底：`entry/src/main/ets/inputmethod/model/ImeEngine.ets` 用内置演示词表撑起组词 / 候选 / preedit；
  `ImeSession` 的动作统一走它，UI 层经 `ImeState`（AppStorage）订阅。接 NAPI 只换 `ImeEngine` 的接口位置，UI 不用动。
- **2026-11-27 M0 已完成**：平台无关壳逻辑进 `crates/qingjian-shell`（拷贝自 `apps/android/core`，安卓不动）；`apps/ohos/core`（`qingjian-ohos`）出 C ABI、
  `napi_init.cpp` 包成 NAPI；aarch64 / x86_64 交叉编译过（rustls/ring 无补丁直过），hvigor 打包出 HAP；冒烟出口 `create` / `push` 已接
  （`InputMethodService.onCreate`，真机验证见下）。工程记录见 [notes/harmony.md](../notes/harmony.md)。
- 随包数据还是样例：`rawfile/data/` 里 assets/sample 的 TSV 拷贝，启动解到 `filesDir/data`；产品 `.qj` 的打包机制未做。
- 平台框架接口（Panel、InputClient）的补充记录也进 `docs/notes/harmony.md`（仿 notes/android.md）。

## 排期原则

1. 先打通数据链路（Frame JSON）再上 Rust 位图渲染：候选 / 上屏错了先能看出是内核还是渲染的问题。
2. 每个 M 结束都要真机能装能打字，不留「模拟器能跑」的中间态。
3. 出口契约对齐 Android：`apps/android/core` 的 `session/` / `store/` / `frame/` 能搬的搬，只换出口层（JNI → NAPI）。
4. 鸿蒙独有或安卓没有的（桌面模式、手写、本地 ASR）按 `docs/design/harmony-*.md` 的既定设计做，不在本文重复。

## M0 — Rust on OHOS 基建（2026-11-27 完成）

- [x] 新 crate `apps/ohos/core`（`qingjian-ohos`，workspace 成员）与共享 crate `crates/qingjian-shell`
  （`apps/android/core` 平台无关部分的拷贝；本分支不动安卓，安卓侧合入留到 feat/android，两边暂需人工同步），
  依赖约束同安卓：不引 `qingjian-platform`，`qingjian-predict` 按路径引、关缺省开 `rustls`。
- [x] 交叉编译打通：target `aarch64-unknown-linux-ohos`（真机）与 `x86_64-unknown-linux-ohos`（模拟器），用 DevEco SDK 的 OHOS NDK clang
  当 linker（`--target` / `--sysroot` 参数；target 封装是 sh 脚本 Windows 用不了）；工具链写进 `core/.cargo/config.toml`（CMake 生成）；
  rust-toolchain 1.96.0 → 1.97.1（镜像缺 1.96.0 的 gnu 包）。
- [x] 构建接进 hvigor：`CMakeLists.txt` 配置阶段生成 cargo config、构建阶段跑 `cargo build --release`（`CARGO_TARGET_DIR` 在 `.cxx/rust/`），
  产物以 IMPORTED 库链接进 entry，hvigor 连 `libqingjian_ohos.so` 一起打进 HAP。
- [x] NAPI 出口层：手写 `napi_init.cpp` 包 C ABI（不用 napi-ohos 框架，依赖面最小），出口 `create` / `destroy` / `push` / `backspace` /
  `select` / `space` / `commitRaw` / `clear` / `reset` / `version`；句柄 i64、出口拦 panic、失败 null → ArkTS undefined；类型声明在
  `cpp/types/libentry/Index.d.ts`。
- [x] 随包数据机制（M0 版）：`rawfile/data/` 放样例 TSV（assets/sample 拷贝），启动解到 `filesDir/data`；产品 `.qj` 打包机制留给 M1。
- [ ] 验收：真机装 HAP、切到青简输入法，hilog（tag `QingjianIme`）见 version / handle / push 帧 —— **等真机切输入法验证**（shell 的
  `ime activate` 不生效，要在系统设置或应用引导页切）。

## M1 — 引擎接入：替换 ImeEngine

- [ ] 第一批出口：`create` / `destroy` / `push` / `backspace` / `select` / `space` / `enter` / `escape` / `cleared` / `moveCaret`（对应安卓 `jni/operations.rs`），
  返回 `Frame` JSON（`commit` / `preedit` / `candidates` / `replace` 等字段）。
- [ ] ArkTS 接缝替换：`ImeEngine.suggest()` / `preedit()` 换成 NAPI 调用（类名与接口位置保留，兜底实现删掉或留作引擎没装配好时的直通）；
  `ImeSession` 把 Frame 翻成 InputClient 调用：`commit` → `insertText`、preedit → `setPreviewText`（或按框架能力定）、`replace` → 删后插、引擎没装好字母原样上屏。
- [ ] `ImeState` 接 Frame：候选列表、拼音行 / preedit 显示（含纠错删除线分段 `MarkedSegment`、九宫格 `preedit_pinned`）、光标位置、高亮下标。
- [ ] 生命周期：`onCreate` 建句柄、输入框切换 / 失焦收会话、后台解数据与装配（对照安卓「解数据和装配在后台线程，没装好之前字母原样上屏」）。
- [ ] Engine 装配对齐 `apps/android/core/src/assembly.rs`：主词库 + 学习数据 + 使用统计 + 生词本 + 释义表 + 英文词表 + emoji + LM + 常用语。
- 验收：真机 26 键全拼打字出真词库候选、上屏、学习落盘（`files/user/` 可见）；九宫格走 Core `nine_key` 出候选；
  退格撤销学习、崩溃不丢（panic 后缓冲区字母原样上屏）各验一次。

## M2 — 候选条与主题渲染

- [ ] 候选条换 Rust 位图：`renderStrip` / `copyStrip` / `StripMeta`（宽高、命中区、拼音行位置、`preedit_edges` / `preedit_pinned`）→
  ArkTS 建 PixelMap 贴图、按命中区转发点击（长按候选弹气泡：译词横排滑选、可删候选末尾「删除」，对应桌面修饰键 + 数字与 ⇧ + 数字）。
- [ ] 字体清单：`qingjian-render` 新建 `fonts/ohos.rs`（仿 `fonts/android.rs`），系统字体路径、中日回退按 locale、COLRv1 / sbix 彩色 emoji 真机实测；
  emoji 渲染器画不出时壳补绘（同安卓 #902 的占位约定）。
- [ ] 主题与配色：`keyboardPalette` 出口 → `Palette`（`board` / `surface` / `accent` / `brand` / `cloud` / `fresh`）替换 ArkTS 里写死的色板；
  `themes` / `themePreview` / 深浅色三档 / 候选字号四档 / 键面字号档 / 震动档位；harmony-ui.md 里按推的深色键盘值落地后真机校对。
- [ ] 渲染器线程约束照安卓：thread_local、壳只在主线程调、按（主题, 深浅, 倍数, 字号档）缓存。
- 验收：候选条位图与安卓同主题截图对照无明显差异；切主题 / 深浅色即时生效；展开候选（K4）走 Core 布局不自己算。

## M3 — 输入方案与输入设置

- [ ] 输入方案五套对齐安卓：拼音 26 键 / 九宫格（含拼音列定音节、长按 `abc2ABC`、查询不走模糊音）/ 双拼（九套方案、`shuangpinKeycaps` 键印、`shuangpin_raw_preedit`、微软 `;` 在 Shift 位）/
  五笔 86（`wubi86.qj` 随包、混输）/ 注音大千；英文 26 键与日语罗马音（测试版）。键盘选择面板（K14）接 `Session::scheme`。
- [ ] Core 输入能力逐项接：整句 / 简拼整句、拼写纠错、模糊音九条、快捷候选（`rq` / `sj` / `xq` / `v` 表达式 / `u` unicode，帧 `expression` 驱动 123 / 符号页不顶首选）、
  邮箱补全 `email_completions`、算式补全 `calculation_completions`（`replace` 删后上屏）、分次选词 `hold_selections`、英文模式与 `english_in_chinese`、繁体字形、双拼 / 九宫格 preedit 细节。
- [ ] `InputOptions` 全量经 `Session::set_options`（字段名同 PC 配置，对照安卓 `options.rs`）：模糊音、纠错、全角标点、英文候选、学习、私密输入、繁体、附加词库、学习语言（换语言先 `flush_learning`）。
- [ ] 学习闭环：用户词 / 词频 / 个人 n-gram 落盘、删候选 `forget`、`note_displayed` 生词「看到」轮次、候选 `fresh` 橙标。
- [ ] 手势对齐安卓键面规则：上滑角标 / 长按气泡 / Shift 三态 / 删除键上划清空 / 空格挪光标 / 滑行输入（Core `ShapeDecoder`，壳只判定记点画线；
  判定阈值以共享 crate 的常量为准，见下「共享前置」）。
- 验收：九宫格 / 双拼 / 五笔 / 注音各打一段对照安卓行为；快捷候选与算式、邮箱补全、滑行真机各验一条。

## M4 — 面板、剪贴板与常用语

- [ ] 符号 / 表情目录换 `panelCatalog` 出口（Core 目录 + `common_items` 常用排序），删掉 `rawfile/panel/catalog.tsv` 手工副本；
  表情数据随包（真机 0.3.4 预览版面板为空的遗留）、删 `data/EmojiData.ets` 演示数据。
- [ ] 剪贴板历史：`qingjian-learning::ClipboardHistory` 落盘（`clipboard.jsonl`），壳监听 `pasteboard`（`READ_PASTEBOARD` 拿不到就静默退化）+ 每次弹键盘读一次、
  时间戳去重；面板接 K9 / K10：条目卡、点开操作行、左滑删除、代码高亮（`code::highlight`）、拆词（`text_pieces`）。
- [ ] 常用语 `PhraseBook`：分组、输入码挂 Core 自定义短语（≤ 32 字母）、K11 / K12 编辑框（浮动编辑条接管打字、`set_metered(false)`）。
- [ ] 定制工具栏 / 键盘高度 / 左手布局 / 功能面板就地开关：读写设置的通路（M5 的 store 之前先落 ArkTS preferences，M5 统一迁 Rust 侧配置）。
- 验收：剪贴板复制 → 面板见 → 粘贴上屏；常用语打输入码直出；工具栏定制重启后保留。

## M5 — 设置应用与数据

- [ ] `store/*` 出口对齐安卓：`catalog` / `clipboard` / `phrases` / `code` / `dictionaries` / `learning` / `shuangpin` / `stats` / `vocabulary`。
- [ ] 设置二级页按 harmony-ui.md 落地：A3 输入（方案 chip、模糊音、三个开关）、A4 键盘、A5 外观（活预览 + 主题网格）、A6 词库（领域词库开关、导入、通讯录开关）、
  A8 输入统计（`statsDetail` 与 PC / 安卓同源 `qingjian_learning::figures`）、A9 数据、A10 关于。
- [ ] 词库导入：文件选择器选 TSV / Rime → `qingjian_dictionary::import` 转 `.qj` 进 `files/user/dicts/`；设置应用与输入法扩展不同沙箱，经 `dataGroupIds` 共享目录 + manifest 同步（harmony-ui.md 已定）。
- [ ] 通讯录（#876）：对应安卓 `ContactsSync`，鸿蒙侧 API（`contact` kit）与权限待调研，读不到时按安卓「读到零个不算读过」处理。
- [ ] 数据页：导出 zip（`store::learning::export_files` 清单）、清空学习数据（先落盘卸引擎再删再重装，`generation` 作废）、打包日志。
- [ ] 生词本页 A7 接真数据：`Native.vocabulary` 同款 `{language, filter, level, change}`、搜索、标认识 / 删除。
- 验收：导入一本 TSV 词库重启后候选生效；导出 zip 内容与安卓一致；清空学习数据后输入法还能继续打字。

## M6 — 云端与语音

- [ ] 云联想与整句补全：`CloudPredictor`（rustls）、`PredictConfig`、云端词槽、防抖与限速、`setSurrounding` 上下文、云朵标色（`Palette.cloud`）；
  「只在 Wi-Fi 下使用」按鸿蒙 `connection` 的网络类型判断。
- [ ] 密钥存储：鸿蒙等价物是 Asset Store Kit（安卓 Keystore 的对应），AES 加密落盘、明文只在调 NAPI 时临时进 JSON、不进日志；spike 后记进 notes/harmony.md。
- [ ] 释义兜底 `CloudGlossFiller`：单独开关（手机上不随云联想开，同安卓）、`set_gloss_fill`、个人释义表落盘。
- [ ] 快捷翻译条与翻译选中文字：条内流程对齐安卓（`request_translation` / 轮询 / 失败红字重试）；
  「翻译选中文字」在鸿蒙的系统文字选择菜单里有没有等价入口（`processText` 之类）**待调研**，没有就先不做、记进 harmony-ui.md 待办。
- [ ] 语音输入：`qingjian-voice` 的 `VolcengineTranscriber`（引擎侧不用改），壳侧录音（`ohos.permission.MICROPHONE` + AudioCapturer 16 kHz）经 `voiceFeed` / `pollVoice`；
  入口（长按空格 / 工具栏话筒）、VoicePanel、未配置提示条（K19）接通。本地 ASR（sherpa-onnx）按 [design/harmony-local-asr.md](../design/harmony-local-asr.md) 单独立项，排在云端版通之后。
- 验收：配好密钥后云联想 / 释义兜底 / 快捷翻译真机可用；断网与未配置时全部静默降级不报错；语音说完上屏替换组句。

## M7 — 桌面模式与收尾

- [ ] 桌面形态：接实体键盘时软键盘 Panel 收起，`renderCandidates` / `copyCandidates` 出桌面候选窗位图（D1–D3 规格）、独立浮层贴光标矩形、
  方向键 / 数字键 / Shift / Esc 按桌面约定；状态条按需（harmony-ui.md「桌面模式」）。
- [ ] 密码框与私密输入：鸿蒙输入框类型的识别（对应安卓 `EditorKind` / `IME_FLAG_NO_PERSONALIZED_LEARNING`）——密码、网址、邮箱、非文本不过引擎；`Session::set_private`。
- [ ] 性能验收：逐键延迟对照安卓量级（Core 逐键 0.3–3 ms 的预算下，NAPI 序列化与 PixelMap 拷贝是新增开销，超了先查 JSON 体积与拷贝次数）；
  候选条滚动 / 展开不卡顿；内存与启动（数据解包 + Engine 装配）量出数字记进 notes。
- [ ] 日志与诊断：hilog + 文件日志、打包日志；崩溃后 `getHistoricalExitReasons` 等价物补记。
- [ ] 发版：HAP 签名、版本号与 CHANGELOG 对齐、发版渠道定下来（AppGallery / 安装包）。
- 验收：蓝牙键盘接上出桌面候选窗、软键盘不出现；断电重启数据无损；一份性能数字记录。

## 共享前置（roadmap Phase 5 的欠账，M1 前后找空档做）

harmony-ui.md 定了「键盘第一期 ArkUI 画，但键位表、尺寸、配色规则必须来自 Rust 共享 crate」；roadmap 也写明做第二个移动平台前要把
Kotlin 里写死的规则搬进 Rust。对标安卓的做法：

- [ ] 键位表与角标：`KeyboardLayout.kt` → 共享 crate 数据表（全键盘 / 九宫格 / 注音 / 日语 / 数字 / 符号页）。
- [ ] 尺寸与排版：`KeyboardMetrics.kt`（行高、按宽度分键、九宫格列宽）→ 共享函数按宽度出布局。
- [ ] 手势常量：滑行起判（`SwipeTrail.START_KEYS` 等价物）、上滑扇形（`FLICK_DP`）、Shift 双击间隔、面板左滑删除阈值 → 常量进共享 crate，安卓改读、鸿蒙直接读。
- [ ] 键盘配色从主题推导已由 `KeyboardColors` 覆盖（M2 接）；渲染器彩色 emoji 与只重画变化区域两项维持 roadmap 原计划，M2 实测时一并看。

安卓 Kotlin 改读共享 crate 的部分要在 `feat/android` 上验证不回退，避免为鸿蒙拆了一份、安卓留着旧的一份。

## 待定决策

- **候选条第一期画法**：M1 先用 Frame JSON 由 ArkTS 画候选（快速验数据链路），M2 换 Rust 位图；还是 M1 直接上位图（少一次返工，但数据链路与渲染一起调）。
  建议前者：候选内容错了能看出是内核问题，不用怀疑渲染。
- **NAPI 出口实现**：手写 `napi_init.cpp`（可控、无额外依赖）vs `napi-ohos` 框架（省样板代码，引入社区依赖）；M0 spike 后定。
- **翻译选中文字**的系统入口在鸿蒙是否存在（M6 调研）。
- **剪贴板设备间同步**（`qingjian-clipboard-sync`）：安卓与 Windows 共用，鸿蒙带不带、扫码配对怎么做，等 M4 剪贴板落盘后再议。
- **手写输入**（harmony-handwriting.md）与**本地 ASR**（harmony-local-asr.md）：设计已定，排在 M6 之后单独立项，不挤进对标安卓的排期。
