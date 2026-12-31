# 移动端全自绘 UI 架构设计（2026-12-10）

iOS 与 Android（以及后续 iPadOS / HarmonyOS）的输入法界面统一收拢到 Rust，画在 `bamboo-slip` + `qingjian-render` 之上；Kotlin 与 Swift 壳只负责系统输入法接入、贴图、触摸转发、震动、权限与无障碍桥接。

本文基于 2026-12-10 双端旗舰真机 Spike 结果制定（详细实测数据见 [rendering.md](rendering.md)「移动端全自绘键盘 spike」），定清 crate 边界、引擎改造项、渲染与多点协议、iOS 内存红线、以及 Android 渐进迁移与 iOS 起盘顺序。

---

## 一、范围与分层原则

移动端 UI 明确分为两层，采用不同策略：

| 层级 | 覆盖内容 | 策略 |
| --- | --- | --- |
| **输入法本体（IME）** | 候选条、工具栏、软键盘（全键盘 / 九宫格 / 14 键 / 注音 / 日语 / 数字 / 游戏悬浮键盘）、长按气泡、面板（符号 / 表情 / 剪贴板 / 拆词 / 功能 / 定制工具栏 / 语音画面） | **全线统一到 Rust 自绘**（`bamboo-slip` + `qingjian-render` + `qingjian-mobile`），双端像素与交互一致 |
| **宿主 App** | 设置页、生词本、词库与模型管理、统计、外观预览、关于页 | **后置评估、不与 IME 迁移耦合**。Android 现有设置 App 保持稳定；即使未来统一到 `bamboo-slip`，文字输入弹窗、文件选择、权限弹窗与系统分享仍由原生薄壳承载，不自研移动端 `UITextInput` / `InputConnection` |

### 永远留在 Kotlin / Swift 薄壳里的职责

以下能力与操作系统强绑定或涉及延迟/审核红线，不进 Rust：

1. **输入法生命周期与文本框连接**：Android `InputMethodService` / `InputConnection`；iOS `UIInputViewController` / `UITextDocumentProxy`。
2. **零延迟触觉与音效**：触摸命中按键的第一时间由薄壳触发 `VibrationEffect` / `UIImpactFeedbackGenerator`，不等待位图上传完成。
3. **iOS 地球键（审核硬要求）**：按 `needsInputModeSwitchKey` 决定是否显示，点击/长按走系统 `advanceToNextInputMode()` / `handleInputModeList(from:with:)`。
4. **系统敏感能力**：录音与麦克风权限、系统剪贴板监听、Keystore / Keychain 密钥、通讯录同步、文件导入导出、网络连接状态。
5. **位图贴屏与无障碍桥接**：把 Rust 输出的 RGBA 位图/脏矩形贴到 `Bitmap`/`Surface` 或 `CALayer`/`IOSurface`；把 Rust 导出的语义节点表桥接到 Android `AccessibilityNodeProvider` / iOS `UIAccessibilityElement`。

---

## 二、Crate 边界与依赖图

```
  apps/android (Kotlin 薄壳 + JNI)        apps/ios (Swift 薄壳 + C FFI / XCFramework)
                \                                     /
                 v                                   v
            +---------------------------------------------+
            |         crates/qingjian-mobile (新增)        |
            |  布局排版 · 多点/手势状态机 · 键盘/面板场景   |
            |  分层底图缓存与脏矩形调度 · ShellCommand     |
            +------+-------------------------------+------+
                   |                               |
         +---------+----------+         +----------+-----------+
         v                    v         v                      v
  qingjian-core        qingjian-render              bamboo-slip
  (输入引擎/滑行)       (主题解析/候选条/键盘配色)    (自绘引擎：纯应用无关)
                                                    ├─ tiny-skia 栅格
                                                    ├─ 分层缓存 / 通用脏矩形
                                                    ├─ 多点触控事件原语
                                                    ├─ Apple CoreText 文字后端 (iOS / macOS)
                                                    └─ skrifa COLRv1 栅格化 (Android / 桌面)
```

### 为什么新增 `crates/qingjian-mobile`，而不是塞进已有 crate

