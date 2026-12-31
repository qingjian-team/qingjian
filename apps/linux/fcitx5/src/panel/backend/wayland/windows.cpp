//! 窗口状态与几何只缓存摆位需要的部分；变更标记交给控制器重新摆位。
#include "windows.h"
namespace qingjian::panel {
namespace {
constexpr uint32_t activeFlag = 0x1;
constexpr size_t maxWindows = 256;
// libwayland 对空监听槽直接 abort；用不到的事件也要给空实现。
void ignoreString(void *, org_kde_plasma_window *, const char *) {}
void ignoreInt(void *, org_kde_plasma_window *, int32_t) {}
void ignoreUint(void *, org_kde_plasma_window *, uint32_t) {}
void ignorePlain(void *, org_kde_plasma_window *) {}
void ignoreParent(void *, org_kde_plasma_window *, org_kde_plasma_window *) {}
void ignoreMenu(void *, org_kde_plasma_window *, const char *, const char *) {}
void windowState(void *data, org_kde_plasma_window *, uint32_t flags) {
    auto *window = static_cast<Windows::Window *>(data);
    window->active = (flags & activeFlag) != 0;
    if (window->owner) window->owner->refreshActive();
}
void windowGeometry(void *data, org_kde_plasma_window *, int32_t x, int32_t y, uint32_t width, uint32_t height) {
    auto *window = static_cast<Windows::Window *>(data);
    window->frame = fcitx::Rect(x, y, x + static_cast<int>(width), y + static_cast<int>(height));
    window->hasFrame = true;
    if (window->owner && window->active) window->owner->markChanged();
}
void windowClientGeometry(void *data, org_kde_plasma_window *, int32_t x, int32_t y, uint32_t width, uint32_t height) {
    auto *window = static_cast<Windows::Window *>(data);
    window->client = fcitx::Rect(x, y, x + static_cast<int>(width), y + static_cast<int>(height));
    window->hasClient = true;
    if (window->owner && window->active) window->owner->markChanged();
}
void windowUnmapped(void *data, org_kde_plasma_window *proxy) {
    auto *window = static_cast<Windows::Window *>(data);
    auto *owner = window->owner;
    const auto uuid = window->uuid;
    window->active = false;
    window->proxy = nullptr;
    org_kde_plasma_window_destroy(proxy);
    if (owner) {
        owner->refreshActive();
        owner->markChanged();
        owner->forget(uuid);
    }
}
const org_kde_plasma_window_listener windowListener = {
    .title_changed = ignoreString,
    .app_id_changed = ignoreString,
    .state_changed = windowState,
    .virtual_desktop_changed = ignoreInt,
    .themed_icon_name_changed = ignoreString,
    .unmapped = windowUnmapped,
    .initial_state = ignorePlain,
    .parent_window = ignoreParent,
    .geometry = windowGeometry,
    .icon_changed = ignorePlain,
    .pid_changed = ignoreUint,
    .virtual_desktop_entered = ignoreString,
    .virtual_desktop_left = ignoreString,
    .application_menu = ignoreMenu,
    .activity_entered = ignoreString,
    .activity_left = ignoreString,
    .resource_name_changed = ignoreString,
    .client_geometry = windowClientGeometry,
    .mapped = ignorePlain,
    .resource_class_changed = ignoreString,
};
void ignoreDesktopState(void *, org_kde_plasma_window_management *, uint32_t) {}
void ignoreWindowId(void *, org_kde_plasma_window_management *, uint32_t) {}
void ignoreIds(void *, org_kde_plasma_window_management *, wl_array *) {}
void ignoreUuids(void *, org_kde_plasma_window_management *, const char *) {}
void ignoreStacking(void *, org_kde_plasma_window_management *) {}
void managementWindowUuid(void *data, org_kde_plasma_window_management *management, uint32_t, const char *uuid) {
    auto *windows = static_cast<Windows *>(data);
    auto *window = windows->find(uuid);
    if (!window || window->proxy) return;
    auto *proxy = org_kde_plasma_window_management_get_window_by_uuid(management, uuid);
    if (!proxy) return;
    window->proxy = proxy;
    org_kde_plasma_window_add_listener(proxy, &windowListener, window);
}
const org_kde_plasma_window_management_listener managementListener = {
    .show_desktop_changed = ignoreDesktopState,
    .window = ignoreWindowId,
    .stacking_order_changed = ignoreIds,
    .stacking_order_uuid_changed = ignoreUuids,
    .window_with_uuid = managementWindowUuid,
    .stacking_order_changed_2 = ignoreStacking,
};
}
Windows::~Windows() { clear(); }
void Windows::clear() {
    for (auto &[uuid, window] : windows_) if (window.proxy) org_kde_plasma_window_destroy(window.proxy);
    windows_.clear();
    active_.clear();
    management_ = nullptr;
    version_ = 0;
    changed_ = false;
}
void Windows::bind(org_kde_plasma_window_management *management, uint32_t version) {
    management_ = management;
    version_ = version;
    org_kde_plasma_window_management_add_listener(management, &managementListener, this);
}
Windows::Window *Windows::find(const std::string &uuid) {
    const auto found = windows_.find(uuid);
    if (found != windows_.end()) return &found->second;
    if (windows_.size() >= maxWindows) return nullptr;
    auto &window = windows_[uuid];
    window.owner = this;
    window.uuid = uuid;
    return &window;
}
void Windows::refreshActive() {
    std::string active;
    for (const auto &[uuid, window] : windows_) if (window.active && window.proxy) { active = uuid; break; }
    if (active != active_) {
        active_ = std::move(active);
        changed_ = true;
    }
}
void Windows::forget(const std::string &uuid) { windows_.erase(uuid); }
std::optional<fcitx::Rect> Windows::activeClient() const {
    const auto found = windows_.find(active_);
    if (found == windows_.end()) return {};
    if (found->second.hasClient) return found->second.client;
    // 旧 KWin 没有客户区几何，用外框近似（偏差在装饰高度内）。
    if (found->second.hasFrame) return found->second.frame;
    return {};
}
std::optional<fcitx::Rect> Windows::activeFrame() const {
    const auto found = windows_.find(active_);
    if (found == windows_.end() || !found->second.hasFrame) return {};
    return found->second.frame;
}
}
