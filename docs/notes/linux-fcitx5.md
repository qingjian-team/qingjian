# Linux Fcitx5 候选窗

2026-11-05：五笔、自制方案与导入形码词库已接入共用 Server；纯五笔自动上屏、顶字与下一段预编辑共存由 `code-server` CTest 覆盖。方案切换清理、安装资源和隔离 GTK3 实测见 [linux-wubi.md](linux-wubi.md)，不包含辅码或字根图。

Linux Server 在 `[predict] enabled = true` 且密钥可用时接入共享的 `CloudPredictor`，沿现有 Poll 帧返回异步云端候选和整句补全。云端词只补第一页末尾未被用户选中的格，默认面板用 ☁ 标记词并在辅助行显示整句；会话切换、失焦和隐私边界会作废旧结果。Fcitx5 插件从有效的 `surroundingText()` 读取应用光标前后文，跳过选区并各截取最多 80 字；Server 在敏感输入中忽略它。不做云端译词兜底；`[predict]` 配置热加载会重建客户端，撤销旧请求、翻译评审与所有会话中的旧云候选。Fcitx5 的 Sensitive、Password、Disable 能力由插件上报给 Server。

输入模式、组句、选词、翻页、隐私和失焦提交仍由 Server 处理。Fcitx5 插件可把 Server 帧交给 `qingjian-render-ffi`，在 X11/XWayland 用 XCB 展示位图，在 GNOME Shell 50 Wayland 通过用户扩展展示位图。GNOME 的 IBus 兼容前端也通过同一扩展展示，焦点凭证或几何条件不满足时回到 Fcitx5 默认候选面板。Fcitx4 仍使用框架面板。
KDE Plasma Wayland 用 layer-shell overlay 表面展示位图（`panel/backend/wayland/`）：不抢焦点、贴最上层。Qt / GTK 输入模块上报的光标矩形是窗口相对的（`RelativeRect` 能力），用 `org_kde_plasma_window_management` 的活动窗口客户区几何换算成全局逻辑坐标；KWin 只向桌面文件声明了 `X-KDE-Wayland-Interfaces=org_kde_plasma_window_management` 的进程暴露该协议（`org.fcitx.Fcitx5.desktop` 已声明）。只在 layer-shell 与 Plasma 窗口管理都可用时启用自绘承载（KDE）；其他 Wayland 桌面保留框架面板。窗口管理可用但活动窗口几何暂时缺失时退到活动窗口所在输出的左下角。栅格倍率按 wl_output 物理模式 / xdg_output 逻辑尺寸算（分数缩放下 wl_output.scale 只是整数 hint；KWin 绑 version 3 不发 xdg_output.done，尺寸到了就算就绪；旋转输出交换物理宽高）。隐藏贴 1×1 全透明缓冲并清空输入区：KWin 对空缓冲提交发 `closed` 并作废 layer 表面，不能靠空提交复用；首帧/重建表面时等与期望尺寸一致的 configure 回执再贴图，旧 configure 只 ack 不响应；已配置表面尺寸变化时直接贴新缓冲并在 configure 到达时 ack。GNOME 不提供 layer-shell，探针落空后仍走扩展。
KDE 上有三类上下文，分别走不同的承载：

