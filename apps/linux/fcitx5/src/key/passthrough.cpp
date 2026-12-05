//! Wayland 转发丢修饰位的补偿：命令修饰键在组句之外不消费。
#include "passthrough.h"
#include <fcitx-utils/keysym.h>
namespace qingjian {
bool returnsToApplication(const fcitx::Key &key, std::string_view frontend, bool composing) {
    if (composing || frontend != "wayland") return false;
    const auto command = fcitx::KeyStates(fcitx::KeyState::Ctrl)
        | fcitx::KeyStates(fcitx::KeyState::Alt) | fcitx::KeyStates(fcitx::KeyState::Super)
        | fcitx::KeyStates(fcitx::KeyState::Hyper);
    if (!key.states().testAny(command)) return false;
    switch (key.sym()) {
    case FcitxKey_Control_L:
    case FcitxKey_Control_R: // 单击 Ctrl 切换中英，松开时才认
    case FcitxKey_space: // Ctrl / Ctrl+Alt+Space 切换中英
        return false;
    default:
        return true;
    }
}
}
