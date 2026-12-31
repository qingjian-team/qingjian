//! 光标换算与倍率纯函数回归；QINGJIAN_WAYLAND_SMOKE=1 时加真实合成器冒烟，不算应用验收。
#include "panel/backend/wayland.h"
#include "panel/backend/wayland/cursor.h"
#include "panel/backend/wayland/overlay.h"
#include "panel/backend/wayland/outputs.h"
#include "panel/backend/wayland/bridge.h"
#include "panel/backend/placement.h"
#include <cassert>
#include <cstdio>
#include <cstdlib>
#include <optional>
#include <utility>
#include <vector>
int main() {
    using qingjian::panel::globalCursor;
    using qingjian::panel::outputRaster;
    // 相对矩形按客户端倍率折回逻辑像素，再加客户区原点。
    const auto global = globalCursor(fcitx::Rect(40, 60, 42, 84), 2.0, fcitx::Rect(1920, 0, 3968, 1280));
    assert(global && *global == fcitx::Rect(1940, 30, 1941, 42));
    const auto fractional = globalCursor(fcitx::Rect(100, 100, 102, 125), 1.25, fcitx::Rect(0, 0, 1920, 1080));
    assert(fractional && *fractional == fcitx::Rect(80, 80, 82, 100));
    assert(!globalCursor(fcitx::Rect(1, 1, 2, 2), 0.0, fcitx::Rect(0, 0, 100, 100)));
    assert(!globalCursor(fcitx::Rect(1, 1, 2, 2), 1.0, fcitx::Rect()));
    // 分数缩放：物理模式 / xdg 逻辑尺寸，不是 wl_output.scale。
    assert(outputRaster(2560, 2048) && *outputRaster(2560, 2048) == 1.25);
    assert(outputRaster(1920, 1920) && *outputRaster(1920, 1920) == 1.0);
    assert(!outputRaster(0, 100) && !outputRaster(1920, 0) && !outputRaster(8000, 100));
    // 逻辑坐标摆位与 X11 同一套规则。
    const auto [left, top] = qingjian::panel::place(fcitx::Rect(0, 0, 1920, 1080), fcitx::Rect(100, 100, 101, 120), 300, 200);
    assert(left == 100 && top == 124);
    // 下方放不下时内容区底边离光标顶 4 逻辑像素，不把投影算进间隙。
    {
        const auto [aboveLeft, aboveTop] = qingjian::panel::place(
            fcitx::Rect(0, 0, 1920, 1080), fcitx::Rect(100, 900, 101, 920), 300, 200);
        assert(aboveLeft == 100 && aboveTop == 696);
        assert(aboveTop + 200 == 896);
    }
    // text-input-v3 空 cursorRect（非 relative）触发 input-panel overlay；其余走 layer-shell。
    assert(qingjian::panel::panelOverlay(fcitx::Rect(), false));
    assert(!qingjian::panel::panelOverlay(fcitx::Rect(), true));
    assert(!qingjian::panel::panelOverlay(fcitx::Rect(1, 1, 2, 2), false));
    // overlay 视口：裁掉左/上/下多余阴影，上下各留 CaretGap；source 是位图像素、destination 是逻辑像素。
    {
        const auto viewport = qingjian::panel::overlayViewport(300, 200, 2.0, fcitx::Rect(10, 24, 280, 180));
        assert(viewport && viewport->sourceX == 10 && viewport->sourceY == 16 &&
               viewport->sourceWidth == 290 && viewport->sourceHeight == 172);
        assert(viewport->destinationWidth == 145 && viewport->destinationHeight == 86);
        // 内容区底边到表面底边只剩 CaretGap：上翻时 KWin 把表面底边贴光标上沿。
        assert(viewport->sourceHeight - (180 - viewport->sourceY) == 8);
    }
    {
        // 内容区离顶部不足 CaretGap 时 sourceY 夹到 0；底部仍只留 CaretGap。
        const auto viewport = qingjian::panel::overlayViewport(120, 80, 2.0, fcitx::Rect(0, 2, 100, 50));
        assert(viewport && viewport->sourceX == 0 && viewport->sourceY == 0 &&
               viewport->sourceWidth == 120 && viewport->sourceHeight == 58);
        assert(viewport->destinationWidth == 60 && viewport->destinationHeight == 29);
    }
    {
        // 分数缩放：CaretGap 取整到物理像素，destination 四舍五入到逻辑像素。
        const auto viewport = qingjian::panel::overlayViewport(101, 61, 1.25, fcitx::Rect(1, 10, 100, 60));
        assert(viewport && viewport->sourceX == 1 && viewport->sourceY == 5 &&
               viewport->sourceWidth == 100 && viewport->sourceHeight == 56);
        assert(viewport->destinationWidth == 80 && viewport->destinationHeight == 45);
    }
    assert(!qingjian::panel::overlayViewport(0, 10, 1.0, fcitx::Rect(0, 0, 1, 1)));
    assert(!qingjian::panel::overlayViewport(10, 10, 0.0, fcitx::Rect(0, 0, 1, 1)));
    // 点击：layer 模式偏移 0；overlay 模式加回 sourceX/sourceY 裁剪原点。
    assert(qingjian::panel::overlayPixel(5, 7, 2.0) == std::pair(10, 14));
    assert(qingjian::panel::overlayPixel(5, 7, 2.0, 10, 16) == std::pair(20, 30));
    assert(qingjian::panel::overlayPixel(3, 5, 1.25) == std::pair(4, 6));
    // overlay 输出选择：活动窗口优先，无窗口几何回退首个输出，都没有则放弃。
    const std::optional<fcitx::Rect> frame = fcitx::Rect(1920, 0, 3968, 1280);
    const std::vector<fcitx::Rect> monitors{fcitx::Rect(0, 0, 1920, 1080), fcitx::Rect(1920, 0, 3840, 1080)};
    assert(qingjian::panel::overlayAnchor(frame, monitors) == frame);
    assert(qingjian::panel::overlayAnchor(std::nullopt, monitors) == monitors.front());
    assert(!qingjian::panel::overlayAnchor(std::nullopt, {}));
    const char *smoke = std::getenv("QINGJIAN_WAYLAND_SMOKE");
    if (!smoke || !*smoke) {
        fprintf(stderr, "纯函数回归通过；设 QINGJIAN_WAYLAND_SMOKE=1 跑真实合成器冒烟\n");
        return 0;
    }
    const char *reason = nullptr;
    auto backend = qingjian::panel::openWayland("", &reason);
    if (!backend) {
        fprintf(stderr, "Wayland 承载不满足 layer-shell 条件（%s），保留默认面板\n", reason ? reason : "unknown");
        return 77;
    }
    const fcitx::Rect cursor(100, 100, 101, 120);
    const auto area = backend->bounds(cursor);
    assert(area.width() >= 100 && area.height() >= 40);
    const auto scale = backend->rasterScale(cursor);
    assert(scale && *scale >= 0.5 && *scale <= 4.0);
    const uint32_t width = 100, height = 40;
    std::vector<uint8_t> pixels(width * height * 4);
    for (size_t i = 0; i < pixels.size(); i += 4) {
        pixels[i] = 220; pixels[i + 1] = 70; pixels[i + 2] = 30; pixels[i + 3] = 255;
    }
    const fcitx::Rect whole(0, 0, width, height);
    assert(backend->present(pixels.data(), width, height, width * 4, whole, cursor));
    assert(backend->timing().uploadBytes == pixels.size());
    assert(backend->present(pixels.data(), width, height, width * 4, whole, cursor));
    assert(backend->timing().uploadBytes == 0);
    pixels[20 * width * 4] = 110;
    assert(backend->present(pixels.data(), width, height, width * 4, whole, cursor));
    assert(backend->timing().uploadBytes == width * 4);
    assert(backend->poll([](int, int, unsigned) { return true; }));
    backend->hide();
    assert(backend->poll([](int, int, unsigned) { assert(false); return false; }));
    // 空 cursorRect 且非 relative 时走 input-panel overlay；合成器没有该协议则跳过。
    const auto emptyScale = backend->rasterScale(fcitx::Rect());
    assert(emptyScale && *emptyScale >= 0.5 && *emptyScale <= 4.0);
    assert(backend->bounds(fcitx::Rect()).width() >= 100);
    if (qingjian::panel::WaylandBridge::shared()->inputPanel()) {
        assert(backend->present(pixels.data(), width, height, width * 4, whole, fcitx::Rect()));
        backend->hide();
        assert(backend->poll([](int, int, unsigned) { assert(false); return false; }));
        fprintf(stderr, "真实合成器：input-panel overlay 承载已通过\n");
    } else {
        fprintf(stderr, "合成器没有 zwp_input_panel_v1，跳过 input-panel overlay 冒烟\n");
    }
    backend.reset();
    fprintf(stderr, "真实合成器：layer-shell 承载、倍率解析、差分上传与隐藏已通过\n");
    return 0;
}