- Qt / GTK 输入模块（`dbus` 前端，`RelativeRect`）：上面的 layer-shell + Plasma 窗口几何。
- XWayland 应用（如 Electron 的 WorkBuddy）：`x11:` display 走 XCB，光标矩形是 X11 root 逻辑坐标。KDE 下不能再走 GNOME 扩展的 `xwaylandRaster`（KDE 没有 GNOME 的 monitors，会报 `scale_unresolved` 并退回框架面板）；按 `XDG_CURRENT_DESKTOP` / `KDE_FULL_SESSION` 识别 KDE，即使自绘 Wayland 连接短暂断开也继续用 XCB。X11 root 与 Wayland 逻辑输出同尺寸，栅格倍率用 `context->scaleFactor()`（XWayland 由 KWin 按输出缩放）；只有非 KDE 会话才尝试 GNOME 的 root→Shell 换算。
- 原生 Wayland 的 text-input-v3 应用（Chrome / DeepSeek Harness）：fcitx5 的 `wayland` 前端不提供 `cursorRect()`，只能靠 `zwp_input_panel_v1` 的 overlay 表面让 KWin 贴到文本光标；候选窗按 `cursorRect` 是否为空且非 `RelativeRect` 选择 overlay。overlay 表面用 `wp_viewporter` 裁掉左侧与上下多余阴影，让内容区左缘对齐光标、上下各只留 `CaretGap`（4 逻辑像素），保留右侧阴影；点击坐标加回裁剪原点。KWin 下方放不下时会把整块表面底边贴到光标上沿，底部只留 `CaretGap` 后上翻时内容区同样贴着输入行（原先保留整块底部投影，上翻会多出一个阴影高度的空隙）。合成器没有 input-panel 协议时回退框架面板，不再落到左下角。
- `RelativeRect` 上下文（GTK/Qt）如果没有光标矩形，也回退框架面板；不再用左下角兜底。

`WaylandBridge` 由进程长期持有（探针、layer-shell 与 input-panel 共用同一连接）；连接断开时后端先判断 `healthy()` 再销毁代理，避免在 libwayland 已释放代理后访问悬空指针。

后端创建时记下连接代次（`WaylandBridge::generation()`）；bridge 断开重连会递增代次，旧后端在 `stale()` 时被控制器丢弃且不再销毁旧代理，避免重连成功后对悬空代理调用 `destroy`。
连接、断开与协议错误会以 `Qingjian wayland bridge:` 前缀写到 stderr（见 `fcitx5.log`），便于区分重连与普通面板回退。

KWin 6.7 的 `KWinDisplay::allowInterface` 会把 `zwp_input_panel_v1` / `zwp_input_method_v1` 过滤给输入法连接或声明了 `X-KDE-Wayland-Interfaces` 的客户端；KWin 自启 fcitx5 时它拿到 `WAYLAND_SOCKET` 输入法连接，本机用 systemd 手工启动的普通 `wayland-0` 连接实测也能绑定（classic 面板与 overlay 都正常），换合成器或启动方式时先用 `WAYLAND_DEBUG` 确认。

从 Fcitx5 面板切回自绘时，先向原面板立即发送空帧，再注册自绘回调。GTK 输入模块需要收到空帧才会撤下客户端候选弹窗。GNOME 扩展只在相关窗口失焦或关闭时撤销焦点凭证，避免 GTK 候选弹窗正常关闭时中断自绘接管。

GNOME 扩展要先确认候选窗该贴在哪个窗口（`extension/identity.js`），两条通道的依据不同：

- 应用自己的 Fcitx5 输入模块（`dbus` 前端，GTK / Qt / Firefox）：按键会留在窗口的 user-time 上，按时间与键码对上就签发凭证。打得快时候选帧可能晚于后一个键，在半秒内的记录里找。
- GNOME 自带的 IBus 通道（`ibus` 前端，VS Code 等 Chromium 内核的应用）：按键被 Shell 的输入法代理先收走，窗口上没有记录，帧里也没有时间与发送方。改问 `Main.inputMethod.currentFocus`；Shell 自己的输入框拿着焦点（`key_focus` 不为空）时不签发。

摆位按位图里的内容区对光标，四周的投影可以伸出工作区。每次提交只画一张位图，没有逐帧重画，所以渲染 FFI 一律关掉主题动画。

Linux 自绘渲染以 1600 × 900 像素和当前输出的可用尺寸取较小值。普通竖排候选在高 DPI 下可能超过这个范围，渲染器会按宽、高中更紧的一边等比重排，保留整页候选、点击区域和义项曝光。

## 构建与测试

配置与资源热加载由 `qingjian-reload` 后台任务完成扫描、解析和加载，输入线程只轮询已就绪的结果。任务未完成时继续使用旧资源，最多一批在途；完成后至少间隔一秒启动下一批，等待结果时以 20 ms 节拍轮询。启动时的首次装配仍在监听 socket 前完成。后台任务耗时达到 100 ms 会记录 `configuration scan and loading slow`，不记录输入内容。Fcitx5 的 IPC 另由插件后台线程收发，框架事件线程不等待 Server；Fcitx4 与 IBus 的传输方式不变。

