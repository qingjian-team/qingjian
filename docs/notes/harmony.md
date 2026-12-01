# Harmony 工程记录

鸿蒙端（`apps/ohos`）怎么接到框架与 Rust 内核、踩过的坑。设计见 [design/harmony-ui.md](../design/harmony-ui.md)，任务规划见 [plan/ohos-core.md](../plan/ohos-core.md)。
对应安卓端各功能怎么接 Core 的记录是 [notes/android.md](android.md)，本文件同它的角色，按时间追加。

## 2026-11-28 真机反馈八：气泡选字 / 滑动挪光标

- **长按气泡滑动的初始位置**：候选气泡（`CandidateBubble`）的命中原先按「手指为气泡中心」算槽位、显示却固定面板居中，
  按键气泡（`ChoicePopup`）的命中按显示的槽位算、但气泡贴边夹紧时默认高亮项不在手指下——两处都是第一下手就先跳到另一侧
  （真机：明明向左滑，看着先向右划一下）。现在都改成按「相对按下点的位移」映射（按下点就是默认高亮项），
  向左滑只往左、向右滑往右，滑出两端才取消。
- **键上直接滑动挪光标**：长按到点之前滑动进光标移动状态（横竖锁轴，`ImeSession.moveCursor` 调
  `InputClient.moveCursor` 1 上 / 2 下 / 3 左 / 4 右），长按弹出气泡后再滑才是选字符；原先的横滑选字去掉。
  九宫格 / 数字键盘左列键传 `cursorDrag: false`，上下滑仍留给列滚动；组字中不挪光标。
- **气泡选字母的落地**：九宫格小写字母直接进拼音（`inputChoice` 不再在九宫格字面上屏，与敲键一致，
  没在组句也开始组字）；注音方案下气泡里选的字母（大小写都算）直接上屏，不进注音组字。

## 2026-11-27 真机走查修复：候选条闪烁 / 安全粘贴 / 按键反馈

- **候选条闪烁**：`StripRenderer` 原先每帧 `createPixelMapSync` 后先写 `STRIP_PIXELMAP` 再写 `STRIP_META`，
  中间存在「新位图 + 旧命中区」的一帧，加上 `ImeState.applyFrame` 连写多个 AppStorage 键，`CandidateBar`
  一轮按键重建多次。现在合成 `StripSnapshot`（pm / meta / background / preedit / candidates / notice）一次写进
  `ImeState.STRIP`，候选条只订阅这一个键；`onScroll` 的弃用警告仍在（跟踪横滚偏移用），不影响功能。
- **条底色偏淡蓝**：`CandidateBar` 原先拿 `palKey`（键盘键面）当条底，位图没铺满处与渲染器的
  `StripMeta.background`（主题 `surface`）不一致。现在直接用快照里的 `background`。
  同时 `Palette` 去掉硬编码的 `qingjian`，改读 `ImePrefs.theme()`，主题 / 候选字号改动经
  `ImeSession.applyAppearance()` 即时刷新键盘配色与候选条——之前候选条跟随所选主题、键盘却永远青简绿，
  选「大肥鱼」这类浅蓝主题时两边明显不同色。建 PixelMap 时显式声明 `AlphaType.PREMUL`。
- **安全粘贴**：工具栏改成横向 `List`（超宽可左右滑），首格用系统 `PasteButton`（参考
  `C:\Users\cfsyw\DevEcoStudioProjects\inputMethod-ohos` 的 `pages/toolbar.ets`）。应用级输入法不能用普通
  Button 直接读剪贴板；授权成功后 `ImeSession.safePaste()` 调 `pasteboard.getData()`，入历史并上屏，
  空内容或失败退回历史最近一条（失败时提示开启完整体验模式）。老用户已存的工具栏在
  `ImePrefs.loadIntoStorage` 里补上 `safepaste`，定制工具栏仍可增删。
