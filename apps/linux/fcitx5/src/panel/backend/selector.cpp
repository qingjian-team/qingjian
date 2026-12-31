//! 显示协议选择与连接创建，不读取 DISPLAY 或 XDG_SESSION_TYPE。
#include "selector.h"
#include "probe.h"
#if defined(QJ_X11_BACKEND)
#include "xcb.h"
#endif
#if defined(QJ_WAYLAND_BACKEND)
#include "wayland.h"
#endif
namespace qingjian::panel {
std::unique_ptr<Backend> openBackend(const std::string &display, const char **reason) {
    const auto probe = probeBackend(display);
    if (reason) *reason = probe.reason;
    if (!probe.available) return {};
    switch (probe.display) {
    case DisplayKind::X11:
#if defined(QJ_X11_BACKEND)
        return openXcb(display.substr(4), reason);
#else
        return {};
#endif
    case DisplayKind::Wayland:
#if defined(QJ_WAYLAND_BACKEND)
        return openWayland(display.substr(8), reason);
#else
        return {};
#endif
    case DisplayKind::Unknown: return {};
    }
    return {};
}
}
