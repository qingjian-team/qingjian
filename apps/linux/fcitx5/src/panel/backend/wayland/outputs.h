//! Wayland 输出几何：wl_output 物理模式与 xdg_output 逻辑尺寸合起来才是真实栅格倍率。
#pragma once
#include <fcitx-utils/rect.h>
#include <wayland-client.h>
#include <xdg-output-unstable-v1-client.h>
#include <cstdint>
#include <map>
#include <optional>
#include <string>
#include <utility>
#include <vector>
namespace qingjian::panel {
/// 物理模式宽 / 逻辑宽；KWin 分数缩放时 wl_output.scale 只是整数提示，不能当倍率。
inline std::optional<double> outputRaster(int physicalWidth, int logicalWidth) {
    if (physicalWidth <= 0 || logicalWidth <= 0) return {};
    const double ratio = static_cast<double>(physicalWidth) / logicalWidth;
    if (ratio < 0.5 || ratio > 4.0) return {};
    return ratio;
}
struct WaylandOutput final {
    wl_output *output = nullptr;

    zxdg_output_v1 *xdg = nullptr;

    /// 合成器全局逻辑坐标；xdg_output done 之前为空。
    fcitx::Rect logical;

    int physicalWidth = 0, physicalHeight = 0;

    /// wl_output.transform；旋转 90/270 度时物理宽高要交换。
    int transform = WL_OUTPUT_TRANSFORM_NORMAL;

    /// wl_output 报告的整数倍率，仅诊断用。
    int reportedScale = 1;

    bool logicalReady = false;

    /// 几何或倍率变化；读取后由 Outputs 清除。
    bool changed = false;

    std::optional<double> raster() const {
        const bool rotated = transform == WL_OUTPUT_TRANSFORM_90 || transform == WL_OUTPUT_TRANSFORM_270 ||
            transform == WL_OUTPUT_TRANSFORM_FLIPPED_90 || transform == WL_OUTPUT_TRANSFORM_FLIPPED_270;
        return outputRaster(rotated ? physicalHeight : physicalWidth, logical.width());
    }
};
class Outputs final {
public:
    ~Outputs();
    wl_output *add(wl_registry *registry, uint32_t name, uint32_t version);
    void attachXdg(zxdg_output_manager_v1 *manager, wl_output *output);
    void remove(uint32_t name);
    void clear();
    std::vector<fcitx::Rect> monitors() const;
    std::vector<wl_output *> raw() const;
    /// 光标所在输出；都不包含时取最近的一个，没有可用输出返回空。
    const WaylandOutput *at(int x, int y) const;
    bool takeChanged();
private:
    std::map<uint32_t, WaylandOutput> outputs_;

    bool changed_ = false;
};
}