- **声音与振动**：同样参考简单输入法的 `pages/SoundPool.ets`，但音效是自己合成的短 PCM WAV
  （`rawfile/key_tap.wav` / `key_delete.wav`，避免引入外部许可素材）。`KeyFeedback` 在扩展 onCreate 建一个
  SoundPool 复用，按下键（`KeyCap` 的 `TouchType.Down`）播放，删除键用另一音色；`vibrator.startVibration`
  按 `keyVibrateLevel` 的 轻/标准/重 给 12/26/40ms。新增 `KEY_CLICK_SOUND` 开关（A4 与 K16），
  `ohos.permission.VIBRATE` 已声明；基础体验模式下系统禁用扬声器 / 振动 / 剪贴板，`PanelController.fullAccess()`
  统一判断后静默降级。`media` / `audio` 的 syscap 警告是真机不支持的设备会走降级分支。
- **候选条高度（二次走查）**：原型常量 46vp 只够拼音行 + 候选，渲染器位图还带译文行，被
  `.clip(true)` 裁掉，看着像「候选挡一半、译文看不到」。现在 `StripSnapshot.contentH` 带位图实际高度
  （vp，不低于 46），`CandidateBar` 按它撑开、顶区高度写进 `ImeState.TOP_STRIP_H`，三个键盘组件订阅它，
  `keyboardAreaVp` 按顶区实际高度缩键高，底行不会被挤出面板。展开面板仍照原样显示完整译文。
- **工具栏按钮等宽**：安全粘贴（PasteButton 需要实底，最小 50vp）与其余工具统一 50vp，横滑列表里一样宽。
- **剪贴板 → 常用语**：安全粘贴的结果经 `ImeSession.addClip` 入剪贴板历史；剪贴板条目的「常用语」不再直接
  静默添加，改为带原文进 `PhraseEditor`，确认并可选填输入码后再存。
- **三次走查（尺寸 / 气泡 / 剪贴板 / 深色）**：
  - 候选条**不再随位图变高**（顶区一变大就把键盘挤得没法打字）：位图整体等比缩小到 46vp 内，
    `showScale()` 同时用于显示与命中区换算，拼音、候选、译文都留在同一张图里；拼音放悬浮面板的方案不需要了。
  - 长按候选弹译词气泡（对标安卓 `CandidateBarView`）：新增 `CandidateBubble`（纯逻辑）+ `CandidateBar` 的
    350ms 长按 / 横滑 / 抬手分流（译词上屏或 `forgetCandidate`）。气泡画在候选条下方、盖住键盘第一行，
    x 夹在面板内，不溢出输入法窗口；数据从 `ImeState.CANDIDATE_FULL` 的完整候选取（`senses/forgettable`）。
  - **剪贴板记录看不到的根因**：Rust `ClipboardItem.image: Option<String>` 序列化成 `null`，
    `ClipboardStore.reload()` 只认 `undefined`，把文字条目全过滤掉了。改成两者都认。
  - 安全粘贴按钮背景改用 `palKey`（与工具栏卡片同色），宽度与其它工具一致 50vp。
  - 深色模式：外观页读系统 `colorMode` 给主题格子推对应外观的 palette，兜底色与 `dark/element/color.json`
    的 `ime_*` 对齐；键盘侧 `Palette` 早已按主题 + 系统深浅推色。
- **四次走查（条高随字号 / 拼音钉住 / 气泡撑高）**：上轮「位图等比缩小到 46vp」的方案废弃——
  `ImageFit.None` 是按原始像素绘制再居中裁剪、根本不缩放，导致拼音被裁掉、候选左右错位、点击命中区全错。
  现在完全对标安卓 `CandidateBarView` / `CandidateStrip`：
  - **条高随候选字号档**：内容高度 = 62 × max(1, 档)（安卓同款公式），工具栏 / 候选条 / 提示条三者同高，
    档位写在 `ImeState.CANDIDATE_SCALE`，`applyAppearance()` 即时发布，键盘 `keyboardAreaVp` 按它扣顶区，
    设置页改完键高立即重排。
  - **位图 1:1 原尺寸贴**，不再缩放；拼音行那一截钉在视口顶端不随候选滚（安卓同款），候选 + 译文那截
    进 Scroll 横滑（位图用 `position` 上移拼音行高度裁出）；emoji 补绘字号 19 × 档。
  - **命中区换算**：拼音行用视口坐标（不滚，不加滚动偏移）；候选区 x 加 Scroll 偏移、y 加 `candidates_top`。
  - **气泡不再把键盘压下去**：ArkUI 的 Stack 会把 `position` 定位的子组件算进内容尺寸，气泡（56vp，
    y=条高+4）把 Stack 撑高、顶区变高挤压键盘——Stack 高度钉死为条高即修复。
