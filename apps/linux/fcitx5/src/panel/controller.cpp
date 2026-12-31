//! 展示失败只切回默认 UI，不重发按键或 Commit。
#include "controller.h"
#include "backend/probe.h"
#include "backend/selector.h"
#include "backend/scale.h"
#include "interaction/action.h"
#include "update_guard.h"
#include "status.h"
#include "gnome/diagnostics.h"
#if defined(QJ_GNOME_BACKEND)
#include "gnome/panel.h"
#endif
#if defined(QJ_WAYLAND_BACKEND)
#include "backend/wayland/bridge.h"
#endif
#include <fcitx/inputcontext.h>
#include <fcitx/inputpanel.h>
#include <fcitx-utils/log.h>
#include <chrono>
#include <algorithm>
#include <cmath>
#include <cstring>
#include <future>
#include <cstdlib>
#include <exception>
#if defined(QJ_RENDER_FFI)
#include "qingjian_render.h"
#endif
namespace qingjian::panel {
namespace {
#if defined(QJ_RENDER_FFI)
// 字体扫描在插件构造时启动；首帧未完成时直接保留 Fcitx。
std::shared_ptr<QjRenderer> renderer() {
    static auto pending = std::async(std::launch::async, [] {
        return std::shared_ptr<QjRenderer>(qj_renderer_create(QJ_RENDER_ABI_VERSION), qj_renderer_destroy);
    });
    static std::shared_ptr<QjRenderer> ready;
    if (!ready && pending.valid() && pending.wait_for(std::chrono::seconds(0)) == std::future_status::ready)
        ready = pending.get();
    return ready;
}
#endif
}
void prepareRenderer() try {
#if defined(QJ_RENDER_FFI)
    (void)renderer();
#endif
} catch (const std::exception &) {
    FCITX_WARN() << "font loading did not start, keeping the Fcitx panel";
}
bool x11Display(const std::string &display) {
    return displayKind(display) == DisplayKind::X11;
}
namespace {
/// KDE 的 XWayland root 坐标就是逻辑坐标，不需要 GNOME 扩展的 root→Shell 换算；
/// 即使自绘 Wayland 连接短暂断开，WorkBuddy 等 XWayland 应用也应继续用 XCB 承载。
bool kdeSession() {
    const char *desktop = std::getenv("XDG_CURRENT_DESKTOP");
    if (desktop && (std::strstr(desktop, "KDE") || std::strstr(desktop, "Plasma"))) return true;
    const char *full = std::getenv("KDE_FULL_SESSION");
    return full && std::strcmp(full, "true") == 0;
}
}
Controller::Controller(std::unique_ptr<Backend> backend)
    : backend_(std::move(backend)), injected_(bool(backend_)) {}
Controller::~Controller() {
    geometryTimer_.reset();
    health_.reset();
    io_.reset();
    if (backend_) backend_->hide();
    releaseResult();
    if (clearTextCache_) clearTextCache_();
}
void Controller::configure(RendererMode mode, fcitx::EventLoop *loop, SizeOptions size) {
    mode_ = mode;
    loop_ = loop;
    size_ = size;
#if defined(QJ_GNOME_BACKEND)
    if (loop_ && mode_ != RendererMode::Fcitx && !gnomePanel_) gnomePanel_ = std::make_unique<GnomePanel>(*loop_);
#endif
}
bool Controller::eligible(fcitx::InputContext *context) const {
    return rejection(context) == nullptr;
}
bool Controller::canUpdate(fcitx::InputContext *context) const {
#if defined(QJ_GNOME_BACKEND)
    if (gnomePanel_ && gnomePanel_->owns() && GnomePanel::eligible(context)) return eligible(context);
#endif
    return active_ && backend_ && !backendFailed_ && context && display_ == context->display() &&
        (x11Display(display_) || backend_->wayland()) && eligible(context);
}
bool Controller::waylandEligible() const {
#if defined(QJ_WAYLAND_BACKEND)
    // 注入承载没有真实合成器：wayland 承载或 XWayland 承载都代表 KDE layer-shell 可用的场景。
    if (injected_) return backend_ && (backend_->wayland() || backend_->xwayland());
    // 只有 KDE 的 layer-shell + Plasma 窗口管理都可用时才启用自绘承载；其他 Wayland 桌面保留框架面板。
    return waylandProbeReady() && WaylandBridge::shared()->windows().available();
#else
    return false;
#endif
}
bool Controller::waylandPanelAvailable() const {
#if defined(QJ_WAYLAND_BACKEND)
    // 注入测试不碰真实合成器；没有 cursorRect 的上下文只能交给 input-panel 协议。
    if (injected_) return false;
    return waylandProbeReady() && WaylandBridge::shared()->inputPanel() != nullptr;
#else
    return false;
#endif
}
const char *Controller::backendName() const {
    return backend_ && backend_->wayland() ? "wayland" : "xcb";
}
const char *Controller::rejection(fcitx::InputContext *context) const {
    if (mode_ == RendererMode::Fcitx) return "system renderer configured";
    if (!context || !context->hasFocus()) return "input context not focused";
    if (context->capabilityFlags().testAny(fcitx::CapabilityFlag::PasswordOrSensitive) ||
        context->capabilityFlags().test(fcitx::CapabilityFlag::Disable) ||
        context->capabilityFlags() == fcitx::CapabilityFlags()) return "private or unknown capability";
#if defined(QJ_RENDER_FFI)
    // layer-shell 承载优先于 GNOME 扩展：GNOME 不提供 layer-shell，探针自然落空。
    if (mode_ == RendererMode::Qingjian && displayKind(context->display()) == DisplayKind::Wayland && waylandEligible()) {
        if (!loop_) return "no event loop";
        // text-input-v3 的 Wayland 上下文没有 cursorRect，只能靠 input-panel overlay 贴光标；
        // RelativeRect 的 DBus 上下文缺光标时不能落回左下角，同样交回框架面板。
        const bool relative = context->capabilityFlags().test(fcitx::CapabilityFlag::RelativeRect);
        if (context->cursorRect() == fcitx::Rect() && (relative || !waylandPanelAvailable()))
            return "no wayland cursor position";
        return nullptr;
    }
    #if defined(QJ_GNOME_BACKEND)
    if (mode_ == RendererMode::Qingjian && loop_ && GnomePanel::eligible(context)) return nullptr;
    if (mode_ == RendererMode::Qingjian && !x11Display(context->display())) return "unsupported_frontend";
    #endif
    const auto probe = probeBackend(context->display());
    const bool injectedMatch = injected_ && backend_ &&
        (probe.display == DisplayKind::X11 || (probe.display == DisplayKind::Wayland && backend_->wayland()));
    if (!probe.available && !injectedMatch) return probe.reason;
    if (mode_ == RendererMode::Auto && !probe.validated) return "backend not validated for auto mode";
    if (!loop_) return "no event loop";
    if (probe.display == DisplayKind::X11 && context->cursorRect() == fcitx::Rect()) return "no X11 cursor position";
    return nullptr;
#else
    return "self-drawn panel not built";
#endif
}
void Controller::releaseResult() {
#if defined(QJ_RENDER_FFI)
    qj_result_destroy(static_cast<QjResult *>(result_));
#endif
    result_ = nullptr;
}
bool Controller::renderFrame(fcitx::InputContext *context, const nlohmann::json &frame,
                             FrameIdentity identity, std::function<bool()> valid,
                             std::function<void(int)> actionCallback,
                             std::function<void(const nlohmann::json &)> acknowledge,
                             std::function<void()> fallback, std::chrono::steady_clock::time_point ready,
                             bool systemDark, double systemTextScale, bool textScaleKnown,
                             [[maybe_unused]] const FocusIdentity &focusIdentity,
                             [[maybe_unused]] std::function<void()> recover) try {
    traceContext(context, "render");
    const bool updating = canUpdate(context);
    recordStatus({{"frontend", context ? context->frontendName() : "unknown"}, {"backend", "fcitx"},
        {"ui_scale", size_.uiScale}, {"ui_source", "linux_ui.ui_scale_percent"}, {"system_text_scale", systemTextScale},
        {"system_text_source", textScaleKnown ? "portal" : "default-unavailable"},
        {"text_scale", size_.textScale(systemTextScale)},
        {"text_source", !size_.followSystemTextScale ? "user-disabled" : textScaleKnown ? "portal" : "default-unavailable"},
        {"raster_scale", nullptr}, {"raster_source", nullptr}, {"pixel_size", nullptr}, {"logical_size", nullptr},
        {"context_scale", context ? context->scaleFactor() : 0.0}, {"state", "Preparing"}, {"painted", false}});
#if defined(QJ_GNOME_BACKEND)
    // GNOME 保留当前纹理与命中对象直到新 Painted；不能经过 XCB 的结果清理。
    // layer-shell 可用时优先自绘承载，GNOME 扩展只服务不提供 layer-shell 的合成器。
    if (mode_ == RendererMode::Qingjian && loop_ && !waylandEligible() && GnomePanel::eligible(context) && !rejection(context)) {
        auto engine = renderer();
        if (!engine) return unavailable("renderer_unavailable");
        clearTextCache_ = [weak = std::weak_ptr<QjRenderer>(engine)] {
            if (auto current = weak.lock()) qj_renderer_clear_text_cache(current.get());
        };
        if (!gnomePanel_) gnomePanel_ = std::make_unique<GnomePanel>(*loop_);
        auto watched = context->watch();
        const auto result = gnomePanel_->render({watched, engine, frame, identity, focusIdentity,
            size_, systemTextScale, systemDark, std::move(valid), std::move(actionCallback),
            std::move(acknowledge), [this, watched, fallback = std::move(fallback)] {
                active_ = false;
                if (watched.get() && fallback) fallback();
            }, std::move(recover), textScaleKnown});
        active_ = gnomePanel_->owns();
        return result != Submission::Failed;
    }
#endif
    discardFrame(context, !updating);
    UpdateGuard cleanup([this, context] { hide(context); });
    ready_ = ready;
#if defined(QJ_RENDER_FFI)
    if (const auto *reason = rejection(context)) return unavailable(reason);
    if (!valid || !valid()) return unavailable("stale frame");
    auto engine = renderer();
    if (!engine) return unavailable("fonts not ready");
    clearTextCache_ = [weak = std::weak_ptr<QjRenderer>(engine)] {
        if (auto current = weak.lock()) qj_renderer_clear_text_cache(current.get());
    };
    if ((!display_.empty() && display_ != context->display()) || (backendFailed_ && !injected_) ||
        (backend_ && backend_->stale())) {
        health_.reset();
        io_.reset();
        backend_.reset();
    }
    backendFailed_ = false;
    display_ = context->display();
    const char *backendReason = "no window backend";
    if (!backend_) backend_ = openBackend(display_, &backendReason);
    if (!backend_) return unavailable(backendReason);
    auto scale = context->scaleFactor();
    const char *rasterSource = "x11-context";
#if defined(QJ_WAYLAND_BACKEND)
    if (backend_->wayland()) {
        backend_->setCursorContext(context->capabilityFlags().test(fcitx::CapabilityFlag::RelativeRect),
                                   context->scaleFactor());
        const auto resolved = backend_->rasterScale(context->cursorRect());
        if (!resolved) return unavailable("scale_unresolved");
        scale = *resolved;
        rasterSource = "wayland-output-geometry";
    }
#endif
#if defined(QJ_GNOME_BACKEND)
    // KDE 的 layer-shell 承载已经接管 XWayland 的候选窗；GNOME 扩展的 root→Shell 几何只服务 GNOME。
    if (backend_->xwayland() && !waylandEligible() && !kdeSession()) {
        const auto bridge = GnomeBridge::shared(*loop_);
        const auto resolved = xwaylandRaster(backend_->monitors(), bridge->monitors());
        if (!resolved) return unavailable("scale_unresolved");
        scale = *resolved;
        shellMonitors_ = bridge->monitors();
        rasterSource = "xwayland-root-to-shell-geometry";
    }
#endif
    if (!std::isfinite(scale) || scale < 0.5 || scale > 4.0) return unavailable("scale out of range");
    const auto bounds = backend_->bounds(context->cursorRect());
    if (bounds.width() <= 0 || bounds.height() <= 0) return unavailable("no usable work area");
    const auto body = frame.dump();
    const auto textScale = size_.textScale(systemTextScale);
    // render-ffi 的上限按物理像素；bounds 是逻辑尺寸，乘回栅格倍率再截到 1600×900。
    const int maxWidth = std::max(1, std::min(1600, static_cast<int>(std::floor(bounds.width() * scale))));
    const int maxHeight = std::max(1, std::min(900, static_cast<int>(std::floor(bounds.height() * scale))));
    result_ = qj_renderer_render_sized(engine.get(), QJ_RENDER_ABI_VERSION, QJ_RENDER_SIZE_ABI_VERSION,
        reinterpret_cast<const uint8_t *>(body.data()), body.size(), scale,
        size_.uiScale, textScale,
        maxWidth, maxHeight,
        systemDark);
    if (!result_) return unavailable("rendering failed");
    QjImageInfo image{};
    if (!qj_result_image(static_cast<QjResult *>(result_), &image) ||
        (image.width == 1 && image.height == 1)) {
        releaseResult();
        recordStatus({{"backend", backendName()}, {"state", "Idle"}, {"painted", false}});
        return false;
    }
    const auto diagnosticValue = nlohmann::json({{"backend", backendName()}, {"state", "Preparing"}, {"frontend", context->frontendName()},
        {"coordinates", backend_->wayland() ? "wayland-global-logical" : "x11-root-pixels"}, {"context_scale", context->scaleFactor()},
        {"raster_scale", scale}, {"raster_source", rasterSource},
        {"output_scale", nullptr}, {"xft_dpi", nullptr}, {"ui_scale", size_.uiScale},
        {"system_text_scale", systemTextScale}, {"text_scale", textScale},
        {"text_source", !size_.followSystemTextScale ? "user-disabled" : textScaleKnown ? "portal" : "default-unavailable"},
        {"pixel_size", {image.width, image.height}},
        {"logical_size", {image.width / scale, image.height / scale}}});
    recordStatus(diagnosticValue);
    const auto diagnostic = diagnosticValue.dump();
    if (sizeDiagnostic_ != diagnostic) {
        sizeDiagnostic_ = diagnostic;
        if (std::getenv("QINGJIAN_UI_DIAGNOSTICS")) FCITX_INFO() << "panel size: " << diagnostic;
    }
    identity_ = std::move(identity);
    valid_ = std::move(valid);
    action_ = std::move(actionCallback);
    acknowledge_ = std::move(acknowledge);
    fallback_ = std::move(fallback);
    recover_ = std::move(recover);
    previous_ = frame.value("page", 0U) > 0;
    next_ = frame.value("page", 0U) + 1 < frame.value("page_count", 1U);
    const auto submission = submission_;
    const auto watchedContext = context->watch();
    io_ = loop_->addIOEvent(backend_->fd(), fcitx::IOEventFlags(fcitx::IOEventFlag::In) | fcitx::IOEventFlag::Err | fcitx::IOEventFlag::Hup,
        [this, watchedContext, submission](fcitx::EventSourceIO *, int, fcitx::IOEventFlags flags) {
            auto *current = watchedContext.get();
            return !current || pollEvents(current, submission, flags);
        });
    if (!io_) { hide(context); return unavailable("cannot watch window events"); }
    health_ = loop_->addTimeEvent(CLOCK_MONOTONIC, fcitx::now(CLOCK_MONOTONIC) + 250000, 0,
        [this, watchedContext, submission](fcitx::EventSourceTime *timer, uint64_t now) {
            auto *current = watchedContext.get();
            return !current || checkHealth(current, submission, timer, now);
        });
    if (!health_) { hide(context); return unavailable("cannot start the health check"); }
    registerCallback(context);
    cleanup.accepted();
    return true;
#else
    (void)frame; (void)identity; (void)valid; (void)actionCallback;
    (void)acknowledge; (void)fallback; (void)systemDark; (void)systemTextScale; (void)textScaleKnown;
    return unavailable("self-drawn panel not built");
#endif
} catch (const std::exception &) {
    hide(context);
    return unavailable("renderer initialization failed");
}
// 事件源可在点击回调中同步销毁。先把闭包参数复制进普通调用栈，
// 此后不再读取旧闭包；承载由局部 shared_ptr 持有到 poll 返回。
bool Controller::pollEvents(fcitx::InputContext *context, uint64_t submission, fcitx::IOEventFlags flags) try {
    auto backend = backend_;
    if (submission != submission_) return true;
    const bool failed = flags.test(fcitx::IOEventFlag::Err) || flags.test(fcitx::IOEventFlag::Hup) ||
        !backend->poll([this, submission](int x, int y, unsigned b) {
            return submission == submission_ && click(x, y, b);
        });
    if (submission == submission_) {
        if (failed) fail(context);
        else if (geometryChanged()) redrawGeometry(context);
    }
    return true;
} catch (const std::exception &) {
    if (submission == submission_) fail(context);
    return true;
}
bool Controller::checkHealth(fcitx::InputContext *context, uint64_t submission, fcitx::EventSourceTime *timer, uint64_t now) try {
    auto backend = backend_;
    if (submission != submission_) return true;
    if (!backend || !backend->healthy()) { fail(context); return true; }
    // 同步查询可能把 X 事件读进内部队列，fd 未必再次可读。
    const bool ok = backend->poll([this, submission](int x, int y, unsigned b) {
        return submission == submission_ && click(x, y, b);
    });
    if (submission != submission_) return true;
    if (!ok) { fail(context); return true; }
    if (geometryChanged()) { redrawGeometry(context); return true; }
    timer->setTime(now + 250000);
    timer->setEnabled(true);
    return true;
} catch (const std::exception &) {
    if (submission == submission_) fail(context);
    return true;
}
bool Controller::geometryChanged() {
    if (!backend_) return false;
    if (backend_->takeGeometryChanged()) return true;
#if defined(QJ_GNOME_BACKEND)
    if (backend_->xwayland() && loop_ && !waylandEligible() && !kdeSession()) {
        const auto bridge = GnomeBridge::shared(*loop_);
        return !bridge->ready() || bridge->monitors() != shellMonitors_;
    }
#endif
    return false;
}
void Controller::redrawGeometry(fcitx::InputContext *context) {
    auto valid = valid_;
    auto recover = recover_;
    auto fallback = fallback_;
    const auto watched = context->watch();
    // 先提升本地 submission 并销毁命中，旧事件不能点击重新排版后的页面。
    hide(context);
    if (!valid || !valid()) return;
    if (!recover) { if (fallback) fallback(); return; }
    recordStatus({{"backend", backendName()}, {"state", "Preparing"}, {"painted", false}});
    const auto submission = submission_;
    const auto deadline = fcitx::now(CLOCK_MONOTONIC) + 250000;
    geometryTimer_ = loop_->addTimeEvent(CLOCK_MONOTONIC, fcitx::now(CLOCK_MONOTONIC), 0,
        [this, watched, submission, deadline, valid, recover, fallback](auto *timer, uint64_t now) {
            if (submission != submission_ || !watched.get() || !valid()) return false;
            bool ready = true;
#if defined(QJ_WAYLAND_BACKEND)
            if (backend_->wayland()) {
                auto *current = watched.get();
                ready = current && backend_->rasterScale(current->cursorRect()).has_value();
            }
#endif
#if defined(QJ_GNOME_BACKEND)
            if (backend_->xwayland() && !waylandEligible() && !kdeSession()) {
                const auto bridge = GnomeBridge::shared(*loop_);
                ready = bridge->ready() && xwaylandRaster(backend_->monitors(), bridge->monitors()).has_value();
            }
#endif
            if (ready) { auto callback = recover; callback(); return false; }
            if (now >= deadline) {
                unavailable("scale_unresolved");
                auto callback = fallback;
                if (callback) callback();
                return false;
            }
            timer->setTime(now + 10000); timer->setEnabled(true);
            return true;
        });
}
bool Controller::unavailable(const char *reason) {
    recordStatus({{"backend", "fcitx"}, {"state", "Fallback"}, {"reason", reason}});
    if (mode_ != RendererMode::Fcitx && failure_ != reason) {
        failure_ = reason;
        FCITX_INFO() << "keeping the Fcitx panel: " << reason;
    }
    return false;
}
void Controller::registerCallback(fcitx::InputContext *context) {
    if (context && result_) context->inputPanel().setCustomInputPanelCallback(
        [this](fcitx::InputContext *ic) { refresh(ic); });
}
void Controller::fail(fcitx::InputContext *context) {
    backendFailed_ = true;
    auto fallback = fallback_;
    hide(context);
    unavailable("window submission failed");
    if (fallback) fallback();
}
void Controller::refresh(fcitx::InputContext *context) try {
#if defined(QJ_RENDER_FFI)
    if (!result_) return;
    if (!valid_ || !valid_()) { hide(context); return; }
    if (!eligible(context) || display_ != context->display()) { fail(context); return; }
#if defined(QJ_WAYLAND_BACKEND)
    if (backend_->wayland())
        backend_->setCursorContext(context->capabilityFlags().test(fcitx::CapabilityFlag::RelativeRect),
                                   context->scaleFactor());
#endif
    QjImageInfo image{};
    auto *result = static_cast<QjResult *>(result_);
    const auto upload = std::chrono::steady_clock::now();
    if (!qj_result_image(result, &image) || !backend_->present(image.pixels,
            image.width, image.height, image.stride,
            fcitx::Rect().setPosition(image.content_x, image.content_y).setSize(image.content_width, image.content_height),
            context->cursorRect())) {
        fail(context);
        return;
    }
    active_ = true;
    recordStatus({{"backend", backendName()}, {"state", "Visible"}, {"painted", false}, {"reason", nullptr}});
    failure_.clear();
    if (std::getenv("QINGJIAN_UI_TIMINGS")) {
        const auto done = std::chrono::steady_clock::now();
        const auto timing = backend_->timing();
        FCITX_INFO() << "panel timing ns: total=" << std::chrono::duration_cast<std::chrono::nanoseconds>(done - ready_).count()
                     << " layout=" << image.layout_ns << " raster=" << image.raster_ns
                     << " backend=" << std::chrono::duration_cast<std::chrono::nanoseconds>(done - upload).count()
                     << " probe=" << timing.probeNs << " convert=" << timing.convertNs << " upload=" << timing.uploadNs
                     << " commit=" << timing.commitNs << " upload_bytes=" << timing.uploadBytes;
    }
    auto senses = nlohmann::json::array();
    uint32_t row = 0, sense = 0;
    // 协议最多接收 128 个义项；超长列表保守少记，不能断开输入连接。
    for (uint32_t i = 0; i < 128 && qj_result_exposure(result, i, &row, &sense); ++i)
        senses.push_back({row, sense});
    auto ack = acknowledge_;
    if (ack) ack(senses);
#else
    (void)context;
#endif
} catch (const std::exception &) {
    fail(context);
}
bool Controller::click(int x, int y, unsigned button) {
#if defined(QJ_RENDER_FFI)
    if (!active_ || !valid_ || !valid_()) return false;
    if (x < 0 || y < 0) return true;
    const auto row = qj_result_hit(static_cast<QjResult *>(result_), x, y);
    if (button == 1 && row < 0) {
        auto page = qj_result_page(static_cast<QjResult *>(result_), x, y);
        if (page) button = page < 0 ? 4 : 5;
    }
    if (auto mapped = action(button, row, previous_, next_)) {
        auto callback = action_;
        if (callback) callback(*mapped);
        return false;
    }
#else
    (void)x; (void)y; (void)button;
#endif
    return true;
}
void Controller::hide(fcitx::InputContext *context) {
    discardFrame(context, true);
}
void Controller::discardFrame(fcitx::InputContext *context, bool withdraw) {
    bool ownedCallback = result_ != nullptr;
    if (withdraw && backend_ && (active_ || result_ || geometryTimer_))
        recordStatus({{"backend", backendName()}, {"state", "Idle"}, {"painted", false}});
    geometryTimer_.reset();
#if defined(QJ_GNOME_BACKEND)
    if (gnomePanel_ && withdraw) {
        ownedCallback = ownedCallback || gnomePanel_->owns();
        gnomePanel_->hide();
    }
#endif
    ++submission_;
    active_ = false;
    identity_ = {};
    if (health_) health_->setEnabled(false);
    if (io_) io_->setEnabled(false);
    if (backend_) { if (withdraw) backend_->hide(); backend_->drain(); }
    releaseResult();
    valid_ = {}; action_ = {}; acknowledge_ = {}; fallback_ = {}; recover_ = {};
    if (context && ownedCallback) context->inputPanel().setCustomInputPanelCallback({});
}
void Controller::invalidate(fcitx::InputContext *context) {
    hide(context);
    if (!injected_) {
        health_.reset();
        io_.reset();
        backend_.reset();
        display_.clear();
    }
    if (clearTextCache_) clearTextCache_();
}
bool Controller::accepts(const FrameIdentity &identity) const {
    return active_ && identity_ == identity && valid_ && valid_();
}
Submission Controller::submission() const {
#if defined(QJ_GNOME_BACKEND)
    if (gnomePanel_ && gnomePanel_->owns()) return gnomePanel_->state() == DisplayState::Visible ?
        Submission::Accepted : Submission::Pending;
#endif
    return active_ ? Submission::Accepted : Submission::Failed;
}
}
