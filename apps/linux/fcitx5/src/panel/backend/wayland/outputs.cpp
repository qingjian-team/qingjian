//! 输出事件落进缓存；逻辑尺寸以 xdg_output 为准，几何变更只标记不重画。
#include "outputs.h"
#include <algorithm>
#include <limits>
namespace qingjian::panel {
namespace {
void outputGeometry(void *data, wl_output *, int32_t, int32_t, int32_t, int32_t, int32_t,
                    const char *, const char *, int32_t transform) {
    auto *output = static_cast<WaylandOutput *>(data);
    if (output->transform != transform) {
        output->transform = transform;
        output->changed = true;
    }
}
void outputMode(void *data, wl_output *, uint32_t flags, int32_t width, int32_t height, int32_t) {
    auto *output = static_cast<WaylandOutput *>(data);
    if (!(flags & WL_OUTPUT_MODE_CURRENT)) return;
    if (output->physicalWidth != width || output->physicalHeight != height) {
        output->physicalWidth = width;
        output->physicalHeight = height;
        output->changed = true;
    }
}
void outputDone(void *, wl_output *) {}
void outputScale(void *data, wl_output *, int32_t factor) {
    auto *output = static_cast<WaylandOutput *>(data);
    if (output->reportedScale != factor) {
        output->reportedScale = factor;
        output->changed = true;
    }
}
void outputName(void *, wl_output *, const char *) {}
void outputDescription(void *, wl_output *, const char *) {}
const wl_output_listener outputListener = {outputGeometry, outputMode, outputDone, outputScale, outputName, outputDescription};
void xdgLogicalPosition(void *data, zxdg_output_v1 *, int32_t x, int32_t y) {
    auto *output = static_cast<WaylandOutput *>(data);
    if (output->logical.left() != x || output->logical.top() != y) output->changed = true;
    output->logical.setPosition(x, y);
}
void xdgLogicalSize(void *data, zxdg_output_v1 *, int32_t width, int32_t height) {
    auto *output = static_cast<WaylandOutput *>(data);
    if (output->logical.width() != width || output->logical.height() != height) output->changed = true;
    output->logical.setSize(width, height);
    // KWin 按 version 3 绑定不再发 deprecated 的 done；尺寸到了就算就绪。
    if (width > 0 && height > 0 && !output->logicalReady) {
        output->logicalReady = true;
        output->changed = true;
    }
}
void xdgDone(void *data, zxdg_output_v1 *) {
    auto *output = static_cast<WaylandOutput *>(data);
    if (!output->logicalReady) output->changed = true;
    output->logicalReady = true;
}
void xdgName(void *, zxdg_output_v1 *, const char *) {}
void xdgDescription(void *, zxdg_output_v1 *, const char *) {}
const zxdg_output_v1_listener xdgListener = {xdgLogicalPosition, xdgLogicalSize, xdgDone, xdgName, xdgDescription};
}
Outputs::~Outputs() { clear(); }
void Outputs::clear() {
    for (auto &[name, output] : outputs_) {
        if (output.xdg) zxdg_output_v1_destroy(output.xdg);
        if (output.output) wl_output_destroy(output.output);
    }
    outputs_.clear();
    changed_ = false;
}
wl_output *Outputs::add(wl_registry *registry, uint32_t name, uint32_t version) {
    auto &output = outputs_[name];
    output.output = static_cast<wl_output *>(wl_registry_bind(registry, name, &wl_output_interface,
                                                              std::min(version, 4U)));
    wl_output_set_user_data(output.output, &output);
    wl_output_add_listener(output.output, &outputListener, &output);
    changed_ = true;
    return output.output;
}
void Outputs::attachXdg(zxdg_output_manager_v1 *manager, wl_output *output) {
    auto *entry = static_cast<WaylandOutput *>(wl_output_get_user_data(output));
    if (!entry || entry->xdg) return;
    entry->xdg = zxdg_output_manager_v1_get_xdg_output(manager, output);
    zxdg_output_v1_add_listener(entry->xdg, &xdgListener, entry);
}
void Outputs::remove(uint32_t name) {
    const auto found = outputs_.find(name);
    if (found == outputs_.end()) return;
    if (found->second.xdg) zxdg_output_v1_destroy(found->second.xdg);
    if (found->second.output) wl_output_destroy(found->second.output);
    outputs_.erase(found);
    changed_ = true;
}
std::vector<fcitx::Rect> Outputs::monitors() const {
    std::vector<fcitx::Rect> result;
    for (const auto &[name, output] : outputs_) {
        if (output.logicalReady && output.logical.width() > 0 && output.logical.height() > 0)
            result.push_back(output.logical);
    }
    return result;
}
std::vector<wl_output *> Outputs::raw() const {
    std::vector<wl_output *> result;
    for (const auto &[name, output] : outputs_) if (output.output) result.push_back(output.output);
    return result;
}
const WaylandOutput *Outputs::at(int x, int y) const {
    const WaylandOutput *selected = nullptr;
    int64_t nearest = std::numeric_limits<int64_t>::max();
    for (const auto &[name, output] : outputs_) {
        if (!output.logicalReady || output.logical.width() <= 0 || output.logical.height() <= 0) continue;
        const auto &area = output.logical;
        const int64_t dx = int64_t(x) - std::clamp(x, area.left(), area.right() - 1);
        const int64_t dy = int64_t(y) - std::clamp(y, area.top(), area.bottom() - 1);
        const auto distance = dx * dx + dy * dy;
        if (distance < nearest) { selected = &output; nearest = distance; }
    }
    return selected;
}
bool Outputs::takeChanged() {
    bool changed = std::exchange(changed_, false);
    for (auto &[name, output] : outputs_) changed |= std::exchange(output.changed, false);
    return changed;
}
}