- **功能面板设置入口合并**：「键盘设置」tab 与宫格里的「设置」进面板内同一个设置页（SettingsNav 根列表），
  原 tab 里的快捷开关（震动 / 声音 / 气泡 / 全面屏适配 / 换语言保留中文）并进根列表顶部「键盘」组；
  齿轮按钮维持只提示「完整设置在青简应用里」。两个入口都保留。
- **键盘深色模式**：输入法扩展的 `onConfigurationUpdate` 常收不到系统深浅色切换，配色又只在 onCreate 算一次，
  系统切深色后键盘还是白的。现在面板每次弹出（panel show / keyboardShow / inputStart）都重读
  `resourceManager.getConfigurationSync()` 刷一遍配色，深色模式切换后的第一帧就是对的。
- **长按气泡防误触**：长按延迟 350ms → 600ms；气泡纵向移到键盘区正中（`bubbleY()` 按 PANEL_H 居中），
  不再贴在候选条下面被手指挡住；横向显示固定面板居中（命中改按相对按下点的位移，见 2026-11-28 一节）。
- **长按气泡防误触**：误触的根因是计时方式——Down 直接覆盖 `holdTimer` 且回调里读最新 `pressedIndex`，
  快速连点时旧计时器在下一次按压期间到期就被判成长按。改为按压序号（`tapSeq`）：按下清旧计时并发号，
  到期核对立刻这一下还按着才弹；抬手 / Cancel 也递增序号兜底。延迟回到 500ms（系统长按阈值量级）；
  气泡纵向移到键盘区正中（`bubbleY()` 按 PANEL_H 居中），横向以按下点为零点算位移，
  显示固定面板居中（`drawLeft`），不随候选 / 手指位置变。
- **点候选莫名上屏英文的根因**：鸿蒙端点击命中把「译文格」也算进去且优先匹配（hitAt 先命中 sense），
  手指点候选时碰到词下面那条译文区就直接 selectTranslation 上屏英文。安卓 `indexAt` 只按 x 找
  词格命中（sense == null，不看 y），译文只能从长按气泡选——鸿蒙已对齐：`wordHitAt(x)` 点击与
  长按目标都只认词格，点候选永远上屏中文词。
- **构建**：`hvigorw --mode module -p module=entry@default assembleHap` 通过；未做真机验收。

## 2026-11-27 M3–M6：方案 / 面板 / 设置 / 云端与语音

M3–M6 一次做完（明细与未完项见 ohos-core.md 各节），**还没过真机验收**。踩坑与决定：

- **出口层分了三个文件**：`out.rs`（会话操作与手势）之外新增 `panels.rs`（面板目录 / 剪贴板 / 常用语）、`store.rs`（设置页数据：统计 / 生词本 / 词库 / 学习数据）、
  `cloud.rs`（云端与语音）。语义逐条对齐安卓 `jni/` 同名模块，NAPI 包装在 napi_init.cpp 用形状通用的封装（`FrameStrOp` / `Str3JsonFn` / `BoolOptStrOp`…），
  新出口只加一行声明 + 一行注册。可空配置（云端 / 语音 settings）走 null 指针 = 「没配」。
- **设置落 ArkTS preferences（`ImePrefs`）**，不进 Rust 配置：影响候选的项（模糊音、纠错、词库域…）由 `optionsObject()` 拼成 `InputOptions` JSON
  经 `set_options` 整份交引擎（与安卓同构），键面 / 工具栏 / 主题这类纯 UI 项留在壳侧。写盘同步走 `putSync + flush`（KeyboardController 非 UI、启动早期就要读）。