- **`crates/bamboo-slip`**：按 [crates/bamboo-slip/CLAUDE.md](../../crates/bamboo-slip/CLAUDE.md) 约定，绝不出现任何青简或输入法概念（双许可、未来要独立拆包）；只收通用的文字后端、多点事件类型与分层/脏矩形合成原语。
- **`crates/qingjian-render`**：保持纯粹的「数据 + 主题 → 场景/位图」渲染器定位，不依赖 `qingjian-core`，也不承担触摸手势状态机或面板业务逻辑。
- **`crates/qingjian-mobile`**：承接所有移动端共享的交互与画面组织（原来散在 `apps/android/app` 约 1.8 万行 Kotlin 里的键位表、尺寸计算、手势阈值、面板逻辑与键盘配色消费），对 Android 提供直接 Rust 依赖（由 `apps/android/core` 挂到 JNI），对 iOS 导出薄 C FFI（编进 `XCFramework`）。
- **TLS / 编译约束**：与 `apps/android/core` 一致，`qingjian-mobile` 不依赖 `qingjian-platform`（避免把桌面 `native-tls` / OpenSSL 拉进移动交叉编译）。

---

## 三、`bamboo-slip` 底座必须补齐的三项能力

基于双端真机 Spike 的实测结论，以下三项是移动端自绘的硬前置，先在 `bamboo-slip` 落地并有桌面/移动回归测试保护：

### 1. Apple CoreText 文字后端（iOS 必选，同时根治 macOS 26+ 苹方 `hvgl`）

- **动因**：iOS 27.2 真机实测确认 `PingFangUI.ttc` 只有 Apple 私有 `hvgl` 轮廓表、`AppleColorEmoji-160px.ttc` 的 `sbix` 使用 Apple 私有 LZFSE 压缩格式 `emjc`，`swash` 对两者均画不出；且 `fontdb` 加载大型 TTC 会占用额外内存。
- **方案**：在 `bamboo-slip/src/text/` 中为 Apple 平台提供 CoreText 后端（单行/片段经 `CTLineDraw` 栅格到预乘 RGBA 位图，按 `(text/glyph, size, weight, color, locale)` 缓存并设内存上限）。
  - 实测收益（iPhone 17 Pro Max）：冷启 `0.13 ms`、`.PingFang UI SC` 与 `.Apple Color Emoji UI` 全部原生直出、20 个未缓存中文/Emoji 候选冷栅格仅 `7.11 ms`（`0.35 ms/词`），且光学字号与 `trak` 自动与系统一致。
  - **主题自定义字体兼容**：当主题通过 `theme.json` 自带 `.ttf`/`.otf` 字体文件时，通过 `CTFontManagerCreateFontDescriptorsFromData` 注册到进程内 CoreText 字体表（或对自定义字体段走既有 `swash` 路径），保证主题包随带字体在 iOS 上照样生效。

### 2. COLRv1 矢量彩色 Emoji 栅格化（Android 13–16+ 必选，已验证）

- **动因**：Android 13 起系统 `NotoColorEmoji.ttf` 为 COLRv1（仅 `glyf + COLR`，无 `CBDT`），国旗拆在 `NotoColorEmojiFlags.ttf`（`CBDT`）。
- **方案**：已在 Spike 中于 `crates/bamboo-slip/src/text/colrv1.rs` 验证通过——直接复用依赖树里已有的 `skrifa 0.40` 实现 `ColorPainter` 落到 `tiny-skia`，并在 `fonts/android.rs` 补上 `NotoColorEmojiFlags.ttf`。
  - 实测收益（Xiaomi 14 Pro，Android 16）：零新增第三方 crate，`😄👋❤️🔥🎉🇨🇳🐼🚀` 全部原生彩色直出，单表情冷画约 `1.2 ms`，缓存命中 `0 ms`；正式合入后可移除 Android 现有 `strip/mod.rs` 的 emoji 占位与 Kotlin 补画代码。

### 3. 通用分层底图缓存与脏矩形合成 + 多点触控事件

- **动因**：两台 120Hz 旗舰真机上，整块键盘全帧重绘（`p90 4.5–9.3 ms`，`max 10–14 ms`）均会偶发突破 `8.33 ms` 预算；引入「静态底图缓存 + 零整图拷贝按行回填脏区 + 裁剪重绘」后，单键按压降至 **iOS `0.19 ms` / Android `0.31 ms`**，双指滑行降至 **`1.09–1.70 ms`**。
- **方案**：
  - `bamboo-slip` 提供通用的 `DirtyRect` 与按行局部回填/裁剪绘制接口，避免业务层直接操作裸像素或 `Pixmap::clone()` 整张 4–5 MB 画布。
  - 阴影约束：移动端按键、弹起气泡与浮层**禁用实时高斯模糊阴影**（此前实测三遍模糊需 30–37 ms），改用 1–2 px 压痕圆角底或预烘焙九宫格阴影图。
  - 事件模型：在 `bamboo-slip` 中补充或扩展多点触控事件原语 `TouchEvent { pointer_id: u64, phase: TouchPhase, x: f32, y: f32, time_ms: u64 }`（含 `Cancel`），支持双手重叠按压不丢键。