需要 Rust 1.100、Python 3、pkg-config 与 OpenSSL（`libssl-dev`，云服务依赖的 TLS 绑定要它）；**fcitx5 那一支**另外要 CMake 3.16、C++20 编译器与 Fcitx5 Core/Config/Utils、nlohmann-json 的开发包（插件是 C++）。装有 `xcb`、`xcb-render`、`xcb-randr` 开发包时编入 X11/XWayland 承载；装有 `wayland-client`、`wayland-protocols` 与 `wayland-scanner` 时编入 Wayland layer-shell 承载（KDE Plasma Wayland）；缺少时仍可编译 GNOME 后端并回退 Fcitx 面板；**IBus 那一支**是纯 Rust，只要机器上有 ibus-daemon。`install.sh` 开头会检查并列出缺的，缺省 `--frontend auto` 是「能装的都装」，装不上的那一支会明说跳过。
自绘界面要有 UI、CJK 与彩色 emoji 字体（`fonts-noto-core` / `fonts-noto-cjk` / `fonts-noto-color-emoji`，或系统里别的字体）：`bamboo-slip` 的 `fonts/linux.rs` 先查 Noto 的常见路径，没有再问 `fc-match`，`fc-match` 也没有就扫标准字体目录。一个 UI 字体都找不到时 `FontLibrary::system` 返回 `NoUiFont`、程序起不来，缺 CJK 或 emoji 则不崩但中文界面文字与表情画不出来。`install.sh` 用 `fc-list` 判断缺不缺，因为 `fc-match` 找不到时也会给一个凑数的。
构建最低 API 为 Fcitx5 5.1.8，CI 使用 Ubuntu 26.04 的 Fcitx5 5.1.19；Ubuntu 24.04 自带的 5.1.7 不满足要求。
桌面运行已验证的范围见下文，构建版本门槛不代表全部桌面已验收。

```sh
cargo test -p qingjian-linux-server --locked
cargo test -p qingjian-render-ffi --locked
cargo fmt --all --check
cargo clippy --workspace --exclude qingjian-macos --all-targets --locked -- -D warnings
cargo test --workspace --exclude qingjian-macos --locked
cargo build -p qingjian-linux-server --locked
cargo build -p qingjian-render-ffi --locked
cmake -S apps/linux/fcitx5 -B target/fcitx5-render -DCMAKE_BUILD_TYPE=Debug -DBUILD_TESTING=ON \
  -DQINGJIAN_RENDER_FFI=ON -DQINGJIAN_GNOME_BACKEND=ON -DQINGJIAN_X11_BACKEND=OFF -DQINGJIAN_WAYLAND_BACKEND=ON \
  -DQINGJIAN_RENDER_FFI_LIB="$PWD/target/debug/libqingjian_render_ffi.a"
cmake --build target/fcitx5-render --parallel 2
ctest --test-dir target/fcitx5-render --output-on-failure < /dev/null
node apps/linux/gnome/test.mjs
python3 apps/linux/tests/installation.py
```

CTest 的 `real-server` 实际运行 Rust Server 并通过 InputContext 输入与点击，默认二进制位置 `target/debug/qingjian-linux-server`。
自定义 Cargo target 时传 `-DQINGJIAN_SERVER_EXECUTABLE=/绝对路径/qingjian-linux-server`。
隔离 C++ 测试需要安装 Fcitx5 开发库。GNOME 扩展逻辑测试用 Node.js，不需要桌面总线。`apps/linux/gnome/extension` 当前声明 Shell 50；真实 Shell 会话需要在更新扩展后注销并重新登录验收。

## 协议与状态

