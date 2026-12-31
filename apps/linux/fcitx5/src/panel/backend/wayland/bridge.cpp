//! 连接与全局只建一次；指针事件按 surface 路由，读事件不阻塞框架线程。
#include "bridge.h"
#include <algorithm>
#include <chrono>
#include <cstdio>
#include <cstdlib>
#include <poll.h>
#include <string_view>
#include <unistd.h>
namespace qingjian::panel {
namespace {
/// linux/input-event-codes.h 的稳定取值；FreeBSD 没有该头文件。
constexpr uint32_t btnLeft = 0x110, btnRight = 0x111, btnMiddle = 0x112, btnSide = 0x113, btnExtra = 0x114;
unsigned xButton(uint32_t button) {
    switch (button) {
    case btnLeft: return 1;
    case btnMiddle: return 2;
    case btnRight: return 3;
    case btnSide: return 8;
    case btnExtra: return 9;
    default: return 0;
    }
}
uint64_t nowUs() {
    return std::chrono::duration_cast<std::chrono::microseconds>(
        std::chrono::steady_clock::now().time_since_epoch()).count();
}
}
std::shared_ptr<WaylandBridge> WaylandBridge::shared() {
    // 进程级持有一个连接：探针、layer-shell 与 input-panel 必须看到同一份全局对象；
    // 若这里只留 weak_ptr，探针返回后连接立刻析构并 teardown，随后 inputPanel() 永远是空。
    static const auto instance = std::shared_ptr<WaylandBridge>(new WaylandBridge());
    return instance;
}
WaylandBridge::~WaylandBridge() { teardown(); }
bool WaylandBridge::connect() {
    // 显式名字绕过 WAYLAND_SOCKET：KWin 拉起 fcitx5 时那条 socket 已被框架的 wayland 模块用掉。
    const char *name = std::getenv("WAYLAND_DISPLAY");
    display_ = wl_display_connect(name && *name ? name : "wayland-0");
    if (!display_) {
        reason_ = "wayland connection unavailable";
        fprintf(stderr, "Qingjian wayland bridge: connect failed\n");
        nextRetry_ = nowUs() + 1000000;
        return false;
    }
    registry_ = wl_display_get_registry(display_);
    static const wl_registry_listener registryListener = {
        .global = [](void *data, wl_registry *registry, uint32_t name, const char *interface, uint32_t version) {
            auto *self = static_cast<WaylandBridge *>(data);
            const std::string_view iface = interface;
            if (iface == wl_compositor_interface.name)
                self->compositor_ = static_cast<wl_compositor *>(wl_registry_bind(registry, name, &wl_compositor_interface, std::min(version, 4U)));
            else if (iface == wl_shm_interface.name)
                self->shm_ = static_cast<wl_shm *>(wl_registry_bind(registry, name, &wl_shm_interface, 1));
            else if (iface == wl_seat_interface.name)
                self->seat_ = static_cast<wl_seat *>(wl_registry_bind(registry, name, &wl_seat_interface, std::min(version, 5U)));
            else if (iface == zwlr_layer_shell_v1_interface.name)
                self->layerShell_ = static_cast<zwlr_layer_shell_v1 *>(wl_registry_bind(registry, name, &zwlr_layer_shell_v1_interface, std::min(version, 4U)));
            else if (iface == zwp_input_panel_v1_interface.name)
                self->inputPanel_ = static_cast<zwp_input_panel_v1 *>(wl_registry_bind(registry, name, &zwp_input_panel_v1_interface, 1));
            else if (iface == wp_viewporter_interface.name)
                self->viewporter_ = static_cast<wp_viewporter *>(wl_registry_bind(registry, name, &wp_viewporter_interface, 1));
            else if (iface == zxdg_output_manager_v1_interface.name)
                self->xdgOutput_ = static_cast<zxdg_output_manager_v1 *>(wl_registry_bind(registry, name, &zxdg_output_manager_v1_interface, std::min(version, 3U)));
            else if (iface == org_kde_plasma_window_management_interface.name) {
                self->plasmaVersion_ = std::min(version, 18U);
                self->plasmaWindows_ = static_cast<org_kde_plasma_window_management *>(wl_registry_bind(registry, name, &org_kde_plasma_window_management_interface, self->plasmaVersion_));
            }
            else if (iface == wl_output_interface.name)
            {
                if (auto *output = self->outputs_.add(registry, name, version); output && self->xdgOutput_)
                    self->outputs_.attachXdg(self->xdgOutput_, output);
            }
        },
        .global_remove = [](void *data, wl_registry *, uint32_t name) {
            auto *self = static_cast<WaylandBridge *>(data);
            self->outputs_.remove(name);
        },
    };
    wl_registry_add_listener(registry_, &registryListener, this);
    wl_display_roundtrip(display_);
    if (!layerShell_) {
        // GNOME 等合成器不提供 layer-shell；重连也不会有，交给扩展桥或默认面板。
        noLayerShell_ = true;
        reason_ = "compositor has no layer-shell";
        fprintf(stderr, "Qingjian wayland bridge: compositor has no layer-shell\n");
        teardown();
        return false;
    }
    if (!compositor_ || !shm_) {
        reason_ = "wayland compositor globals missing";
        teardown();
        nextRetry_ = nowUs() + 1000000;
        return false;
    }
    if (xdgOutput_) {
        for (auto *output : outputs_.raw()) outputs_.attachXdg(xdgOutput_, output);
    }
    if (plasmaWindows_) windows_.bind(plasmaWindows_, plasmaVersion_);
    fprintf(stderr, "Qingjian wayland bridge: connected generation=%llu input-panel=%d plasma-windows=%d\n",
            static_cast<unsigned long long>(generation_), inputPanel_ != nullptr, plasmaWindows_ != nullptr);
    if (seat_) {
        static const wl_seat_listener seatListener = {
            .capabilities = [](void *data, wl_seat *seat, uint32_t capabilities) {
                auto *self = static_cast<WaylandBridge *>(data);
                if ((capabilities & WL_SEAT_CAPABILITY_POINTER) && !self->pointer_) {
                    self->pointer_ = wl_seat_get_pointer(seat);
                    static const wl_pointer_listener pointerListener = {
                        .enter = [](void *data, wl_pointer *, uint32_t, wl_surface *surface, wl_fixed_t x, wl_fixed_t y) {
                            auto *self = static_cast<WaylandBridge *>(data);
                            self->pointerSurface_ = surface;
                            self->pointerX_ = wl_fixed_to_int(x);
                            self->pointerY_ = wl_fixed_to_int(y);
                        },
                        .leave = [](void *data, wl_pointer *, uint32_t, wl_surface *surface) {
                            auto *self = static_cast<WaylandBridge *>(data);
                            if (self->pointerSurface_ == surface) self->pointerSurface_ = nullptr;
                            const auto sink = self->sinks_.find(surface);
                            if (sink != self->sinks_.end() && sink->second->leave) {
                                const auto callback = sink->second->leave;
                                callback();
                            }
                        },
                        .motion = [](void *data, wl_pointer *, uint32_t, wl_fixed_t x, wl_fixed_t y) {
                            auto *self = static_cast<WaylandBridge *>(data);
                            self->pointerX_ = wl_fixed_to_int(x);
                            self->pointerY_ = wl_fixed_to_int(y);
                        },
                        .button = [](void *data, wl_pointer *, uint32_t, uint32_t, uint32_t button, uint32_t state) {
                            auto *self = static_cast<WaylandBridge *>(data);
                            if (state != WL_POINTER_BUTTON_STATE_PRESSED || !self->pointerSurface_) return;
                            if (const auto mapped = xButton(button))
                                self->pointerEvent(self->pointerSurface_, self->pointerX_, self->pointerY_, mapped);
                        },
                        .axis = [](void *, wl_pointer *, uint32_t, uint32_t, wl_fixed_t) {},
                        .frame = [](void *, wl_pointer *) {},
                        .axis_source = [](void *, wl_pointer *, uint32_t) {},
                        .axis_stop = [](void *, wl_pointer *, uint32_t, uint32_t) {},
                        .axis_discrete = [](void *data, wl_pointer *, uint32_t axis, int32_t discrete) {
                            auto *self = static_cast<WaylandBridge *>(data);
                            if (axis != WL_POINTER_AXIS_VERTICAL_SCROLL || !discrete || !self->pointerSurface_) return;
                            self->pointerEvent(self->pointerSurface_, self->pointerX_, self->pointerY_, discrete > 0 ? 5 : 4);
                        },
                    };
                    wl_pointer_add_listener(self->pointer_, &pointerListener, self);
                }
            },
            .name = [](void *, wl_seat *, const char *) {},
        };
        wl_seat_add_listener(seat_, &seatListener, this);
    }
    wl_display_roundtrip(display_);
    reason_ = nullptr;
    return true;
}
void WaylandBridge::teardown() {
    ++generation_;
    if (display_)
        fprintf(stderr, "Qingjian wayland bridge: teardown generation=%llu\n", static_cast<unsigned long long>(generation_));
    sinks_.clear();
    pointerSurface_ = nullptr;
    outputs_.clear();
    windows_.clear();
    if (pointer_) { wl_pointer_destroy(pointer_); pointer_ = nullptr; }
    if (seat_) { wl_seat_destroy(seat_); seat_ = nullptr; }
    if (plasmaWindows_) { org_kde_plasma_window_management_destroy(plasmaWindows_); plasmaWindows_ = nullptr; }
    if (xdgOutput_) { zxdg_output_manager_v1_destroy(xdgOutput_); xdgOutput_ = nullptr; }
    if (viewporter_) { wp_viewporter_destroy(viewporter_); viewporter_ = nullptr; }
    if (layerShell_) { zwlr_layer_shell_v1_destroy(layerShell_); layerShell_ = nullptr; }
    if (inputPanel_) { zwp_input_panel_v1_destroy(inputPanel_); inputPanel_ = nullptr; }
    if (shm_) { wl_shm_destroy(shm_); shm_ = nullptr; }
    if (compositor_) { wl_compositor_destroy(compositor_); compositor_ = nullptr; }
    if (registry_) { wl_registry_destroy(registry_); registry_ = nullptr; }
    if (display_) { wl_display_disconnect(display_); display_ = nullptr; }
}
bool WaylandBridge::ready() {
    if (noLayerShell_) return false;
    if (display_ && wl_display_get_error(display_)) {
        const wl_interface *iface = nullptr;
        uint32_t id = 0;
        const int code = wl_display_get_protocol_error(display_, &iface, &id);
        fprintf(stderr, "Qingjian wayland bridge: connection error=%d protocol=%d interface=%s object=%u\n",
                wl_display_get_error(display_), code, iface && iface->name ? iface->name : "-", id);
        teardown();
        nextRetry_ = nowUs() + 1000000;
    }
    if (!display_ && nowUs() >= nextRetry_) connect();
    return display_ && layerShell_ && !wl_display_get_error(display_);
}
int WaylandBridge::fd() const { return display_ ? wl_display_get_fd(display_) : -1; }
bool WaylandBridge::healthy() const { return display_ && !wl_display_get_error(display_); }
void WaylandBridge::dispatch() {
    auto self = shared_from_this();
    if (!display_ || wl_display_get_error(display_)) {
        const wl_interface *iface = nullptr;
        uint32_t id = 0;
        const auto code = display_ ? wl_display_get_protocol_error(display_, &iface, &id) : 0;
        return;
    }
    wl_display_dispatch_pending(display_);
    pollfd descriptor{wl_display_get_fd(display_), POLLIN, 0};
    if (::poll(&descriptor, 1, 0) == 1 && (descriptor.revents & POLLIN)) {
        while (wl_display_prepare_read(display_) != 0) wl_display_dispatch_pending(display_);
        wl_display_read_events(display_);
        wl_display_dispatch_pending(display_);
    }
}
void WaylandBridge::drain() {
    auto self = shared_from_this();
    if (display_ && !wl_display_get_error(display_)) wl_display_dispatch_pending(display_);
}
void WaylandBridge::flush() {
    if (display_ && !wl_display_get_error(display_)) wl_display_flush(display_);
}
void WaylandBridge::registerSurface(wl_surface *surface, PointerSink *sink) { sinks_[surface] = sink; }
void WaylandBridge::unregisterSurface(wl_surface *surface) {
    sinks_.erase(surface);
    if (pointerSurface_ == surface) pointerSurface_ = nullptr;
}
void WaylandBridge::pointerEvent(wl_surface *surface, int x, int y, unsigned button) {
    const auto sink = sinks_.find(surface);
    if (sink == sinks_.end() || !sink->second->click) return;
    // 回调可能同步销毁承载并摘除登记；先拷贝再调用。
    const auto callback = sink->second->click;
    callback(x, y, button);
}
bool waylandProbeReady() { return WaylandBridge::shared()->ready(); }
}
