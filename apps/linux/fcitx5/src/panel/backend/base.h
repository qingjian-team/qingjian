//! 窗口承载边界；输入坐标和大小均为物理像素。
#pragma once
#include "timing.h"
#include <fcitx-utils/rect.h>
#include <cstdint>
#include <functional>
#include <optional>
#include <vector>
namespace qingjian::panel {
class Backend {
public:
    virtual ~Backend() = default;
    virtual fcitx::Rect bounds(const fcitx::Rect &cursor) = 0;
    /// `content` 是内容区在位图里的矩形，按它对光标；投影可以伸出屏幕可用区。
    virtual bool present(const uint8_t *rgba, uint32_t width, uint32_t height,
                         uint32_t stride, const fcitx::Rect &content, const fcitx::Rect &cursor) = 0;
    virtual void hide() = 0;
    virtual void drain() = 0;
    // 回调返回 false 表示已选词或翻页，丢弃同批旧帧事件。
    virtual bool poll(const std::function<bool(int, int, unsigned)> &click) = 0;
    virtual int fd() const = 0;
    /// 合成器或连接失效时回退；默认用于无需外部协议的测试承载。
    virtual bool healthy() { return true; }
    /// 连接代次已变化（例如 Wayland 断开重连），旧代理不可再使用。
    virtual bool stale() const { return false; }
    virtual SubmissionTiming timing() const { return {}; }
    virtual bool xwayland() const { return false; }
    /// Wayland layer-shell 承载；光标与摆位走合成器逻辑坐标。
    virtual bool wayland() const { return false; }
    /// 承载按输出几何解析栅格倍率；不适用或尚未就绪返回空。
    virtual std::optional<double> rasterScale(const fcitx::Rect &) { return std::nullopt; }
    /// 上下文光标矩形是否窗口相对（Fcitx RelativeRect 能力）及其客户端倍率。
    virtual void setCursorContext(bool, double) {}
    virtual std::vector<fcitx::Rect> monitors() { return {}; }
    /// 几何变更只作废旧命中，不代表连接失败；读取后清除通知。
    virtual bool takeGeometryChanged() { return false; }
};
}
