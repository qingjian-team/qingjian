//! 相对光标矩形换算到合成器全局逻辑坐标；纯函数，供承载与测试共用。
#pragma once
#include <fcitx-utils/rect.h>
#include <cmath>
#include <optional>
namespace qingjian::panel {
/// Fcitx 客户端（Qt / GTK IM 模块）在 Wayland 上报的是窗口客户区原点起、
/// 乘过客户端倍率的物理像素；除以倍率再加客户区原点即全局逻辑坐标。
inline std::optional<fcitx::Rect> globalCursor(const fcitx::Rect &relative, double scale,
                                               const fcitx::Rect &client) {
    if (!std::isfinite(scale) || scale < 0.5 || scale > 4.0) return {};
    if (client.width() <= 0 || client.height() <= 0) return {};
    const auto convert = [scale](int value) { return static_cast<int>(std::lround(value / scale)); };
    const int left = client.left() + convert(relative.left());
    const int top = client.top() + convert(relative.top());
    return fcitx::Rect(left, top, left + convert(relative.width()), top + convert(relative.height()));
}
}