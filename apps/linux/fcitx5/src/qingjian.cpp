//! 默认候选面板；异步排队按键，连接失效时不重放未确认请求。
#include "qingjian.h"
#include "candidate/list.h"
#include "candidate/word.h"
#include "key/mapping.h"
#include "panel/gnome/diagnostics.h"
#include "../../surrounding.h"
#include <fcitx/addonmanager.h>
#include <fcitx/inputcontext.h>
#include <fcitx/inputcontextmanager.h>
#include <fcitx/inputpanel.h>
#include <fcitx/userinterfacemanager.h>
#include <fcitx-utils/log.h>
#include <iomanip>
#include <algorithm>
#include <optional>
#include <sstream>
#include <stdexcept>
#include <sys/socket.h>
#include <cerrno>

namespace fcitx {
namespace {
/// 组句期间多久问一次 Server：与 Windows DLL 的轮询间隔相同，本地整句模型的结果晚一拍到。
constexpr uint64_t POLL_INTERVAL_US = 80000;
/// 定时器精度：sd-event 把 0 当缺省的 250 ms，允许晚到四分之一秒，轮询就没了节拍。
constexpr uint64_t POLL_ACCURACY_US = 1000;
std::string contextIdentity(const InputContext *context) {
    std::ostringstream out;
    out << std::hex << std::setfill('0');
    for (auto byte : context->uuid()) out << std::setw(2) << static_cast<unsigned>(byte);
    return out.str();
}
/// 只清插件自己写进面板的字段。InputPanel::reset() 还会清 auxUp 与 overlayMessage，
/// 那是框架用来显示「输入法信息」（切输入法的一秒提示）的地方：跟着一起清掉，切到青简时
/// 的提示就只剩一帧（#311）。框架自己的定时器仍会把这些临时内容收走，这里不必代劳。
void clearPanel(InputPanel &panel) {
    panel.setPreedit(Text());
    panel.setClientPreedit(Text());
    panel.setCandidateList(nullptr);
    panel.setAuxDown(Text());
}
/// 拼音行的分段拼成一行；光标从字符数换成 Fcitx 要的字节偏移。
Text pinyinLine(const nlohmann::json &segments, size_t cursor) {
    Text line;
    for (const auto &segment : segments) line.append(segment.at("text").get<std::string>(), TextFormatFlag::Underline);
    const auto raw = line.toString();
    size_t bytes = 0;
    for (size_t chars = 0; bytes < raw.size() && chars < cursor; ++bytes) if ((static_cast<unsigned char>(raw[bytes]) & 0xc0) != 0x80) ++chars;
    while (bytes < raw.size() && (static_cast<unsigned char>(raw[bytes]) & 0xc0) == 0x80) ++bytes;
    line.setCursor(static_cast<int>(bytes));
    return line;
}
}
QingjianEngine::QingjianEngine(AddonManager *manager)
    : instance_(manager->instance()), shared_(std::make_shared<qingjian::SharedConnection>()),
      sessions_([this](InputContext &context) {
          const auto id = shared_->nextSession++;
          shared_->contexts.emplace(id, context.watch());
          return new qingjian::Session(shared_, id);
      }) {
    qingjian::panel::prepareRenderer();
#if defined(QJ_RENDER_FFI)
    appearance_ = std::make_unique<qingjian::panel::Appearance>(instance_->eventLoop(), [this] {
        const auto contexts = shared_->contexts;
        for (const auto &[id, watched] : contexts) {
            (void)id;
            if (auto *context = watched.get()) {
                auto *session = context->propertyFor(&sessions_);
                if (session->opened && context->hasFocus() && !session->lastFrame.is_null())
                    redrawPanel(context);
            }
        }
    });
#endif
    FCITX_INFO() << "Qingjian diagnostic logging enabled (input contents excluded)";
    shared_->deferred = instance_->eventLoop().addDeferEvent([this](EventSource *event) {
        event->setEnabled(false);
        if (async_) { pump(); return true; }
        if (shared_->connection.connected() && !shared_->flush()) disconnectAll("deferred-close");
        return true;
    });
    shared_->deferred->setEnabled(false);
    osdDefer_ = instance_->eventLoop().addDeferEvent([this](EventSource *event) {
        event->setEnabled(false);
#ifdef QINGJIAN_HAS_CUSTOM_IM_INFO
        // showCustomInputMethodInformation 不看全局设置里的「切换输入法时显示输入法信息」，
        // 这里自己补上，关掉该项的用户切中英时也不弹，与框架切输入法时的气泡保持一致。
        if (auto *context = osdContext_.get();
            context && !osdText_.empty() && instance_->globalConfig().showInputMethodInformation())
            instance_->showCustomInputMethodInformation(context, osdText_);
#endif
        osdText_.clear();
        return true;
    });
    osdDefer_->setEnabled(false);
    instance_->inputContextManager().registerProperty("qingjian-session", &sessions_);
    capabilityWatcher_ = instance_->watchEvent(EventType::InputContextCapabilityChanged, EventWatcherPhase::PreInputMethod, [this](Event &event) {
        auto *context = static_cast<InputContextEvent &>(event).inputContext();
        auto *session = context->propertyFor(&sessions_);
        ++session->lifecycle;
        session->focusIdentity.invalidate();
        session->panel.hide(context);
        if (context->propertyFor(&sessions_)->opened || async_) syncPrivacy(context);
    });
    focusWatcher_ = instance_->watchEvent(EventType::InputContextFocusOut, EventWatcherPhase::PreInputMethod, [this](Event &event) {
        auto *context = static_cast<InputContextEvent &>(event).inputContext();
        auto *session = context->propertyFor(&sessions_);
        logLifecycle(context, "focus-out");
        ++session->lifecycle;
        session->focused = false;
        session->focusIdentity.invalidate();
        session->panel.hide(context);
        session->selectionText.clear();
        if (session->opened || async_) exchange(context, {{"Focus", {{"focused", false}}}}, false);
    });
    cursorWatcher_ = instance_->watchEvent(EventType::InputContextCursorRectChanged,
        EventWatcherPhase::PostInputMethod, [this](Event &event) {
            auto *context = static_cast<InputContextEvent &>(event).inputContext();
            auto *session = context->propertyFor(&sessions_);
            if (session->opened && context->hasFocus() && session->panel.active() &&
                !session->lastFrame.is_null())
                redrawPanel(context);
        });
    keyboardWatcher_ = instance_->watchEvent(EventType::VirtualKeyboardVisibilityChanged, EventWatcherPhase::PostInputMethod, [this](Event &) {
        if (!instance_->userInterfaceManager().isVirtualKeyboardVisible()) return;
        const auto contexts = shared_->contexts;
        for (const auto &[id, watched] : contexts) {
            (void)id;
            auto *context = watched.get();
            if (!context) continue;
            auto *session = context->propertyFor(&sessions_);
            const auto redraw = session->panel.active();
            session->panel.hide(context);
            if (session->opened && redraw) context->updateUserInterface(UserInterfaceComponent::InputPanel);
            context = watched.get();
            if (!context) continue;
            if (session->opened && session->displayIdentity.is_object() && !notice(context, {{"DisplayAcknowledged", {
                {"session", session->id}, {"identity", session->displayIdentity}, {"senses", nlohmann::json::array()}}}})) disconnectAll("display-acknowledgment");
        }
    });
}
QingjianEngine::~QingjianEngine() {
    *alive_ = false;
    async_.reset();
    pending_.clear();
    poller_.reset(); polled_.unwatch();
    capabilityWatcher_.reset(); focusWatcher_.reset(); cursorWatcher_.reset(); keyboardWatcher_.reset();
    shared_->watcher.reset(); shared_->deferred.reset(); shared_->connection.close();
    const auto contexts = shared_->contexts;
    shared_->contexts.clear();
    for (const auto &[id, watched] : contexts) {
        (void)id;
        if (auto *context = watched.get()) {
            context->propertyFor(&sessions_)->opened = false;
            context->inputPanel().reset();
        }
    }
    sessions_.unregister();
}
void QingjianEngine::clear(InputContext *context) {
    if (polled_.get() == context) stopPolling();
    const auto watched = context->watch();
    auto *session = context->propertyFor(&sessions_);
    const auto revision = ++session->revision;
    session->displayIdentity = nullptr;
    session->lastFrame = nullptr;
    session->focusIdentity.invalidate();
    session->panel.invalidate(context);
    session->clientPreedit = false;
    session->selectionText.clear();
    clearPanel(context->inputPanel());
    context->updatePreedit();
    if (watched.get() && session->revision == revision)
        context->updateUserInterface(UserInterfaceComponent::InputPanel);
}
void QingjianEngine::logLifecycle(InputContext *context, const char *reason) {
    const auto &panel = context->inputPanel();
    if (panel.preedit().empty() && panel.clientPreedit().empty() && !panel.candidateList()) return;
    const auto *session = context->propertyFor(&sessions_);
    FCITX_INFO() << "Qingjian lifecycle: reason=" << reason << " session=" << session->id
                 << " generation=" << session->generation << " revision=" << session->revision
                 << " focused=" << context->hasFocus() << " opened=" << session->opened;
}
void QingjianEngine::disconnectAll(const char *reason) {
    if (shared_->clearing) return;
    FCITX_WARN() << "Qingjian connection lost: reason=" << reason << " generation=" << shared_->generation;
    shared_->clearing = true;
    if (async_) {
        ++shared_->generation;
        async_->cancel();
        pending_.clear();
        reconnect_ = true;
    }
    shared_->watcher.reset();
    shared_->connection.close();
    stopPolling();
    shared_->retired.clear();
    const auto contexts = shared_->contexts;
    // 先让全部会话失效，再调用可重入的 UI；清理期间禁止重新连接。
    for (const auto &[id, watched] : contexts) {
        (void)id;
        if (auto *context = watched.get()) {
            auto *session = context->propertyFor(&sessions_);
            logLifecycle(context, "disconnect");
            session->opened = false;
            session->opening = false;
            session->focused = false;
            session->capabilities = nullptr;
            ++session->revision;
        }
    }
    for (const auto &[id, watched] : contexts)
        if (auto *context = watched.get(); context && shared_->contexts.contains(id)) clear(context);
    shared_->clearing = false;
}
void QingjianEngine::disconnect(InputContext *context) {
    auto *session = context->propertyFor(&sessions_);
    if (session->opened) {
        shared_->retire(session->id);
        session->id = shared_->nextSession++;
        shared_->contexts.emplace(session->id, context->watch());
    }
    session->opened = false;
    session->focused = false;
    session->capabilities = nullptr;
    clear(context);
}
bool QingjianEngine::connect(InputContext *context) {
    auto *session = context->propertyFor(&sessions_);
    const auto watched = context->watch();
    if (shared_->clearing) return false;
    if (session->opened) {
        if (session->focused != context->hasFocus()) {
            session->focused = context->hasFocus();
            exchange(context, {{"Focus", {{"focused", session->focused}}}}, false);
        }
        return watched.get() && session->opened;
    }
    const char *reason = "close-exchange";
    try {
        if (!shared_->connection.connected()) {
            if (!shared_->connection.open()) return false;
            ++shared_->generation;
            shared_->retired.clear();
            shared_->watcher = instance_->eventLoop().addIOEvent(shared_->connection.fd(), IOEventFlag::In,
                [this](EventSourceIO *, int fd, IOEventFlags) {
                    char byte;
                    auto count = recv(fd, &byte, 1, MSG_PEEK | MSG_DONTWAIT);
                    if (count >= 0 || (errno != EAGAIN && errno != EWOULDBLOCK && errno != EINTR))
                        disconnectAll(count == 0 ? "socket-closed" : count > 0 ? "unexpected-socket-data" : "socket-error");
                    return true;
                });
        }
        if (!shared_->flush()) throw std::runtime_error("close exchange");
        session->generation = shared_->generation;
        nlohmann::json response;
        reason = "handshake-response";
        if (!shared_->connection.send({{"OpenSession", {{"session", session->id}, {"app", context->program()}, {"protocol", 11}}}}, &response)
            || response.at("Update").at("session") != session->id
            || response.at("Update").at("linux_ui").at("version") != 3)
            throw std::runtime_error("protocol mismatch");
        reason = "linux-handshake-response";
        if (!shared_->connection.send({{"LinuxHello", {{"version", 3}, {"session", session->id}, {"generation", session->generation}, {"context", contextIdentity(context)}}}}, &response)
            || response.at("LinuxHello").at("version") != 3 || response.at("LinuxHello").at("session") != session->id) throw std::runtime_error("linux handshake");
        session->preeditMode = response.at("LinuxHello").at("preedit").get<std::string>();
        if (session->preeditMode != "both" && session->preeditMode != "window" && session->preeditMode != "inline")
            throw std::runtime_error("preedit mode");
        session->opened = true;
        if (!syncPrivacy(context)) return false;
        session->focused = context->hasFocus();
        exchange(context, {{"Focus", {{"focused", session->focused}}}}, false);
        return watched.get() && session->opened;
    } catch (const std::exception &) { disconnectAll(reason); return false; }
}
bool QingjianEngine::syncPrivacy(InputContext *context) {
    auto *session = context->propertyFor(&sessions_);
    const auto caps = context->capabilityFlags();
    nlohmann::json facts = {{"sensitive", caps.test(CapabilityFlag::Sensitive)},
        {"password", caps.test(CapabilityFlag::Password)}, {"disabled", caps.test(CapabilityFlag::Disable)}};
    if (async_) {
        if (session->capabilities != facts) {
            queueEvent(context, {{"Capabilities", facts}}, false);
            clear(context);
        }
        return !caps.test(CapabilityFlag::Password) && !caps.test(CapabilityFlag::Disable);
    }
    if (session->capabilities != facts) {
        logLifecycle(context, "capability-change");
        const auto watched = context->watch();
        const auto generation = session->generation;
        // 能力先由 Server 确认，再触发可能同步重入的 UI 清理。
        // clear 中的 Reset / Focus / 按键已处于新隐私状态；更新能力由内层覆盖，
        // 外层清理返回后不再写缓存，避免把更近的能力覆盖回旧值。
        exchange(context, {{"Capabilities", facts}}, false);
        if (!watched.get() || !session->opened || session->generation != generation) return false;
        session->capabilities = facts;
        session->clientPreedit = false;
        clear(context);
        if (!watched.get() || !session->opened) return false;
    }
    // 能力清理可重入；以回调后的最新能力决定是否关闭此会话。
    const auto currentCaps = context->capabilityFlags();
    if (currentCaps.test(CapabilityFlag::Password) || currentCaps.test(CapabilityFlag::Disable)) {
        disconnect(context);
        return false;
    }
    return session->opened;
}
bool QingjianEngine::exchange(InputContext *context, const nlohmann::json &event, bool display,
                              const nlohmann::json *received) {
    if (async_ && !received) { queueEvent(context, event, display); return true; }
    auto *session = context->propertyFor(&sessions_);
    const auto watched = context->watch();
    const auto generation = session->generation;
    const auto lifecycle = session->lifecycle;
    const auto capabilities = context->capabilityFlags();
    const bool focused = context->hasFocus();
    bool consumed = false;
    const char *reason = "event-exchange";
    try {
        nlohmann::json response;
        if (received) response = *received;
        else if (!session->opened || !shared_->connection.send({{"LinuxEvent", {{"session", session->id}, {"event", event}}}}, &response))
            throw std::runtime_error("event exchange");
        reason = "event-response";
        if (response.contains("Ignored") && response.at("Ignored").at("session") == session->id) return true;
        if (response.contains("RequestSelection")) {
            const auto &request = response.at("RequestSelection");
            if (request.at("session") != session->id || !request.at("request").is_number_unsigned())
                throw std::runtime_error("selection request");
            const auto &nearby = context->surroundingText();
            std::string selected;
            const auto currentCaps = context->capabilityFlags();
            if (nearby.isValid() && !currentCaps.test(CapabilityFlag::Sensitive)
                && !currentCaps.test(CapabilityFlag::Password) && !currentCaps.test(CapabilityFlag::Disable)) {
                selected = nearby.selectedText();
                if (std::count_if(selected.begin(), selected.end(), [](unsigned char byte) { return (byte & 0xc0) != 0x80; }) > 500
                    || qingjian::surrounding(selected, 0, 0).is_null())
                    selected.clear();
                session->selectionCursor = nearby.cursor();
                session->selectionAnchor = nearby.anchor();
            }
            session->selectionText = selected;
            if (async_) {
                queueEvent(context, {{"Selection", {{"request", request.at("request")}, {"text", selected}}}}, true, true);
                return true;
            }
            reason = "selection-exchange";
            if (!shared_->connection.send({{"LinuxEvent", {{"session", session->id}, {"event", {{"Selection", {
                {"request", request.at("request")}, {"text", selected}}}}}}}}, &response))
                throw std::runtime_error("selection exchange");
            reason = "event-response";
        }
        const auto &result = response.at("KeyResult");
        const auto &identity = result.at("identity");
        const auto outcome = result.at("outcome").get<std::string>();
        const auto &commit = result.at("commit");
        // 本次按键切了中英时的新模式；旧 Server 不带这个键。
        std::optional<bool> switched;
        if (result.contains("english") && result.at("english").is_boolean())
            switched = result.at("english").get<bool>();
        if (result.at("session") != session->id || (outcome != "Consumed" && outcome != "Passthrough")
            || (!commit.is_null() && !commit.is_string()) || identity.at("generation") != session->generation
            || identity.at("context") != contextIdentity(context) || !identity.at("revision").is_number_unsigned()
            || (!session->displayIdentity.is_null() && identity.at("revision").get<uint64_t>() <= session->displayIdentity.at("revision").get<uint64_t>()))
            throw std::runtime_error("response identity");
        consumed = outcome == "Consumed";
        reason = "event-display";
        session->displayIdentity = identity;
        // 上屏先于清空预编辑，避免 Chromium 原生 Wayland 重复上屏（#213）。
        // 上屏回调也可重入；只允许仍属于本帧的上下文继续重画。
        const auto revision = session->revision;
        auto current = [&] {
            return watched.get() && session->opened && session->generation == generation
                && session->lifecycle == lifecycle && session->revision == revision
                && session->displayIdentity == identity && context->hasFocus() == focused
                && context->capabilityFlags() == capabilities;
        };
        if (commit.is_string() && current()) {
            const auto &nearby = context->surroundingText();
            if (session->selectionText.empty() || (nearby.isValid()
                && nearby.selectedText() == session->selectionText
                && nearby.cursor() == session->selectionCursor && nearby.anchor() == session->selectionAnchor)) {
                session->selectionText.clear();
                context->commitString(commit.get<std::string>());
            }
        }
        if (current() && result.at("frame").at("candidates").at("items").empty()) session->selectionText.clear();
        if (display && current()) render(context, result.at("frame"));
#ifdef QINGJIAN_HAS_CUSTOM_IM_INFO
        // 中英切换提示：按键处理过程中弹出的 overlay 会被随后的面板刷新盖掉，挪到下一拍。
        // 也不能复用 current()：render 会 ++revision。
        if (switched && watched.get() && session->opened && session->displayIdentity == identity
            && context->hasFocus() == focused) {
            osdContext_ = context->watch();
            osdText_ = *switched ? "英" : "中";
            osdDefer_->setEnabled(true);
        }
#endif
        return outcome == "Consumed";
    } catch (const std::exception &) { disconnectAll(reason); return consumed; }
}
void QingjianEngine::reset(const InputMethodEntry &, InputContextEvent &event) {
    auto *context = event.inputContext();
    logLifecycle(context, "reset");
    const auto watched = context->watch();
    ++context->propertyFor(&sessions_)->lifecycle;
    if (context->propertyFor(&sessions_)->opened || async_) exchange(context, "Reset", false);
    if (!watched.get()) return;
    context->propertyFor(&sessions_)->clientPreedit = false;
    clear(context);
}
void QingjianEngine::deactivate(const InputMethodEntry &, InputContextEvent &event) {
    auto *context = event.inputContext();
    auto *session = context->propertyFor(&sessions_);
    const auto watched = context->watch();
    ++session->lifecycle;
    auto *switched = dynamic_cast<InputContextSwitchInputMethodEvent *>(&event);
    logLifecycle(context, event.type() == EventType::InputContextFocusOut ? "deactivate-focus-out"
        : switched && switched->reason() == InputMethodSwitchedReason::CapabilityChanged
            ? "deactivate-capability" : "deactivate-switch");
    // 转发框架提前发出的切换原因；能力此刻可能仍是旧值。
    if (session->opened || async_) {
        bool clientPreedit = session->clientPreedit;
        syncPrivacy(context);
        if (!watched.get()) return;
        if (session->opened || async_) exchange(context, {{"Deactivate", {
            {"focus_out", event.type() == EventType::InputContextFocusOut}, {"client_preedit", clientPreedit},
            {"capability_changed", switched && switched->reason() == InputMethodSwitchedReason::CapabilityChanged}}}}, false);
    }
    if (!watched.get()) return;
    session->focused = false;
    session->clientPreedit = false;
    clear(context);
}
void QingjianEngine::keyEvent(const InputMethodEntry &, KeyEvent &event) {
    auto *context = event.inputContext();
    if (!context) return;
    const auto caps = context->capabilityFlags();
    if (caps.test(CapabilityFlag::Password) || caps.test(CapabilityFlag::Disable)) return;
    if (!caps.test(CapabilityFlag::Sensitive)) {
        context->propertyFor(&sessions_)->focusIdentity.observe(event);
        qingjian::panel::traceKeyOrigin(event);
    }
    if (!async_) {
        if (shared_->connection.connected()) disconnectAll("async-start");
        ++shared_->generation;
        async_ = std::make_unique<qingjian::AsyncConnection>(instance_->eventLoop());
    }
    const auto rawKey = event.rawKey();
    const bool commandShortcut =
        rawKey.states().testAny(
            KeyStates{KeyState::Ctrl, KeyState::Alt, KeyState::Super, KeyState::Hyper})
        || rawKey.sym() == FcitxKey_Control_L || rawKey.sym() == FcitxKey_Control_R
        || rawKey.sym() == FcitxKey_Alt_L || rawKey.sym() == FcitxKey_Alt_R
        || rawKey.sym() == FcitxKey_Super_L || rawKey.sym() == FcitxKey_Super_R
        || rawKey.sym() == FcitxKey_Hyper_L || rawKey.sym() == FcitxKey_Hyper_R
        || rawKey.sym() == FcitxKey_Meta_L || rawKey.sym() == FcitxKey_Meta_R;
    // 仅对明确声明支持异步保序回送的 D-Bus 客户端（GTK3 / Qt5 / Qt6）的普通输入键走异步队列 + forwardKey；
    // 1. GNOME Wayland（ibus）、KDE/Sway Wayland（wayland / wayland_v2，#1254）、GTK4（无该标志的 dbus）
    //    与 XIM 等前端的异步 forwardKey 会丢键或丢修饰键；
    // 2. Ctrl/Alt/Super/Hyper 快捷键在 GTK3（如 Debian 13 fcitx5-frontend-gtk3 5.1.3）经 D-Bus ForwardKey
    //    回送时不带原事件时间戳，会导致剪贴板等依赖事件时间戳的快捷键（Ctrl+A / Ctrl+C）失效。
    // 以上路径统一在原请求内经 nativeKey 同步返回消费结果（仍复用同一 FIFO 队列保序）。
    const bool canAsyncForward =
        context->frontendName() == "dbus" && caps.test(CapabilityFlag::KeyEventOrderFix)
        && !commandShortcut;
    if (!canAsyncForward) {
        if (nativeKey(context, rawKey, event.isRelease(), event.time())) event.filterAndAccept();
    } else {
        queueKey(context, rawKey, event.isRelease(), event.time());
        event.filterAndAccept();
    }
}
bool QingjianEngine::process(InputContext *context, const Key &key, bool release) {
    const auto watched = context->watch();
    const auto caps = context->capabilityFlags();
    if (caps.test(CapabilityFlag::Password) || caps.test(CapabilityFlag::Disable)) {
        if (context->propertyFor(&sessions_)->opened) syncPrivacy(context);
        return false;
    }
    if (async_) { queueKey(context, key, release, 0); return true; }
    if (!connect(context) || !watched.get() || !syncPrivacy(context) || !watched.get()) return false;
    nlohmann::json nearby = nullptr;
    if (!release && !context->capabilityFlags().test(CapabilityFlag::Sensitive)) {
        const auto &text = context->surroundingText();
        if (text.isValid()) nearby = qingjian::surrounding(text.text(), text.cursor(), text.anchor());
    }
    return exchange(context, {{"Key", {{"event", qingjian::mapKey(key)}, {"release", release},
        {"surrounding", nearby}, {"selection_supported", true}}}});
}
void QingjianEngine::render(InputContext *context, const nlohmann::json &frame) {
    auto *session = context->propertyFor(&sessions_);
    const auto identity = session->displayIdentity;
    const auto revision = ++session->revision;
    const Text preedit = pinyinLine(frame.at("preedit"), frame.at("cursor").get<size_t>());
    // 面板的拼音行与应用输入框里的不同时，Server 另给一份 [分段, 光标]
    Text panelPreedit = preedit;
    if (auto window = frame.find("window_preedit"); window != frame.end() && window->is_array())
        panelPreedit = pinyinLine(window->at(0), window->at(1).get<size_t>());
    const auto &items = frame.at("candidates").at("items");
    if (!items.is_array() || items.size() > 10) throw std::runtime_error("candidate count");
    auto watched = context->watch();
    const auto lifecycle = session->lifecycle;
    auto current = [&] {
        return watched.get() && session->opened && session->lifecycle == lifecycle
            && session->revision == revision && session->displayIdentity == identity;
    };
    auto list = std::make_unique<qingjian::List>(frame.at("page").get<int>(), frame.at("page_count").get<int>(), [this, alive = alive_, watched, revision, identity](bool next) {
        auto *ic = watched.get();
        if (*alive && ic && ic->hasFocus() && ic->propertyFor(&sessions_)->revision == revision)
            exchange(ic, {{"Page", {{"identity", identity}, {"next", next}}}});
    });
    // Server 每页最多 10 个（[general] page_size），第 10 个由数字键 0 选，角标写 0
    list->setPageSize(10);
    list->setLabels({"1", "2", "3", "4", "5", "6", "7", "8", "9", "0"});
    list->setLayoutHint(frame.value("layout", "horizontal") == "vertical" ? CandidateLayoutHint::Vertical : CandidateLayoutHint::Horizontal);
    const bool showCode = frame.value("aux_code_show", false);
    nlohmann::json senses = nlohmann::json::array();
    size_t index = 0;
    for (const auto &item : items) {
        std::string annotation;
        const auto text = item.value("display", item.at("text").get<std::string>());
        const auto &translation = item.at("translation");
        if (!text.empty() && translation.is_object() && !translation.at("senses").empty()) {
            const auto &sense = translation.at("senses").front();
            annotation = sense.value("annotation", sense.at("text").get<std::string>());
            if (!annotation.empty()) senses.push_back({index, 0});
            if (sense.value("fresh", false)) annotation += " · 生";
        }
        if (showCode) {
            if (auto code = item.find("aux_code"); code != item.end() && code->is_string()) {
                const auto &text_code = code->get_ref<const std::string &>();
                if (!text_code.empty()) {
                    annotation = annotation.empty()
                        ? "[" + text_code + "]"
                        : "[" + text_code + "] · " + annotation;
                }
            }
        }
        if (auto comment = item.find("comment"); comment != item.end() && comment->is_string()) {
            const auto &text_comment = comment->get_ref<const std::string &>();
            if (!text_comment.empty()) {
                if (!annotation.empty()) annotation += " · ";
                annotation += text_comment;
            }
        }
        // `kind` 可能是对象（自定义短语是 `{"Custom": n}`），`value()` 遇到类型不符会抛异常，只认字符串
        if (auto kind = item.find("kind"); kind != item.end() && kind->is_string() && *kind == "Cloud") annotation = "☁ " + annotation;
        list->append(std::make_unique<qingjian::Word>(text, annotation, [this, alive = alive_, watched, index, revision, identity](InputContext *ic) {
            if (*alive && ic && ic == watched.get() && ic->hasFocus() && ic->propertyFor(&sessions_)->revision == revision)
                exchange(ic, {{"Candidate", {{"identity", identity}, {"index", index}}}});
        }));
        ++index;
    }
    auto highlight = frame.at("highlight").get<size_t>();
    if (highlight < items.size()) list->setGlobalCursorIndex(static_cast<int>(highlight));
    std::string aux;
    if (auto sentence = frame.find("sentence"); sentence != frame.end() && sentence->is_string())
        aux = "☁ " + sentence->get<std::string>() + " · Tab";
    if (frame.at("notice").is_string()) {
        if (!aux.empty()) aux += " · ";
        aux += frame.at("notice").get<std::string>();
    }
    const auto capabilities = context->capabilityFlags();
    const bool inlinePreedit = capabilities.test(CapabilityFlag::Preedit) && session->preeditMode != "window";
    const bool windowPreedit = session->preeditMode != "inline" || !inlinePreedit;
    const bool renderable = frame.value("renderer", "system") == "qingjian" &&
        !capabilities.testAny(CapabilityFlag::PasswordOrSensitive) &&
        !capabilities.test(CapabilityFlag::Disable) &&
        !instance_->userInterfaceManager().isVirtualKeyboardVisible() &&
        (!items.empty() || (windowPreedit && !panelPreedit.empty()) || !aux.empty());
    auto &panel = context->inputPanel();
    clearPanel(panel);
    if (renderable) {
        session->panel.configure(qingjian::panel::RendererMode::Qingjian, &instance_->eventLoop());
        if (session->panel.eligible(context) && !session->panel.canUpdate(context)) {
            // 自绘回调会拦截之后的面板更新，先让默认面板收到空帧并撤窗。
            session->panel.hide(context);
            const auto auxUp = panel.auxUp();
            panel.setAuxUp(Text());
            context->updateUserInterface(UserInterfaceComponent::InputPanel, true);
            if (!current()) return;
            if (panel.auxUp().empty()) panel.setAuxUp(auxUp);
        }
    }
    if (inlinePreedit) panel.setClientPreedit(preedit);
    if (windowPreedit) panel.setPreedit(panelPreedit);
    session->clientPreedit = inlinePreedit && !preedit.empty();
    if (!items.empty()) panel.setCandidateList(std::move(list));
    if (!aux.empty()) panel.setAuxDown(Text(aux));
    bool custom = false;
    if (renderable) {
        session->lastFrame = frame;
        auto displayFrame = frame;
        if (!windowPreedit) {
            displayFrame["preedit"] = nlohmann::json::array();
            displayFrame["window_preedit"] = nullptr;
        }
        const qingjian::panel::FrameIdentity frameIdentity{
            identity.at("generation").get<uint64_t>(),
            identity.at("context").get<std::string>(),
            identity.at("revision").get<uint64_t>(),
        };
        auto acknowledge = [this, watched, revision, identity](const nlohmann::json &shown) {
            auto *currentContext = watched.get();
            if (!currentContext || !currentContext->hasFocus()) return;
            auto *currentSession = currentContext->propertyFor(&sessions_);
            if (!currentSession->opened || currentSession->revision != revision ||
                currentSession->displayIdentity != identity ||
                currentContext->capabilityFlags().testAny(CapabilityFlag::PasswordOrSensitive) ||
                currentContext->capabilityFlags().test(CapabilityFlag::Disable)) return;
            if (!notice(currentContext, {{"DisplayAcknowledged", {
                {"session", currentSession->id}, {"identity", identity}, {"senses", shown}}}}))
                disconnectAll("display-acknowledgment");
        };
        auto fallback = [this, watched, revision, acknowledge, senses] {
            auto *currentContext = watched.get();
            if (!currentContext || !currentContext->hasFocus()) return;
            auto *currentSession = currentContext->propertyFor(&sessions_);
            if (!currentSession->opened || currentSession->revision != revision) return;
            currentContext->updateUserInterface(UserInterfaceComponent::InputPanel);
            if (watched.get() && !instance_->userInterfaceManager().isVirtualKeyboardVisible())
                acknowledge(currentContext->inputPanel().candidateList() ? senses : nlohmann::json::array());
        };
        custom = session->panel.renderFrame(
                context, displayFrame, frameIdentity,
                [this, watched, revision] {
                    auto *currentContext = watched.get();
                    if (!currentContext || !currentContext->hasFocus()) return false;
                    auto *currentSession = currentContext->propertyFor(&sessions_);
                    const auto capabilities = currentContext->capabilityFlags();
                    return currentSession->opened && currentSession->revision == revision &&
                        !capabilities.testAny(CapabilityFlag::PasswordOrSensitive) &&
                        !capabilities.test(CapabilityFlag::Disable) &&
                        !instance_->userInterfaceManager().isVirtualKeyboardVisible();
                },
                [this, watched, revision, identity](int action) {
                    auto *currentContext = watched.get();
                    if (!currentContext || !currentContext->hasFocus()) return;
                    auto *currentSession = currentContext->propertyFor(&sessions_);
                    if (!currentSession->opened || currentSession->revision != revision ||
                        currentSession->displayIdentity != identity) return;
                    if (action == -1 || action == -2) {
                        exchange(currentContext, {{"Page", {{"identity", identity}, {"next", action == -2}}}});
                    } else if (action >= 0) {
                        exchange(currentContext, {{"Candidate", {{"identity", identity}, {"index", action}}}});
                    }
                },
                acknowledge, fallback, std::chrono::steady_clock::now(),
                appearance_ && appearance_->dark(), appearance_ ? appearance_->textScale() : 1.0,
                appearance_ && appearance_->textScaleKnown(), session->focusIdentity,
                [this, watched, revision] {
                    auto *currentContext = watched.get();
                    if (!currentContext || !currentContext->hasFocus()) return;
                    auto *currentSession = currentContext->propertyFor(&sessions_);
                    if (currentSession->opened && currentSession->revision == revision &&
                        !currentSession->lastFrame.is_null())
                        redrawPanel(currentContext);
                });
    } else {
        session->lastFrame = nullptr;
        session->panel.hide(context);
    }
    context->updatePreedit();
    if (!current()) return;
    context->updateUserInterface(UserInterfaceComponent::InputPanel);
    if (!current()) return;
    instance_->userInterfaceManager().flush();
    if (!current()) return;
    if (!session->opened || session->revision != revision || session->displayIdentity != identity || !context->hasFocus()
        || context->inputPanel().candidateList() == nullptr || instance_->userInterfaceManager().isVirtualKeyboardVisible())
        senses = nlohmann::json::array();
    if (!custom && !notice(context, {{"DisplayAcknowledged", {{"session", session->id}, {"identity", identity}, {"senses", senses}}}}))
        throw std::runtime_error("display acknowledgment");
    watch(context, !preedit.empty() || frame.value("translation_pending", false));
}
void QingjianEngine::redrawPanel(InputContext *context) {
    try {
        const auto frame = context->propertyFor(&sessions_)->lastFrame;
        if (!frame.is_null()) render(context, frame);
    } catch (const std::exception &) {
        disconnectAll("panel-redraw");
    }
}
void QingjianEngine::watch(InputContext *context, bool composing) {
    if (!composing) {
        if (polled_.get() == context) stopPolling();
        return;
    }
    polled_ = context->watch();
    if (!poller_) {
        poller_ = instance_->eventLoop().addTimeEvent(CLOCK_MONOTONIC, now(CLOCK_MONOTONIC) + POLL_INTERVAL_US, POLL_ACCURACY_US,
            [this](EventSourceTime *source, uint64_t) {
                poll();
                // 还在组句就续下一拍；停了就留着禁用，下次组句再启。
                if (polled_.isValid()) { source->setNextInterval(POLL_INTERVAL_US); source->setOneShot(); }
                else source->setEnabled(false);
                return true;
            });
        return;
    }
    poller_->setNextInterval(POLL_INTERVAL_US);
    poller_->setOneShot();
}
void QingjianEngine::stopPolling() {
    polled_.unwatch();
    if (poller_) poller_->setEnabled(false);
}
void QingjianEngine::poll(const nlohmann::json *received) {
    auto *context = polled_.get();
    if (!context || shared_->clearing || !context->hasFocus() || !context->propertyFor(&sessions_)->opened) { stopPolling(); return; }
    auto *session = context->propertyFor(&sessions_);
    if (async_ && !received) {
        if (busy_ || !pending_.empty()) return;
        qingjian::PendingEvent job{context->watch(), session->lifecycle, shared_->generation,
            nullptr, std::nullopt, false, 0, context->hasFocus()};
        job.poll = true;
        enqueue(std::move(job));
        return;
    }
    const char *reason = "poll-exchange";
    try {
        nlohmann::json response;
        if (received) response = *received;
        else if (!shared_->connection.send({{"Poll", {{"session", session->id}}}}, &response)) throw std::runtime_error("poll exchange");
        reason = "poll-response";
        const auto &update = response.at("Update");
        const auto &identity = update.at("identity");
        if (update.at("session") != session->id || identity.at("generation") != session->generation
            || identity.at("context") != contextIdentity(context) || !identity.at("revision").is_number_unsigned())
            throw std::runtime_error("poll identity");
        const auto revision = identity.at("revision").get<uint64_t>();
        const uint64_t shown = session->displayIdentity.is_null() ? 0 : session->displayIdentity.at("revision").get<uint64_t>();
        if (revision < shown) throw std::runtime_error("poll identity");
        // 版本号没动：帧内容没变，不重画也不重复回报。
        if (revision == shown) return;
        session->displayIdentity = identity;
        if (update.at("frame").at("candidates").at("items").empty()) session->selectionText.clear();
        reason = "poll-display";
        render(context, update.at("frame"));
    } catch (const std::exception &) { disconnectAll(reason); }
}
}
