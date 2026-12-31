//! text-input-v3 无 cursorRect 时的 input-panel overlay：触发条件、视口裁剪与点击偏移。纯函数，供承载与测试共用。
#pragma once
#include "../placement.h"
#include <fcitx-utils/rect.h>
#include <algorithm>
#include <cmath>
#include <optional>
#include <utility>
#include <vector>
namespace qingjian::panel {
/// 空 cursorRect 且非窗口相对（Wayland text-input-v3）只能靠输入面板协议贴光标；
/// 有 cursorRect 的走 layer-shell，Qt/GTK DBus 模块（relative_）光标暂空也不走 overlay，避免被摆到 (0,0)。
inline bool panelOverlay(const fcitx::Rect &cursor, bool relative) {
    return !relative && cursor == fcitx::Rect();
}
/// overlay 表面只保留内容区、右侧阴影与上下各一个 CaretGap：左缘裁到内容区左缘，上缘从内容区顶再上移
/// CaretGap 逻辑像素（合成器把表面顶边放在光标底部）。KWin 下方放不下时会把整块表面底边贴到光标上沿，
/// 底部也只留 CaretGap，上翻时内容区才同样贴着输入行，不会把投影的高度算成空隙。
/// source 是位图像素，destination 是逻辑像素。
struct OverlayViewport final {
    int sourceX = 0, sourceY = 0, sourceWidth = 0, sourceHeight = 0;
    int destinationWidth = 0, destinationHeight = 0;
};
inline std::optional<OverlayViewport> overlayViewport(uint32_t width, uint32_t height, double scale,
                                                      const fcitx::Rect &content) {
    if (!width || !height || !std::isfinite(scale) || scale < 0.5 || scale > 4.0) return std::nullopt;
    const int sourceX = std::clamp(content.left(), 0, static_cast<int>(width) - 1);
    const int gap = static_cast<int>(std::lround(CaretGap * scale));
    const int sourceY = std::clamp(std::max(0, content.top() - gap), 0, static_cast<int>(height) - 1);
    const int sourceWidth = static_cast<int>(width) - sourceX;
    const int wantedHeight = content.bottom() - sourceY + gap;
    const int sourceHeight = std::clamp(wantedHeight, 1, static_cast<int>(height) - sourceY);
    const int destinationWidth = std::max(1, static_cast<int>(std::lround(sourceWidth / scale)));
    const int destinationHeight = std::max(1, static_cast<int>(std::lround(sourceHeight / scale)));
    return OverlayViewport{sourceX, sourceY, sourceWidth, sourceHeight, destinationWidth, destinationHeight};
}
/// surface 逻辑坐标换算到位图像素；overlay 模式再加视口裁剪原点，layer 模式偏移为 0。
inline std::pair<int, int> overlayPixel(int x, int y, double scale, int offsetX = 0, int offsetY = 0) {
    return {static_cast<int>(std::lround(x * scale)) + offsetX,
            static_cast<int>(std::lround(y * scale)) + offsetY};
}
/// overlay 使用活动窗口所在输出；没有活动窗口（或无 Plasma 窗口管理）回退首个输出。
inline std::optional<fcitx::Rect> overlayAnchor(const std::optional<fcitx::Rect> &activeFrame,
                                                const std::vector<fcitx::Rect> &monitors) {
    if (activeFrame) return *activeFrame;
    if (!monitors.empty()) return monitors.front();
    return std::nullopt;
}
}