---

## 四、`crates/qingjian-mobile` 模块划分与协议

### 1. 模块职责（对应把 Android Kotlin 现有规则逐项收拢）

| 模块 | 职责 | 替代的现有 Kotlin 代码 |
| --- | --- | --- |
| `layout/` | 全键盘、九宫格、14 键、双拼键印、注音大千、日语、数字、符号、游戏悬浮键盘（横屏尺寸档与比例位置）、平板宽屏/浮动/分屏自适应；全部输出逻辑点 × `scale` 的像素矩形与命中表 | `keyboard/layout/KeyboardLayout.kt`、`KeyboardMetrics.kt`、`settings/GameKeyboard.kt`、`service/GameFrame.kt` |
| `gesture/` | 多点触控分配、双指重叠消歧、上滑出符号阈值（`FLICK_DP`）、一笔滑行起判与轨迹采集（`START_KEYS`）、Shift 双击锁定（`DOUBLE_TAP_MS`）、退格长按连删与上滑清空、长按候选/数字气泡、面板惯性滚动与左滑删除（`FLING_DP`、`SWIPE_DELETE_SHARE`） | `keyboard/KeyboardView.kt`、`SwipeTrail.kt`、`service/input/Composer.kt`、`panel/base/PanelView.kt`、`ScrollState.kt` |
| `theme/` | 消费 `qingjian-render` 的主题变量与键盘填充规则（含九宫格平铺图与深浅外观），统一推导键盘/面板/气泡/代码高亮/危险操作色，不再在壳里硬编码颜色 | `apps/android/core/src/appearance/palette.rs` 与 Kotlin 各处硬编码颜色 |
| `surface/` | 画面组合与分层缓存管理：候选条/工具栏层、静态键盘底图缓存层、动态交互层（按下键帽、弹起气泡、滑行轨迹）、盖顶面板层（功能/定制工具栏/切换键盘/符号表情/剪贴板与拆词/语音面板）；统一计算脏矩形并调用 `bamboo-slip` 绘制 | `keyboard/paint/*`、`candidates/*`、`panel/*`、`popup/ChoicePopup.kt` |
| `accessibility/` | 导出当前可见键帽、候选词、面板项的语义节点清单（`id`、`label`、`role`、`bounds_px`、`selected`），只在布局或候选变化时刷新 | Kotlin 侧原有分散描述 |

### 2. 壳 ↔ Rust 帧协议与零拷贝生态复用（不从零造轮子）

正式实现中，**高频触摸与渲染路径不用 JSON 序列化**（Spike 为了快才用 JSON），且优先直接复用 Rust 现有成熟 crate，避免手写底层平台胶水或自造零拷贝轮子：

| 环节 | 复用的成熟 Crate / 系统能力 | 带来的收益 |
| --- | --- | --- |
| 原地渲染（零额外帧缓冲） | `tiny-skia`（已在用）的 `PixmapMut::from_bytes(&mut [u8], w, h)` | 直接在外部锁出的目标像素缓冲里画脏矩形，连 Rust 侧 4.2 MB 的 `framebuffer` 副本都能省掉 |
| Android 零拷贝直绘 | `ndk` / `ndk-sys`（`AndroidBitmap_lockPixels` / `AHardwareBuffer_lock`，API 26+） | Kotlin 传 `Bitmap` 或 `HardwareBuffer` 过 JNI，Rust 锁像素切片原地画脏区再解锁，消除 `ByteBuffer` 与 `copyPixelsFromBuffer` 拷贝 |
| iOS 零拷贝贴屏与 CoreText | `objc2-core-graphics` + `objc2-quartz-core` + `objc2-core-text`（已在 `Cargo.toml`）+ `objc2-io-surface` | 用 `IOSurface`（CPU 锁写 + GPU/CoreAnimation 直接合成）或 `CGDataProviderCreateWithData` 零拷贝贴到 `CALayer`，同时用类型安全的 `objc2-core-text` 写 CoreText 后端，不手写裸 C FFI |
| 词库与模型零拷贝 | `memmap2` + `zerocopy`（已在用） | 词库 `.qj` 与章句 `.qjm` 全程只读 mmap，不计入 iOS `phys_footprint` |
| 低频跨语言接口（选配） | `uniffi`（Mozilla 出品，Swift / Kotlin 自动生成绑定） | 高频触摸/像素指针走极薄 C ABI/JNI，配置快照、面板目录、主题列表等低频接口可交由 UniFFI 自动生成，省去大量手写 JSON 解析 |

