//! 组句之外的命令修饰键交还应用（#1254）：Wayland 转发丢修饰位，不能再吞。
#include "key/passthrough.h"
#include "qingjian.h"
#include "support/input.h"
#include <fcitx/inputcontextmanager.h>
#include <fcitx/inputmethodentry.h>
#include <cassert>
#include <cstdlib>
#include <string>

namespace {
fcitx::KeyStates states(fcitx::KeyState state) { return fcitx::KeyStates(state); }

bool returns(fcitx::KeySym sym, fcitx::KeyStates states, const char *frontend = "wayland",
             bool composing = false) {
    return qingjian::returnsToApplication(fcitx::Key(sym, states), frontend, composing);
}
}

int main() {
    const auto ctrl = states(fcitx::KeyState::Ctrl);
    const auto alt = states(fcitx::KeyState::Alt);
    const auto super = states(fcitx::KeyState::Super);
    const auto shift = states(fcitx::KeyState::Shift);

    // Wayland、组句之外：Ctrl / Alt / Win 的组合都交还应用（复制粘贴、撤销、菜单、系统快捷键）。
    for (auto sym : {FcitxKey_c, FcitxKey_v, FcitxKey_a, FcitxKey_z, FcitxKey_Left, FcitxKey_Delete})
        assert(returns(sym, ctrl));
    assert(returns(FcitxKey_Left, alt)); // 按词移动
    assert(returns(FcitxKey_F4, alt)); // 关窗口
    assert(returns(FcitxKey_Left, super)); // 系统窗口操作
    assert(returns(FcitxKey_c, ctrl | shift)); // Ctrl+Shift+C

    // 单击切换的 Ctrl 本身、Space（Ctrl / Ctrl+Alt+Space 切换中英）照旧交给 Server。
    assert(!returns(FcitxKey_Control_L, ctrl));
    assert(!returns(FcitxKey_Control_R, ctrl));
    assert(!returns(FcitxKey_space, ctrl));
    assert(!returns(FcitxKey_space, ctrl | alt));

    // 没有命令修饰键的按键不受影响；组句里也不受影响（数字键、联想组合键还要用）。
    assert(!returns(FcitxKey_c, shift));
    assert(!returns(FcitxKey_c, fcitx::KeyStates()));
    assert(!returns(FcitxKey_c, ctrl, "wayland", true));

    // 别的框架前端转发时带修饰位：保持原样，仍由 Server 判定。
    for (const char *frontend : {"test", "dbus", "xim", "ibus"}) assert(!returns(FcitxKey_c, ctrl, frontend));

    // 真按键路径：Wayland 上下文里 Ctrl+C 不消费、不转发。
    char directory[] = "/tmp/qingjian-command-XXXXXX";
    assert(mkdtemp(directory));
    const std::string socketPath = std::string(directory) + "/absent.sock";
    setenv("QINGJIAN_SOCKET", socketPath.c_str(), 1);
    setenv("XDG_CONFIG_HOME", directory, 1);
    setenv("XDG_DATA_HOME", directory, 1);
    {
        char program[] = "qingjian-command";
        char disable[] = "--disable=all";
        char *arguments[] = {program, disable, nullptr};
        fcitx::Instance instance(2, arguments);
        instance.initialize();
        fcitx::QingjianEngine engine(&instance.addonManager());
        Input context(instance.inputContextManager());
        context.backend = "wayland";
        const fcitx::InputMethodEntry entry("qingjian", "Qingjian", "zh", "qingjian");
        fcitx::KeyEvent copy(&context, fcitx::Key(FcitxKey_c, ctrl));
        engine.keyEvent(entry, copy);
        assert(!copy.filtered());
        fcitx::KeyEvent release(&context, fcitx::Key(FcitxKey_c, ctrl), true);
        engine.keyEvent(entry, release);
        assert(!release.filtered());
        assert(context.forwarded.empty());
    }
    return 0;
}