- **主应用与扩展是两个沙箱**：preferences 与学习数据都先试共享沙箱（module.json5 配了 `dataGroupIds: ["qingjian_shared"]`，
  `preferences.getPreferencesSync({dataGroupId})` 与 `context.getGroupDir()` 失败就退回本沙箱，不报错）。
  **data-group-id 还没在 AGC 申请**（「开放能力管理 → 输入法应用内数据共享」，1–3 工作日），批下来前主应用的统计 / 生词本读到的是空的，属预期降级。
- **词库导入的跨沙箱通路**：主应用只负责把用户选的文件拷进共享沙箱 `incoming/`，扩展 `ImeDataSync.sync()`（onCreate）逐个调 `dictionaries` 出口导入
  （转 .qj 进扩展 user/dicts/）、删源文件、把结果写 `manifest.json`。通讯录同理：`contacts.selectContacts` 用户手动选（批量读取鸿蒙不开放，
  免了敏感权限），写 contacts.json，扩展读进 `set_contacts`。
- **Asset Store Kit 当密钥库**（`SecretStore`，`@kit.AssetStoreKit` 的 asset add/get/remove）：api_key 只进系统级加密存储，
  `CloudSettings` / `VoiceSettings` JSON 只在调 `qj_set_cloud` / `qj_set_voice` 那一瞬间含明文。配置的明面部分（base_url / model / 开关）存 preferences。
  asset 的 SECRET 是 Uint8Array，读出来用 `util.TextDecoder` 解。
- **翻译用独立句柄**：`qj_create_translation` 建 `assemble_translation` 的轻量 Engine（快捷翻译条的 `ImeEngine.translationHandle`），
  `translate` / `pollTranslation` / `cancelTranslation` 按句柄非零路由过去，主会话的云联想词槽不受影响。Wi-Fi 限制按 `connection.getNetCapabilities`
  的 `NET_CAPABILITY_NOT_METERED` 判，判不出按允许（不拦）。
- **语音录音**：AudioCapturer 16 kHz / 单声道 / S16LE，4096 字节块 `read` 循环转发 `qj_voice_feed`（NAPI 直接传 ArrayBuffer），
  200 ms 定时器 `qj_poll_voice` 取 `{kind, text}`（partial / final / error）。权限 `ohos.permission.MICROPHONE`（module.json5），
  没授权 `start` 返回 false，VoicePanel 显示红字。
- **设置在键盘面板里就有一份**：`SettingsNav`（`ets/settings/`）被主应用二级页与 `SettingsPanel`（K16「设置」格）共用；
  扩展里 `allowImport=false` 隐藏导入 / 通讯录（安全模式管控），其余就地可用。两边改的是同一批 AppStorage 键，改动即时生效。
- **hvigor 命令行**：`hvigorw assembleHap` 要 `DEVECO_SDK_HOME` 指到 `DevEco Studio/sdk`（system env 没配时只报 00303217），Path 加上
  `tools/node` 与 `tools/hvigor/bin` 即可脱离 IDE 构建。
- **store 出口的二次序列化坑**（真机炸过首页）：`store.rs` 第一版把 `stats_json` 等**已经序列化好的 JSON 字符串**再过一遍
  `serde_json::to_string`，壳拿到的是「JSON 字符串的 JSON 字符串」，`parseJson` 出来是 string 而不是对象——`s.today.hanzi` 直接
  TypeError。修法是 `read_json`（闭包返回 `String` 原样 `to_ptr`）；判据：调内核 `*_json` 函数的出口直接回字符串，自己 `serde_json::to_string`
  结构体的出口才算「序列化一次」。首页的 `s.today` 顺手加了可选链兜底。
- **hvigor 不重编 Rust 的坑**：CMake 对 Rust 产物的 DEPENDS 是 configure 时的 GLOB，改了 Rust 源有时 ninja 不重跑 cargo（链接报
  `undefined symbol: qj_*` 但 `cargo check` 是好的）。清掉 `entry/.cxx/**/rust/` 再 `hvigorw` 就会重编。

## 2026-11-27 M1+M2：引擎接入与候选条渲染

Frame JSON 驱动 UI（M1）与 Rust 位图候选条、字体清单、键盘配色（M2）。**已过 hvigor 构建，真机验收（真词库候选 / 学习落盘 / 位图与安卓对照）还没做**，验收清单见 ohos-core.md。

