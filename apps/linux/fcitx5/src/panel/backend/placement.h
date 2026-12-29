//! 光标与可用屏幕同属物理坐标，不再次乘客户端缩放。
#pragma once
#include <fcitx-utils/rect.h>
#include <algorithm>
#include <utility>
namespace qingjian::panel {
/// 窗口与光标行的间隙（像素）。
inline constexpr int CaretGap = 4;

/// 内容区左上角的位置：贴在光标行下方，放不下就放上方。大小是内容区的，不含投影。
inline std::pair<int, int> place(const fcitx::Rect &screen,
                                const fcitx::Rect &cursor, int width, int height) {
    const int x = std::clamp(cursor.left(), screen.left(),
                             std::max(screen.left(), screen.right() - width));
    int y = cursor.bottom() + CaretGap;
    if (y + height > screen.bottom()) y = cursor.top() - CaretGap - height;
    return {x, std::clamp(y, screen.top(),
                          std::max(screen.top(), screen.bottom() - height))};
}
}