1. **输入方向（壳 → Rust）**：
   - `on_touch(pointer_id, phase, x_px, y_px, time_ms)` → 返回紧凑 `TouchResult`（立即震动标志、待执行的 `ShellCommand` 列表、是否需要重绘）。
   - `on_tick(now_ms)` → 驱动长按定时器、退格连删、面板惯性滚动减速、光标/过渡动画；返回下次 tick 间隔（无动画时休眠不唤醒）。
   - `on_resize(width_pt, height_pt, scale, safe_insets)` / `on_appearance(dark)` / `on_editor_info(kind, enter_label)`。
2. **输出方向（Rust → 壳）**：
   - `render()` → 返回 `DirtyRect { x, y, width, height }`（空矩形表示本帧无需贴屏）。
   - **Android 贴屏**：优先用 `ndk` 的 `AndroidBitmap_lockPixels` 原地画脏矩形；兜底路径为脏矩形局部贴片上传（实测 `0.05–0.10 ms`）。
   - **iOS 贴屏**：用 `IOSurface` 或 `CGDataProviderCreateWithData` 零拷贝包装共享缓冲（消除 Spike 里每次 `Data(bytes:count:)` 4.2 MB 的瞬时拷贝）。

---

## 五、iOS Keyboard Extension 内存预算与硬红线

iOS 键盘扩展的 jetsam 强杀红线为 **48–60 MB `phys_footprint`**（只统计匿名/脏页内存；只读 file-backed `mmap` 干净页不计入）。正式起盘 `apps/ios` 时，从第一天起执行以下分项预算并设实机红线（**目标常驻 ≤ 32 MB，连续打字峰值 ≤ 40 MB**）：

| 组成部分 | 预算上限 | 控内存硬规则 |
| --- | --- | --- |
| iOS 扩展进程基线（UIKit + Swift 运行时） | ~7–9 MB | 不引入多余框架；扩展内绝不加载宿主 App 视图 |
| UI 位图缓冲（3x 全宽 1320×798 ≈ 4.2 MB/张） | **≤ 9 MB** | 最多保留 `base_cache` + `framebuffer` 两张缓冲，贴屏走零拷贝 `CGDataProvider`（省掉 Spike 里 Swift 的第 3 份 4.2 MB 拷贝）；收到 `didReceiveMemoryWarning` 时立即释放 `base_cache` 与文字缓存 |
| CoreText 文字与字形缓存 | **≤ 3 MB** | 设硬上限（如 256 条或 2 MB 像素字节上限，LRU 淘汰），不初始化 `fontdb` / `cosmic-text` / `SwashCache` |
| `qingjian-core` + 词库/语言模型运行态 | **≤ 12–15 MB** | 随包 `dict.qj`、`zhangju-lite.qjm`、`glossary-*.qj` 严格只读 `mmap`（绝不 `fs::read`）；个人学习表/缓存设条目上限；不加载本地神经模型（含章通变/知意不进 iOS 扩展） |
| 富余安全垫 | **≥ 12–18 MB** | 覆盖系统音频/震动/自动填充与高并发打字瞬时峰值 |

> **关键约束**：`apps/ios` 第一个里程碑就必须把 `qingjian-core` + 真实随包 `.qj` / `zhangju-lite.qjm` 装进真实 Keyboard Extension 跑连续打字，用 `MemoryProbe.physFootprintMB()` 实测核对上表每一项，超预算立刻压，绝不拖到功能堆满后再排查。

---

## 六、分支策略与分阶段实施顺序

所有移动端重构与 iOS 开发统一以长期集成主分支 **`mobile`** 为基、合回 `mobile`，不向 `main` 合入半成品；每隔 1–2 周定期将 `main` 合并进 `mobile` 保持同步，待双端完整闭环后再统一合入 `main`。

