//! 命令修饰键该不该直接交还应用（#1254）。
#pragma once
#include <fcitx-utils/key.h>
#include <string_view>
namespace qingjian {
/// 组句之外、Wayland 的 KWin 原生协议上，带 Ctrl / Alt / Win 的按键转发回去只剩 keysym，
/// 修饰位被丢掉（Ctrl+C 到应用变成 c）：这类按键不消费，直接交还应用。
///
/// 组句里数字键与联想组合键还要用，仍走原来的转发路径；单击切换的 Ctrl 本身与 Space
/// （Ctrl / Ctrl+Alt+Space 切换中英）也照旧。别的框架前端（xim、ibus、dbus）转发时带修饰位，不受影响。
bool returnsToApplication(const fcitx::Key &key, std::string_view frontend, bool composing);
}