同用户 Unix socket，长度前缀为 4 字节小端，单消息上限 16 MiB。Fcitx5 后台线程每次收发共用 5 s 截止时间，每 20 ms 检查退出取消；这不是 UI 等待时间。同步兼容接口保留 200 ms；框架按键仅对声明 `KeyEventOrderFix` 的 `dbus` 前端普通输入键走异步 `filterAndAccept() + forwardKey()`，而 `ibus`、`wayland`、`wayland_v2`（#1254）、`xim`、无 `KeyEventOrderFix` 的 `dbus`（GTK4）以及 `Ctrl`/`Alt`/`Super`/`Hyper` 快捷键统一复用同一 FIFO 队列经 `nativeKey` 同步返回消费结果（最长等 200 ms），避免 `forwardKey` 丢键、丢修饰键或丢失原事件时间戳。
插件后台独占一条连接，每个 InputContext 分配独立、递增的 session ID。主线程保存最多 1024 项待发送事件，每次只有一个在途事务，通过 `EventDispatcher` 按顺序应用响应；后台不访问 InputContext。按下、抬起、候选点击、选区回答与显示确认使用同一队列，显示确认与选区回答先于后续按键，Poll 仅在空闲时发。焦点、重置、隐私或上下文销毁使旧按键、点击与响应失效；仍存活上下文的 Focus / Capabilities / Reset / Deactivate 边界事实继续按序送达，防止快速切回后残留旧组句，过期边界响应不展示。退出时取消等待再回收线程。
每个会话先 `OpenSession` 校验共享协议版本（`PROTOCOL_VERSION`），再协商 `LinuxHello` v3，携带 session/generation/context，返回会话编号和既有预编辑设置。
首次能力确认前不接受输入；握手与能力状态逐会话保存。同一连接支持超过 64 个上下文，64 条连接的资源保护不限制单连接会话数。
Linux 的首个回包仍是含 `linux_ui` 的 `Update`，不额外发送 Windows DLL 使用的 `SessionOpened`；旧版插件的协议 7 / 8 连接会被拒绝，升级时需同时更新 Server 与插件。
旧版本、损坏响应、后台收发超时或队列溢出使连接代次失效并清空显示与排队事件；下一次请求重新连接。已建会话在途断线时只按失败清理、不重放未确认请求；空闲期间断线（Server 退出或重启）在发送前用 `Connection::stale` 探到，请求还没发出，未发出的按键带进新会话按序重发，Fcitx4 与 IBus 前端同样先探测再发；未建会话且 Server 根本不可达（服务未启动或已退出）时直接放行按键给应用，待 Server 重启后自动重连恢复。只有 Server 明确回复 Passthrough（或未建会话连不上）才交还应用，短暂卡顿则保留顺序等待处理。
插件先交付有效上屏，再清空或更新预编辑，避免 Chromium 原生 Wayland 在这两步倒置时重复上屏（#213）。
上屏与显示回调都可能同步重入；上屏前和重画前检查上下文存活、连接代次、生命周期、显示修订号与帧身份，以及焦点和能力。
上屏回调内的新按键即使不改变生命周期，也会使旧帧失效，外层不得覆盖新组句。已交付的上屏不撤销、不重放；重入或显示失败后仍保留已接受按键的 Consumed 结果。

Fcitx5 的 `AltTriggerKeys`（缺省 `Shift_L`）在 PreInputMethod 阶段处理，松开左 Shift 时先切到第一个输入法，插件与 Server 都拦不住；`[shortcut] switch_mode` 只管 Fcitx 放进来的键，用户文档写了清空这项的方法。
同一上下文停用后保留会话和中英模式；Reset 只丢弃输入。Password / Disable 关闭目标会话，恢复普通输入后分配新编号。
销毁上下文时撤销安全引用并排队 CloseSession，由事件循环延迟发送，不阻塞析构，也不关闭其他会话。
共享连接故障先让全部会话失效，再清理各自显示；清理回调期间不重连。