整个迁移拆成 4 个可独立验收的阶段，不搞大爆炸重写：

### 阶段 1：`bamboo-slip` 底座产品化（小 PR 依次合入 `mobile`）

1. **PR 1A — Android COLRv1 Emoji + 国旗**：把本次 Spike 的 `colrv1.rs` 与 `fonts/android.rs` 整理合入 `mobile`，同步移除 Android 候选条 `apps/android/core/src/strip/mod.rs` 的 emoji 占位与 Kotlin 补画兜底，真机回归测试。
2. **PR 1B — Apple CoreText 文字后端**：正式接进 `bamboo-slip::TextPainter`（`target_os = "ios"` 缺省启用；macOS 26+ 作为 `hvgl` 苹方兜底或可选后端），补自定义主题字体注册支持。
3. **PR 1C — `bamboo-slip` 分层脏矩形与多点事件原语**：补齐零拷贝局部回填、通用脏矩形合成接口与多点触控事件类型。

### 阶段 2：建立 `crates/qingjian-mobile` 并打通 iOS 最小可打字闭环（M1）

1. 在 `crates/qingjian-mobile` 实现：QWERTY + 九宫格布局、基础多点/按压气泡、候选条、主题键盘配色、底图缓存 + 脏矩形渲染、零拷贝贴屏 FFI。
2. 建立正式 `apps/ios/`（`QingjianIOS` 宿主壳 + `QingjianKeyboard` 键盘扩展），接入 `qingjian-core` + 真实随包 `dict.qj` / `zhangju-lite.qjm` + App Group 共享配置与用户学习目录。
3. **M1 验收闸门**：iPhone 真机在系统备忘录/微信中连续打中文整句，核验：
   - `phys_footprint` 峰值 **≤ 40 MB**，无 jetsam 闪退；
   - 单键脏矩形刷新 **≤ 1 ms**，120Hz 跟手无掉帧；
   - PingFang SC（简繁切换）与 Apple Color Emoji 渲染正常、地球键合乎审核规范。

### 阶段 3：Android 键盘本体渐进切到 `qingjian-mobile`

1. 先在 Android 保留切换开关，把 **QWERTY / 九宫格 / 14 键 / 双拼 / 注音 / 日语 / 数字键盘** 的绘制与触摸状态机从 Kotlin `keyboard/` 切到 `qingjian-mobile`（震动仍留在 `Haptics.kt` 立即触发）。
2. 与现有 Kotlin 自绘键盘在真机上逐项对拍：快速双指打字延迟、上滑符号、滑行输入、游戏悬浮键盘、深浅色与 `.qjt` 主题皮肤。
3. 稳定一个版本后删掉旧 Kotlin `keyboard/paint/`、`keyboard/layout/` 重复代码。

### 阶段 4：面板统一与平板 / 宿主 App 演进

1. 依次把**符号/表情面板、剪贴板/拆词面板、功能/工具栏定制面板、语音面板、长按译词气泡**迁进 `qingjian-mobile`，双端一次性对齐。
2. 补齐 iPad / Android 平板形态（外接实体键盘时退化为桌面候选窗；屏幕键盘支持全宽/浮动/分屏与多列面板）。
3. 补齐双端无障碍桥接（VoiceOver / TalkBack）。
4. 最后再评估宿主 App（设置/生词本/统计）是否迁到 `bamboo-slip`（或采用「视觉页自绘 + 输入弹窗原生」混合方案）。

---

## 七、双端功能对齐清单（Parity Checklist）

采用「**先以 Android 为唯一对照基准把键盘全部能力迁完到 `crates/qingjian-mobile` 并删旧 Kotlin，再集中一波收口 iOS 薄壳**」的实施顺序，避免双端来回切换漏功能。每次 Android 侧推进仍坚持 `cargo clippy --target aarch64-apple-ios` 闸门，并把新增平台回调统一经 `ShellCommand` + C FFI 暴露。

状态图例：`[x]` 已完成、`[~]` 部分完成、`[ ]` 待完成、`[-]` 平台不适用。