- **框架没有 setPreviewText**：`inputMethodEngine.InputClient` 只有 insertText / deleteForward / getForward / getBackward 等，没有组字预览接口。Frame 的 `preedit` 只画在候选条（自己的面板）里，不上输入框；上屏一律 insertText，`replace` 先 deleteForward 再插。harmony-ui.md 的对接表已改。
- **出口对齐安卓**：M1 第一批（push/backspace/select/space/enter/escape/cleared/moveCaret/setNineKey/…）+ `hasOffer`（候选条上放着「撤销」、电话邮箱时删除先收起它们，同安卓 Composer）。`qj_render_strip` 里顺手把视口内候选按「看到过」记进生词本（同安卓 strip.rs）。
- **ImeEngine 只剩接口位置**：类名与位置保留，实现全换成 Native 出口的薄封装；`code` 字段与演示词表删了，组字串在引擎里，壳只看 Frame 的 preedit / candidates。九宫格开关跟键盘形态走（`setMode` / `backToPrevMode` / `switchKeyboard` 里同步 `setNineKey`）。
- **位图候选条**：`StripRenderer`（renderStrip → copyStrip 进 ArrayBuffer → `image.createPixelMapSync`）写 AppStorage，`CandidateBar` 贴图。注意 `createPixelMapSync` 的 `srcPixelFormat` 是**传入数据**的格式（渲染器出预乘 RGBA，传 RGBA_8888）、默认预乘 alpha 正好。命中区点击、拼音行 `preedit_edges` 挪光标直接用 StripMeta 的像素坐标（位图像素 = vp × density）。画不出（句柄 0 / 字体没起来）退回 ArkTS 按 Frame JSON 自画——兜底也是设置应用预览页用的路径。
- **拼音行钉住没做**：安卓把 preedit 行钉在视口、候选行单独横滚；鸿蒙第一版整张位图一起滚（Scroll 套 Image），拼音行点选仍可用（edge 找最近缝）。要钉住得像安卓那样拆两段画，等真机看了效果再说。
- **emoji 壳补绘**：StripMeta 的 `emoji` 下标（渲染器画不出 COLRv1 时占位），ArkTS 按 wordRect 叠 Text 补画（#902 同款），鸿蒙 emoji 字体（HmEmojiColor / HarmonyOS_Sans_Emoji）能不能画要真机实测。
- **键盘配色**：`keyboardPalette` 出的 `KeyboardColors` 写进 AppStorage 的 PAL_* 键，组件 `@StorageProp` 订阅（16 个组件的 `$r('app.color.ime_*')` 全换掉了，`ime_danger` 保留资源）。两个深浅色 API 的枚举不是一套：`getConfigurationSync().colorMode` 是 `resourceManager.ColorMode`（DARK=0），`Configuration.colorMode`（onConfigurationUpdate）是 `ConfigurationConstant.ColorMode`（COLOR_MODE_DARK=0），混着比编译不过。
- **`Scroll.onScroll` 已弃用**（跟踪横滚偏移算点击坐标用），编译只是 WARN，后续换 `onDidScroll` 或 ScrollController。
- **Rust cdylib 必须写 SONAME**：Rust 编的 `.so` 默认没有 SONAME，CMake 链 IMPORTED 库时 ld 把 `NEEDED` 记成构建期的相对路径（`rust/<target>/release/libqingjian_ohos.so`），真机上按这个名字找不到库，dlopen 失败——ArkTS 侧 `import native from 'libentry.so'` 拿到的模块对象是 `undefined`（不抛错），第一次碰 Native 就 TypeError，输入法扩展 onCreate 炸掉起不来（"panel is null"）。修法：CMakeLists 生成的 cargo config 里给两个 target 都加 `-C link-arg=-Wl,-soname,libqingjian_ohos.so`，`NEEDED` 落成纯文件名、按 HAP libs 目录平铺解析。真机首验（2026-11-27）就栽在这。
- **`.so` 加载失败的降级**：libentry.so 加载不上时模块对象是 `undefined` 而不是抛错，所以 Native.ets 每个出口都带 `native === undefined` 守卫退回安全值（create 返回 0、帧出口返回 null、palette 返回 null），壳按「引擎没装好」降级：字母原样上屏、ArkTS 自画候选、内置兜底色，输入法不崩。
- **READ_PASTEBOARD 编译 WARN**：`pasteboard.getData` 普通应用拿不到权限，静默退化（harmony-ui.md 已记录），维持现状。