LinuxEvent 转发能力、按下 / 释放、焦点、停用原因、客户端预编辑事实、带帧身份的候选点击和翻页。按键事件可带应用前后文；旧插件省略此字段时 Server 仍可解析。焦点恢复不会复用旧前后文；候选点击不向云联想复用旧前后文，仅在部分上屏后仍有未完成组句时将刚上屏的字追加到当前组句的本地重排前文缓存。
选区翻译使用 `[shortcut] translate_selection`（Linux 缺省 `Alt + Shift + T`）；新插件在按键事件标记 `selection_supported`，Server 只向支持的插件返回 `RequestSelection`，兼容旧插件。插件从有效的 `surroundingText()` 读取最多 500 字选区并回 `LinuxEvent::Selection`。评审候选无预编辑，返回帧的 `translation_pending` 让插件在「翻译中…」期间轮询；提交前再次核对选区文字和光标位置。焦点、隐私、Reset、停用会取消翻译。
以词定字使用 `[shortcut] pick_char`（缺省关，组句中按下取高亮候选首字，叠 `Shift` 取末字并结束整段拼音），沿既有修饰键同步路径（`nativeKey` + `mapKey`）上送 Server，配置热加载即时生效。
空能力是普通输入；Sensitive 可组句但不学习、不记输入文本；Password / Disable 优先禁用并丢弃输入。
能力先由 Server 确认，再清理可能同步重入的预编辑；Reset / 焦点变化不会丢掉能力通知，清理中重入的新按键已受新隐私状态约束。
能力变化清理组句、暂存透传、学习链与补全；能力即将改变时的 deactivate 原因也触发清理，即使框架此刻仍返回旧能力。
FocusOut 的行内预编辑由框架或声明 ClientUnfocusCommit 的客户端提交，Server 不重复返回它；仅窗口预编辑才返回原样组句。

每次候选响应绑定 generation/context/revision，revision 在整个 Server 内递增；过期或跨会话点击返回 Ignored，不改变当前会话的展示状态。
默认面板只展示第一条释义，完成面板更新后报告当前页对应的 `(候选槽位, 0)`。
青简自绘窗通过 Linux 帧附加主题 id、候选绘制方式、字族覆盖、字号、字重、简繁、中英模式、全角标点与方案名；这些附加 JSON 字段不改变公共 Frame 协议。展示确认只在 XCB 位图提交或 GNOME Shell 回报 Painted 后发送，失焦和敏感能力使旧帧与点击身份失效。
Server 在 Linux 回包的释义上补充显示字段 `annotation`：词性缩写与 `Sense::furigana` 生成的分段假名；
Fcitx5 用它绘制候选注释，旧 Server 没有该字段时仍显示 `text`。这是 Linux v3 的可选字段，旧插件忽略它，不改公共协议。
原始 `text` / `reading` 不变，Alt+数字仍由 Engine 上屏原始译文，生词标记与展示回报保持原样。
隐藏、失焦、私密、无候选与过期回报不产生有效展示记录；Server 只凭已生成帧不记展示。

组句期间插件每 80 ms 发一次 `Poll`（与 Windows DLL 的轮询间隔相同），Server 先 tick 再回当前帧。
帧与该会话上次发出的相同时沿用展示身份（revision 不变），插件不重画也不重复回报；本地整句模型换了顺序才推进 revision，插件按版本号推进重画并回报。
帧为空、Reset、失焦、停用、断线时插件停表；协议版本不变。

## 本地整句模型

Server 启动时按 `[model]`（`enabled` 缺省关、`name` 可选 `tongbian` 或 `zhiyi`、`zhiyi_model` 与 `zhiyi_tier`）在后台线程加载模型并预热：`tongbian` 优先找 `~/.local/share/qingjian/downloads/models/hanzhang-tongbian/` 与随包的 `resources/data/models/hanzhang-tongbian/`；`zhiyi` 从 `~/.local/share/qingjian/downloads/models/<zhiyi_model>/` 加载 safetensors 模型（走 `qingjian-neural` 的 `zhiyi` 纯 Rust 推理，不依赖 ONNX Runtime），缺失时退回仅按词库与内置语言模型排序；含章·知微已下线，不再回退。改了 `[model]` 或原地下载更新模型文件时由配置热加载在后台切换或重载，仅调整 `zhiyi_tier` 时原地生效、不重载模型权重。