| 分组 | 功能项 | Rust (`qingjian-mobile`) | Android 壳 | iOS 壳 | 备注 |
| --- | --- | --- | --- | --- | --- |
| **布局** | 全键盘 / 九宫格 / 十四键 / 双拼 / 五笔 / 注音 / 数字 | `[x]` | `[x]` | `[~]` | iOS 待补设置页切换 |
| **布局** | 微软双拼 `;` 兼上滑 Shift 键 | `[x]` | `[x]` | `[~]` | 已对齐 `KeyboardLayout.shuangpin` |
| **布局** | 日语罗马音布局（含 `ー` / `、` / `。`） | `[x]` | `[x]` | `[ ]` | 对齐 `KeyboardLayout.japaneseRows` |
| **布局** | 常用符号子页（中文/英文） | `[x]` | `[x]` | `[ ]` | 对齐 `KeyboardLayout.symbols` |
| **布局** | 左手单手排布（`ThumbSide` / `Arrangement`） | `[x]` | `[x]` | `[ ]` | 影响符号/表情面板侧栏位置 |
| **布局** | 键盘高度拖拽调节（`ResizeHandle`）与全面屏底栏 | `[x]` | `[x]` | `[-]` | 全面屏底栏、手柄上下拖拽与 `±` 步进全部接入 |
| **布局** | 游戏悬浮键盘（`GameFrame`）与横屏/平板自适应 | `[~]` | `[x]` | `[ ]` | Android `GameMode`/`GameFrame` 已包裹 `RustKeyboardView`；平板自适应待补 |
| **手势** | 多点触控 / 上滑角标 / 滑行输入 / 空格拖光标 / 删键长按与上滑清空 / Shift 双击锁定 | `[x]` | `[x]` | `[~]` | iOS 滑行需改预编译/受控内存词表 |
| **手势** | 长按选择气泡（九宫格数字字母、中英键竖排切语言、字母变体、候选词译词/删词） | `[x]` | `[x]` | `[ ]` | 自绘覆盖层，免原生 `PopupWindow` |
| **手势** | 长按空格说话 & 滑向「撤回/发送」 | `[x]` | `[x]` | `[x]` | 配合全自绘语音面板 |
| **候选条与面板** | 候选条 / 候选展开网格（全部/单字） / 布局选择 / 符号 / 表情 / 编辑面板 | `[x]` | `[x]` | `[x]` | |
| **候选条与面板** | 功能面板（常用功能宫格 + 就地键盘设置开关） | `[x]` | `[x]` | `[ ]` | 对齐 `FunctionPanel`，就地开关实时落盘 |
| **候选条与面板** | 定制工具栏面板（已放/全部/恢复默认） | `[x]` | `[x]` | `[ ]` | 对齐 `ToolbarPanel`，支持横滑工具栏 |
| **候选条与面板** | 剪贴板 / 常用语 / 拆词（滑动连选）面板 | `[x]` | `[x]` | `[ ]` | 复用 `ClipboardHistory` / `PhraseBook` / `text_pieces`，含左滑删除与横滑连选 |
| **候选条与面板** | 语音面板（波形 + 弧形撤回/发送） | `[x]` | `[x]` | `[x]` | iOS 键盘里的采音与识别见 [notes/ios.md](../notes/ios.md)「在键盘里说话」 |
| **主题与系统集成** | `.qjt` 自定义主题皮肤消费与深浅实时同步 | `[x]` | `[x]` | `[~]` | 内置 + `user_dir/themes/<id>` `.qjt` 解包目录与热同步已接通 |
| **主题与系统集成** | 无障碍语义节点桥接（TalkBack / VoiceOver） | `[x]` | `[x]` | `[ ]` | Android 原生 `AccessibilityNodeProvider` 已接入；iOS 待接 |
| **主题与系统集成** | Android 设为默认并清理旧 Kotlin 键盘/面板代码 | `[-]` | `[ ]` | `[-]` | 上述各项全对齐后切默认删旧代码 |
| **主题与系统集成** | iOS 宿主设置页同步（App Group）与真机扩展内存压测 | `[-]` | `[-]` | `[ ]` | Android 迁完后集中一波收口 |

---

## 八、明确不做的事

- 不引入 Flutter / React Native / WebView / Skia C++（体积、内存与扩展限制已在 [rendering.md](rendering.md) 排除）。
- 不在移动端使用实时高斯模糊阴影。
- 不把桌面端 `winit` / `softbuffer` / `arboard`（`bamboo-slip` 的 `host` feature）编进移动端。
- 不在 `bamboo-slip` 里引入任何青简业务概念或 `qingjian-*` 依赖。
- 暂不把本地神经重排模型（含章通变 / 知意）塞进 iOS Keyboard Extension。