## 2026-11-27 M0：Rust 内核接入

`.so` 装配、交叉编译、hvigor 接线与 NAPI 冒烟。要点在 crate-notes 的 `apps/ohos` 一节，这里记坑：

- **路径带空格**：DevEco SDK 装在 `D:/Program Files/...`，cargo 的 `RUSTFLAGS` 环境变量按空格切分、不解析引号，`--sysroot` 会碎掉。交叉编译的 linker / rustflags / CC / AR 全写在 `apps/ohos/core/.cargo/config.toml`（TOML 数组不吃空格亏），由 CMakeLists 配置阶段生成、不入库。cargo config 按调用 CWD 向上发现，构建时要 `WORKING_DIRECTORY` 在 crate 目录里跑。
- **NDK 的 target 封装是 sh 脚本**：`llvm/bin/aarch64-unknown-linux-ohos-clang` 在 Windows 用不了，直接用 `clang.exe` 带 `--target` 与 `--sysroot` 参数，效果一致。
- **rust-toolchain 升 1.97.1**：rustup 镜像（mirrors.hust）上 1.96.0 的 `x86_64-pc-windows-gnu` 包 404，每次 rustc 调用都会触发下载重试。
- **edition 2024**：workspace 用 edition 2024，C 出口要写 `#[unsafe(no_mangle)]`（裸 `#[no_mangle]` 是硬错误）。
- **napi_get_value_string_utf8** 的缓冲区参数是 `char *` 不是 `const char *`（比 NAPI 标准严），`std::string::data()` 返回 const，要 `&s[0]`。
- **rustls / ring 一次过**：`qingjian-predict` 的 rustls（ring 编 C）在 `aarch64-unknown-linux-ohos` 交叉编译无补丁直接过，整棵依赖树 release 编 2m31s。`x86_64-unknown-linux-ohos`（模拟器）同配置也过。
- **IMPORTED 库会进 HAP**：CMake 里 `add_library(qingjian_ohos SHARED IMPORTED)` 链进 entry 后，hvigor 的 `ProcessLibs` 把 `libqingjian_ohos.so` 拷进包里，不用手工塞。
- **ArkTS 接 NAPI 的类型**：`.so` 的类型声明放 `cpp/types/libentry/Index.d.ts`（oh-package 已有 `libentry.so → file:./src/main/cpp/types/libentry` 映射），ArkTS 侧 `import native from 'libentry.so'` 直接得类型；`.ets` 里对 native 返回值 `as ESObject` 会撞 `arkts-no-any-unknown`，帧 JSON 用 `JSON.parse` 转接口。
- **OpenMode 截断常量叫 `TRUNC`** 不是 `TRUNCATE`（`@ohos.file.fs`）。
- **shell 的 `ime enable/activate` 静默失败**（exit 0 无输出、不生效）：切输入法要系统设置或应用引导页，当前切换输入法没有可靠的命令行验证路径。
- **分支遗留**：`bd2e8e3a 优化ui` 提交时 ImeSession 调的 `PanelController.applyKeyboardScale` 与 SymbolPanel 用的 `SymbolData` 三个导出不存在，构建本来就是坏的；本次补齐（PanelController 加 `syncPanelSize` / `applyKeyboardScale`，SymbolData 加 catalog.tsv 装载）。
- 构建命令（命令行，Windows）：

```sh
$env:JAVA_HOME = "D:/Program Files/Huawei/DevEco Studio/jbr"
$env:DEVECO_SDK_HOME = "D:/Program Files/Huawei/DevEco Studio/sdk"
$env:Path = "D:/Program Files/Huawei/DevEco Studio/tools/node;$env:Path"
D:/Program Files/Huawei/DevEco Studio/tools/hvigor/bin/hvigorw.bat --mode module -p module=entry@default assembleHap --no-daemon
hdc install -r entry/build/default/outputs/default/entry-default-signed.hap
```
