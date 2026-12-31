# Wayland 协议定义

构建时由 `wayland-scanner` 生成客户端绑定，生成物不进仓库。

- `wlr-layer-shell-unstable-v1.xml`：来自 [wlr-protocols](https://gitlab.freedesktop.org/wlroots/wlr-protocols)
  `unstable/wlr-layer-shell-unstable-v1.xml`（2026-12-31 取 master），MIT 许可（见文件头 copyright）。
  KWin / wlroots 系合成器实现；候选窗用 overlay 层贴渲染器位图。
- `plasma-window-management.xml`：来自 [plasma-wayland-protocols](https://invent.kde.org/plasma/plasma-wayland-protocols)
  `src/protocols/plasma-window-management.xml`（2026-12-31 取 master，接口 version 23），LGPL-2.1-or-later（见文件头 SPDX）。
  取活动窗口的客户区几何，把 Fcitx 客户端上报的相对光标矩形换算成全局逻辑坐标。
  KWin 只向桌面文件声明了 `X-KDE-Wayland-Interfaces=org_kde_plasma_window_management` 的进程暴露该全局
  （`org.fcitx.Fcitx5.desktop` 已声明）；拿不到时相对矩形无法换算，候选窗退回输出左下角。

`xdg-output-unstable-v1` 与 `xdg-shell` 用构建机 `wayland-protocols` 包里的定义（CMake 按 pkg-config 找），
不随仓库 vendored：前者给输出的逻辑尺寸（分数缩放下 wl_output.scale 不是真实倍率），后者是 layer-shell
`get_popup` 引用的 `xdg_popup` 符号所需，本插件不创建 popup。
`input-method-unstable-v1.xml` 同样取自构建机 `wayland-protocols`：其中 `zwp_input_panel_v1` 用于 text-input-v3
（Chrome 等无光标矩形的原生 Wayland 应用）的 overlay 候选窗，由 KWin 贴到文本光标；`zwp_input_method_v1` 只随该 XML
生成、本插件不绑定。
