//! 进程级共享 Wayland 连接与全局登记；layer-shell 缺失时自绘承载不可用。
#pragma once
#include "outputs.h"
#include "windows.h"
#include <wayland-client.h>
#include <viewporter-client.h>
// 生成代码用 namespace 作形参名（C 合法、C++ 关键字）；包含期间改名，符号不受影响。
#define namespace qj_protocol_namespace
#include <input-method-unstable-v1-client.h>
#include <wlr-layer-shell-unstable-v1-client.h>
#undef namespace
#include <xdg-shell-client.h>
#include <functional>
#include <map>
#include <memory>
#include <string>
namespace qingjian::panel {
/// 指针事件按 surface 路由给各承载；坐标是 surface 局部逻辑像素。
struct PointerSink final {
    std::function<void(int, int, unsigned)> click;

    std::function<void()> leave;
};
class WaylandBridge final : public std::enable_shared_from_this<WaylandBridge> {
public:
    static std::shared_ptr<WaylandBridge> shared();
    ~WaylandBridge();
    /// 连接有效且合成器提供 layer-shell；GNOME 不提供，走扩展桥。
    bool ready();
    /// 连接代次：每次 teardown 递增，供后端判断自己持有的代理是否已失效。
    uint64_t generation() const { return generation_; }
    wl_display *display() const { return display_; }
    wl_compositor *compositor() const { return compositor_; }
    wl_shm *shm() const { return shm_; }
    zwlr_layer_shell_v1 *layerShell() const { return layerShell_; }
    /// text-input-v3 没有 cursorRect 时，用 input-panel overlay 把候选窗贴到真实光标。
    zwp_input_panel_v1 *inputPanel() const { return inputPanel_; }
    wp_viewporter *viewporter() const { return viewporter_; }
    Outputs &outputs() { return outputs_; }
    Windows &windows() { return windows_; }
    int fd() const;
    bool healthy() const;
    /// fd 可读时非阻塞读尽并分发；不可读时只分发已排队事件。
    void dispatch();
    void drain();
    void flush();
    void registerSurface(wl_surface *surface, PointerSink *sink);
    void unregisterSurface(wl_surface *surface);
    const char *reason() const { return reason_; }
private:
    WaylandBridge() = default;
    bool connect();
    void teardown();
    void pointerEvent(wl_surface *surface, int x, int y, unsigned button);
    wl_display *display_ = nullptr;

    wl_registry *registry_ = nullptr;

    wl_compositor *compositor_ = nullptr;

    wl_shm *shm_ = nullptr;

    wl_seat *seat_ = nullptr;

    wl_pointer *pointer_ = nullptr;

    zwlr_layer_shell_v1 *layerShell_ = nullptr;

    zwp_input_panel_v1 *inputPanel_ = nullptr;

    wp_viewporter *viewporter_ = nullptr;

    zxdg_output_manager_v1 *xdgOutput_ = nullptr;

    org_kde_plasma_window_management *plasmaWindows_ = nullptr;

    uint32_t plasmaVersion_ = 0;

    Outputs outputs_;

    Windows windows_;

    std::map<wl_surface *, PointerSink *> sinks_;

    wl_surface *pointerSurface_ = nullptr;

    int pointerX_ = 0, pointerY_ = 0;

    /// 连接失败后的重试节拍；合成器没有 layer-shell 不重试。
    uint64_t nextRetry_ = 0;

    bool noLayerShell_ = false;

    uint64_t generation_ = 0;

    const char *reason_ = "wayland connection unavailable";
};
/// 探针：不建窗，只问合成器能否承载 layer-shell 自绘窗。
bool waylandProbeReady();
}