配置热加载在 `dispatch/reload`（对齐 Windows Server）：主循环 `tick` 每秒看一次 `config.toml` 的 mtime、用户 `dicts/` 与当前启用模型目录的文件快照，变了就重读，重设的项与 `main.rs` 启动时一致；解析失败保持原配置。例外：`[general] preedit` 在会话握手时交给插件、`input_log` 只在装配时接，这两样改了仍要重启服务。
节拍与 Windows / macOS 共用 `RESCORE_DEBOUNCE`（30 ms）防抖：缓冲变化后起防抖，到点把整句路径或选词候选送去后台打分，结果就绪后经 `set_rescoring_wake` 即时唤醒主循环并在下一轮仍缺分时直发（20 ms 轮询兜底，最长等 2 s）；
结果到了只在用户还看着第一页、没动过高亮时重建候选布局，下一次 `Poll` 回的帧就是新顺序。主循环按 `Router::next_tick` 的绝对到点时间等消息，空闲时一秒一次落盘学习。
模型在后台接上时用户正在组句，Server 补查一次并触发当前轮重排，这一轮不错过。前文优先使用插件随按键上报的 `surrounding.before`（部分上屏且组句未结束时追加保留，清空组句、失焦或进入私密 / 密码输入时清除）；应用未提供前文时自动回退本会话最近上屏的字（`[model] context_memory_seconds`）。

## 路径和排错

两支前端的验收清单见 [linux-dual-frontend.md](linux-dual-frontend.md)。用户安装见 [Linux 用户说明](../user/platforms/linux.md)。安装只登记实际绝对插件库路径，不修改系统 Fcitx5 搜索规则；IBus 那一支装的是 `$XDG_DATA_HOME/ibus/component/qingjian.xml`（`<exec>` 写死安装后的绝对路径，由 install.sh 按 prefix 生成），外加 `$XDG_CONFIG_HOME/environment.d/qingjian-ibus.conf`：**IBus 不读用户目录下的组件**，只认 `IBUS_COMPONENT_PATH`（没设时只有系统目录，IBus 1.5.34 上验过），所以要在会话启动时把用户目录加进去，重新登录生效。Server 的自启是 `$XDG_CONFIG_HOME/systemd/user/qingjian-server.service`（用户级单元，`--enable-service` 顺手 enable）；两个前端共用这一个 Server。
`QINGJIAN_SOCKET` 可指定绝对 socket 路径；缺省为 `$XDG_RUNTIME_DIR/qingjian.sock`，无 runtime 时用 `/tmp/qingjian-<uid>/qingjian.sock`。
父目录须归当前用户且不可被其他用户写入；socket 权限为 0600。`QINGJIAN_RESOURCES` 覆盖资源根，`QINGJIAN_DICT` 可指定测试词库。
默认数据从可执行文件旁 `../share/qingjian/resources` 找，支持源码开发目录回退。

未出候选时先确认 Server 在运行（`systemctl --user status qingjian-server`，或手动起的那个进程还在），再查看 `$XDG_STATE_HOME/qingjian/logs/server.*.log`（缺省 `~/.local/state`）。
输入日志由 `[general] input_log` 控制；用户配置和学习文件始终保存在 XDG 用户目录，卸载不删除。

Fcitx5 插件的诊断走框架日志（stderr），不在 Server 日志中。排查漏字母或候选窗突然消失时，先结束当前输入，再保存启动日志：

```sh
log_dir="${XDG_STATE_HOME:-$HOME/.local/state}/qingjian/logs"
mkdir -p "$log_dir"
fcitx5 -r -d >> "$log_dir/fcitx5.log" 2>&1
```

`Qingjian IPC request failed` 带固定操作名、收发阶段、失败原因、耗时与 errno；`Qingjian IPC request slow` 表示成功但耗时至少 100 ms，后台收发不会阻塞框架事件线程。`Qingjian connection lost` 区分握手、回包校验、轮询、显示或 socket 断开；`Qingjian lifecycle` 仅在面板有未完成输入时记失焦、重置、能力变化、停用与断连清理，附会话编号、连接代次、修订号及状态。诊断不记录消息或异常正文，也不记录具体按键、编码、候选、选区和上屏内容；现有输入日志的开关与存储不受影响。记录复现时间，再对照同一时段的 Server 日志判断是前端重置还是服务端响应变慢。

