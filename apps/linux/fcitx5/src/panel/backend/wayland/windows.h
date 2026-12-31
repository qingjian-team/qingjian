//! Plasma 窗口管理：活动窗口的客户区几何，把客户端相对光标矩形换算到全局逻辑坐标。
#pragma once
#include <fcitx-utils/rect.h>
#include <plasma-window-management-client.h>
#include <map>
#include <optional>
#include <string>
#include <utility>
namespace qingjian::panel {
class Windows final {
public:
    struct Window final {
        org_kde_plasma_window *proxy = nullptr;

        Windows *owner = nullptr;

        std::string uuid;

        bool active = false;

        fcitx::Rect frame, client;

        bool hasFrame = false, hasClient = false;
    };
    ~Windows();
    /// KWin 只向桌面文件声明了该接口的进程暴露全局；version < 18 时没有客户区几何。
    void bind(org_kde_plasma_window_management *management, uint32_t version);
    void clear();
    bool available() const { return management_ != nullptr; }
    /// 活动窗口的客户区（不含装饰）与外框几何；逻辑坐标。
    std::optional<fcitx::Rect> activeClient() const;
    std::optional<fcitx::Rect> activeFrame() const;
    bool takeChanged() { return std::exchange(changed_, false); }
    void refreshActive();
    /// 窗口销毁后移除，避免长会话触达 256 上限后新活动窗口不再被跟踪。
    void forget(const std::string &uuid);
    void markChanged() { changed_ = true; }
    /// 超出上限的窗口不跟踪；返回空表示忽略。
    Window *find(const std::string &uuid);
private:
    org_kde_plasma_window_management *management_ = nullptr;

    uint32_t version_ = 0;

    std::map<std::string, Window> windows_;

    std::string active_;

    bool changed_ = false;
};
}
