//! 通过管道分发鼠标事件的无窗口承载，用于控制器回归。
#pragma once
#include "panel/backend/base.h"
#include <array>
#include <cassert>
#include <fcntl.h>
#include <optional>
#include <stdexcept>
#include <unistd.h>
#include <vector>
#include <utility>
class MemoryBackend final : public qingjian::panel::Backend {
public:
    MemoryBackend() { assert(pipe2(pipe_, O_NONBLOCK) == 0); }
    ~MemoryBackend() override { close(pipe_[0]); close(pipe_[1]); }
    fcitx::Rect bounds(const fcitx::Rect &) override { return fcitx::Rect(0, 0, 1920, 1080); }
    bool present(const uint8_t *rgba, uint32_t width, uint32_t height, uint32_t stride, const fcitx::Rect &,
                 const fcitx::Rect &) override {
        assert(rgba && width > 1 && height > 1 && stride == width * 4);
        if (throwing) throw std::runtime_error("injected upload failure");
        shown = !fail;
        return shown;
    }
    void hide() override { shown = false; ++hides; }
    void drain() override {
        char signal;
        while (read(pipe_[0], &signal, 1) == 1) {}
        pending.clear();
    }
    void enqueue(std::array<int, 3> event) {
        pending.push_back(event);
        assert(write(pipe_[1], "x", 1) == 1);
    }
    bool poll(const std::function<bool(int, int, unsigned)> &click) override {
        auto events = pending;
        drain();
        if (!changed) for (const auto &event : events)
            if (!click(event[0], event[1], event[2])) break;
        if (afterPoll) afterPoll();
        return true;
    }
    int fd() const override { return pipe_[0]; }
    bool healthy() override { return healthyConnection; }
    bool wayland() const override { return waylandLike; }
    bool xwayland() const override { return xwaylandLike; }
    std::optional<double> rasterScale(const fcitx::Rect &) override {
        return waylandLike ? std::optional<double>(1.0) : std::nullopt;
    }
    bool takeGeometryChanged() override { return std::exchange(changed, false); }
    bool healthyConnection = true;

    /// 模拟 Wayland layer-shell 承载，验证控制器对 wayland display 的放行。
    bool waylandLike = false;

    /// 模拟 KDE Wayland 上的 XWayland 应用承载，验证不再依赖 GNOME 扩展的 monitors。
    bool xwaylandLike = false;

    bool changed = false;

    /// 当前是否成功提交位图。
    bool shown = false;

    unsigned hides = 0;

    /// 注入贴图失败，不影响真实渲染结果。
    bool fail = false;

    /// 注入 C++ 承载异常，确保异常不会穿过 Fcitx 事件回调。
    bool throwing = false;

    /// 在事件循环分发完一批事件后结束测试循环。
    std::function<void()> afterPoll;
private:
    /// 当前帧的一批鼠标事件。
    std::vector<std::array<int, 3>> pending;

    /// 供事件循环注册的无窗口管道。
    int pipe_[2]{};
};
