//! Linux 候选窗后端能力探针。
#include "probe.h"
#include <string_view>

namespace qingjian::panel {
namespace {
bool prefixed(std::string_view value, std::string_view prefix) {
    return value.size() > prefix.size() && value.substr(0, prefix.size()) == prefix;
}
}

DisplayKind displayKind(const std::string &display) {
    if (prefixed(display, "x11:")) return DisplayKind::X11;
    // Fcitx 默认连接的 name 为空，因此 "wayland:" 本身也是合法 display。
    if (display.starts_with("wayland:")) return DisplayKind::Wayland;
    return DisplayKind::Unknown;
}

BackendProbe probeBackend(const std::string &display) {
    switch (displayKind(display)) {
    case DisplayKind::X11:
#if defined(QJ_X11_BACKEND)
        return {DisplayKind::X11, true, false, "X11 backend available"};
#else
        return {DisplayKind::X11, false, false, "X11 backend not built"};
#endif
    case DisplayKind::Wayland:
#if defined(QJ_WAYLAND_BACKEND)
        // 运行时再探 layer-shell；GNOME 不提供，由 GnomePanel 单独协商。
        return {DisplayKind::Wayland, true, false, "Wayland layer-shell backend available"};
#else
        // GNOME Shell 50 的 Wayland 展示由 GnomePanel 单独协商；通用 Wayland popup 仍回退。
        return {DisplayKind::Wayland, false, false, "no GNOME Shell Wayland backend"};
#endif
    case DisplayKind::Unknown:
        return {DisplayKind::Unknown, false, false, "unknown display"};
    }
    return {};
}
}
