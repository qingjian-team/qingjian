//! 复制前端按键来源；GNOME IBus 代理路径由 Shell 按键凭证补足窗口身份。
#pragma once
#include <fcitx-utils/dbus/objectvtable.h>
#include <fcitx-utils/dbus/message.h>
#include <fcitx/event.h>
#include <fcitx/inputcontext.h>
#include <iomanip>
#include <optional>
#include <sstream>
#include <string>

namespace qingjian::panel {
struct KeyOrigin final {
    std::string frontend;

    std::string sender;

    std::string path;

    std::string context;

    std::string program;

    std::string method;

    uint32_t time = 0;

    uint32_t code = 0;

    uint32_t sym = 0;

    bool release = false;

    static std::optional<KeyOrigin> capture(const fcitx::KeyEvent &event) {
        auto *context = event.inputContext();
        if (!context || !context->hasFocus()) return {};
        if (context->frontendName() == "ibus") {
            if (event.isRelease() || context->display().find("wayland:") != 0) return {};
            const auto code = static_cast<uint32_t>(event.rawKey().code());
            if (!code) return {};
            std::ostringstream uuid;
            uuid << std::hex << std::setfill('0');
            for (auto byte : context->uuid()) uuid << std::setw(2) << static_cast<unsigned>(byte);
            // IBus 的 GNOME Shell 代理不把原始 D-Bus 对象暴露给插件，事件时间也固定为 0。
            // 扩展端用同一按键的 keysym / keycode 和当前聚焦窗口签发短时凭证。
            return KeyOrigin{"ibus", {}, {}, uuid.str(), context->program(), "ProcessKeyEvent", 0, code,
                static_cast<uint32_t>(event.rawKey().sym()), false};
        }
        if (context->frontendName() != "dbus") return {};
        auto *object = dynamic_cast<fcitx::dbus::ObjectVTableBase *>(context);
        constexpr const char *interface = "org.fcitx.Fcitx.InputContext1";
        if (!object || !object->isRegistered() || object->interface() != interface) return {};
        const auto *message = object->currentMessage();
        if (!message || message->type() != fcitx::dbus::MessageType::MethodCall ||
            message->interface() != interface || message->path() != object->path() ||
            message->signature() != "uuubu") return {};
        const auto member = message->member();
        if (member != "ProcessKeyEvent" && member != "ProcessKeyEventBatch") return {};
        const auto sender = message->sender();
        if (sender.size() < 2 || sender.front() != ':') return {};
        std::ostringstream uuid;
        uuid << std::hex << std::setfill('0');
        for (auto byte : context->uuid()) uuid << std::setw(2) << static_cast<unsigned>(byte);
        // currentMessage 在框架返回方法时清空；不保存裸指针、不读取/重绕消息体。
        // dbusfrontend 在 CHECK_SENDER_OR_RETURN 之后同步调用此 KeyEvent。
        return KeyOrigin{"dbus", sender, message->path(), uuid.str(), {}, member,
            static_cast<uint32_t>(event.time()), static_cast<uint32_t>(event.rawKey().code()),
            static_cast<uint32_t>(event.rawKey().sym()), event.isRelease()};
    }
};
}