## 卡顿断码回归

隔离回归命令：`QINGJIAN_WUBI_TIMEOUT_REPRO=1 KEEP_TEST_DATA=1 bash apps/linux/tests/wubi/session.sh fcitx5`。
它先验证 `giqa` 正常上屏“不错”，再暂停私有测试 Server，输入 `gi` 并等待超过旧版 200 ms 截止时间，恢复后输入 `qa` 和空格。应得到“不错”及后续空格，而非“gi错”；返回成功表示回归通过。
只操作测试目录、私有 D-Bus 与测试进程，不暂停桌面服务。旧版同步路径曾在此得到“gi错”；异步路径保序等待。CTest 的 `async-*` 另检查暂停期间事件循环心跳、抬键直通顺序、失焦、密码能力、重置、上下文销毁、提交重入、空闲线程反复退出和在途等待取消。

## 发行版打包

做系统级包（deb / rpm / AUR 等）时，把 `assets/icon/linux/hicolor/` 下八档 PNG（16/22/24/32/48/64/128/256）逐档装到
`/usr/share/icons/hicolor/<尺寸>x<尺寸>/apps/qingjian.png`，文件名保持 `qingjian.png`。八档已随仓库栅格化提交，打包不依赖
ImageMagick；不要把 1024px 源图塞进尺寸目录，也不要只装 `resources/assets/` 里的程序资源副本（图标主题不读该路径），
否则不缩放的托盘会显示巨图（#547）。安装循环片段与图标缓存刷新说明见
[图标说明](../../assets/icon/README.md#linux-发行版打包)。

## 验证环境

- Ubuntu 26.04，未打补丁的 Fcitx5 5.1.19-1 / Core7 / modules，GTK4 4.22.4、Qt6 6.10.2。
- 隔离 X11（Xvfb）、私有 D-Bus：GTK4、Qt6。
- 真实桌面（2026-09-20）：GNOME 50 原生 Wayland，文本编辑器（GTK4）、FeatherPad（Qt6）、Firefox（snap）。Ubuntu 26.04 的 GNOME 已没有 X11 登录项。
  当时验的是 Fcitx5 默认面板：GTK4 应用里是输入模块自己画的黑白面板，Firefox 里是 Fcitx5 的橙色面板且与光标同一行，Fcitx5 自带拼音表现相同；这不是新 GNOME 扩展的验收结果。
- 真实桌面（2026-09-22，本地整句模型）：CachyOS，niri（原生 Wayland），Fcitx5 5.1.22，Microsoft Edge（Chromium，`--enable-wayland-ime`）与 Konsole（Qt6）：停顿后整句候选按模型换序。
- 真实桌面（2026-10-16，FreeBSD）：FreeBSD 15.1-RELEASE-p5，XFCE 4.20（X11），Fcitx5 5.1.21，Mousepad（GTK3）：源码安装（`install.sh` + `data-fetch.sh`）、
  正式词库与含章·通变加载、候选与整句上屏、设置程序；QEMU/KVM 虚拟机里验的，`cargo test`（925 个）与插件 ctest（48 个）在 FreeBSD 上全过。
  同一台虚拟机上还验了：XFCE 里的 FeatherPad、Kate（Qt6）与 Firefox 158；KDE Plasma 6.7 的 X11 会话里的 Kate 与 Firefox；
  嵌套在 X11 里的 sway 1.12（Wayland，input-method-v2 / text-input-v3）里原生 Wayland 的 Mousepad、Kate 与 Firefox。
- 真实桌面（2026-12-31，KDE Wayland 自绘）：Ubuntu 26.10，Plasma 6.7.5 / KWin 6.7.5 原生 Wayland，Fcitx5 5.1.22，混缩放双屏（DP-1 1920×1080@1x、eDP-1 2560×1600@1.25x 分数缩放）：隔离夹具（私有 Server + wayland display 上下文）验过全局光标摆位、相对矩形换算、按输出取倍率、差分上传与隐藏；`panel-wayland` 冒烟在真实合成器通过。真会话验过 WorkBuddy（XWayland/XCB，主题候选窗贴输入行）、Chrome / DeepSeek Harness（text-input-v3，input-panel overlay 贴光标，1x 与 1.25x）、pinyin 经典面板与青简 overlay 来回切换；鼠标选词真会话仍待补。
- 未验证：其他发行版、Qt5 应用；FreeBSD 上完整的 KDE Plasma Wayland 会话（要真机，见下）。

## PR #351 回归验证

在 Ubuntu 26.04.1 容器、Fcitx5 5.1.19-1 中，旧分支复现了 panel 与 lifecycle 用例的 13 个失败：旧帧省略可选 `kind` / `sentence` 时，渲染抛异常使连接断开，进而丢失预编辑、失焦提交和后续能力通知。修复保留旧帧测试形状，新增云字段展示和选区提交复核 / 重入用例，CTest 54 项全过（stdin 接 `/dev/null`）。

同一环境以 Xvfb、私有 D-Bus 和真实 GTK3 输入框验证：输入 `nihao` 后空格只上屏一次「你好」；把 `[predict]` 从关闭改为指向本地模拟服务，同一 Server 进程能发出云联想请求。该 GTK3 控件虽保留选中状态，传给 Fcitx5 的 surrounding text 未包含选区锚点，故本次未完成它的选区替换实测；选区复核由 CTest 覆盖。已有 Fcitx4 桌面验证见 [Fcitx4 适配](linux-fcitx4.md#本机验证)。

## FreeBSD

Server、插件、设置程序与 Linux 共用一份代码，差异只有几处，都按 `target_os` / `__linux__` 分开写：

- 对端身份：Linux 用 `SO_PEERCRED`，FreeBSD 用 `getpeereid`（glibc 没有后者，所以不能统一成一个）。Server（`ipc/connection.rs`）与插件（`ipc/connection.cpp`）各一处。
- 配置：缺省值与配置模板里按平台分的项（选区翻译的 Alt+Shift+T、`[shortcut]` 的写法）按「不是 Windows 也不是 macOS」走 Linux 那套，不写 `target_os = "linux"`。
- 字体：FreeBSD 的字体包装在 `/usr/local/share/fonts`（中文是 `noto/NotoSansCJKsc-Regular.otf`），清单在 `bamboo-slip` 的 `fonts/linux.rs`。
- 安装脚本只依赖 bash 与 python3：`realpath -m` 是 GNU 独有，换成了 `os.path.realpath`。
- 插件测试：`sockets()` 在 FreeBSD 上读 `procstat -f`（默认不挂 `/proc`），子进程随父进程退出用 `procctl(PROC_PDEATHSIG_CTL)`；
  一次性回调用 `std::exchange` 取走而不是 `std::move`——libc++ 不保证移走后的 `std::function` 为空，回调会被反复触发。
- LightDM 会话的 `XDG_RUNTIME_DIR` 是 `/var/run/xdg/<用户>`；从 ssh 起 Server 时要带同一个值，否则插件与 Server 找的不是同一个 socket。
- 改 `~/.config/fcitx5/profile` 要先停 Fcitx5 再写：它退出时会把内存里的输入法列表存回去，覆盖掉刚写的。
- 虚拟机里没有 `/dev/dri`（drm-kmod 只有 Intel / AMD / Radeon），整机的 Wayland 会话起不来，只能在 X11 里嵌套合成器验。
  嵌套的 KWin（X11 窗口后端）建立了输入法上下文、Fcitx5 也申请了截取键盘，但按键始终直接交给应用、不进输入法，
  所以 Plasma Wayland 要在真机上验；嵌套 sway 没有这个问题。嵌套时给合成器单独开 `dbus-run-session`，否则和外层会话抢 `org.kde.KWin` 等名字。
- FreeBSD 的 Plasma X11 会话里，会话总线走 X11 autolaunch，进程环境里没有 `DBUS_SESSION_BUS_ADDRESS`；`fcitx5-remote` 因此会直接崩，应用与 Fcitx5 不受影响。
