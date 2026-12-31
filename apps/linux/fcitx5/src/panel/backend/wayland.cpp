//! Wayland 候选窗：有 cursorRect 时用 layer-shell 贴位图；text-input-v3 空 cursorRect 时用
//! input-panel overlay 让合成器贴到真实文本光标。逻辑坐标摆位、物理像素贴图。
#include "wayland.h"
#include "wayland/cursor.h"
#include "wayland/overlay.h"
#include "placement.h"
#include "upload.h"
#if defined(QJ_WAYLAND_BACKEND)
#include "wayland/bridge.h"
#include <fcntl.h>
#include <sys/mman.h>
#include <unistd.h>
#include <algorithm>
#include <chrono>
#include <cmath>
#include <cstring>
#include <tuple>
#include <vector>
namespace qingjian::panel {
namespace {
uint64_t nanoseconds(std::chrono::steady_clock::duration duration) {
    return std::chrono::duration_cast<std::chrono::nanoseconds>(duration).count();
}
int logicalPixels(int physical, double scale) { return static_cast<int>(std::lround(physical / scale)); }
class WaylandBackend final : public Backend {
public:
    explicit WaylandBackend(std::shared_ptr<WaylandBridge> bridge)
        : bridge_(std::move(bridge)), generation_(bridge_->generation()) {
        sink_.click = [this](int x, int y, unsigned button) {
            const auto [px, py] = overlayPixel(x, y, scale_, sourceX_, sourceY_);
            clicks_.emplace_back(px, py, button);
        };
        sink_.leave = [this] { clicks_.clear(); };
    }
    ~WaylandBackend() override {
        // 连接已断开/被 teardown 时，libwayland 已释放全部代理；再 destroy 会访问悬空指针。
        if (current() && bridge_->healthy()) {
            destroyAnySurface();
            if (emptyRegion_) { wl_region_destroy(emptyRegion_); emptyRegion_ = nullptr; }
            discardBuffer();
            if (hideBuffer_) wl_buffer_destroy(hideBuffer_);
        }
    }
    fcitx::Rect bounds(const fcitx::Rect &cursor) override {
        const auto global = resolveCursor(cursor);
        const auto *output = global ? bridge_->outputs().at(global->left(), global->top()) : nullptr;
        return output ? output->logical : fcitx::Rect();
    }
    std::optional<double> rasterScale(const fcitx::Rect &cursor) override {
        const auto global = resolveCursor(cursor);
        const auto *output = global ? bridge_->outputs().at(global->left(), global->top()) : nullptr;
        return output ? output->raster() : std::nullopt;
    }
    void setCursorContext(bool relative, double scale) override {
        relative_ = relative;
        clientScale_ = scale;
    }
    bool present(const uint8_t *rgba, uint32_t width, uint32_t height, uint32_t stride,
                 const fcitx::Rect &content, const fcitx::Rect &cursor) override {
        timing_ = {};
        const auto probe = std::chrono::steady_clock::now();
        if (!healthy() || !bridge_->viewporter()) return false;
        const bool overlay = panelOverlay(cursor, relative_);
        std::optional<fcitx::Rect> global;
        const WaylandOutput *output = nullptr;
        if (overlay) {
            // text-input-v3 不给 cursorRect；没有 input-panel 协议就交回框架面板，不能落左下角。
            if (!bridge_->inputPanel()) return false;
            output = overlayOutput();
        } else {
            global = resolveCursor(cursor);
            output = global ? bridge_->outputs().at(global->left(), global->top()) : nullptr;
        }
        timing_.probeNs = nanoseconds(std::chrono::steady_clock::now() - probe);
        if (!output) return false;
        const auto raster = output->raster();
        if (!raster) return false;
        scale_ = *raster;
        if (!rgba || !width || !height || width > 1600 || height > 900 || stride < width * 4) return false;
        const auto &area = output->logical;
        int logicalWidth = 0, logicalHeight = 0, x = 0, y = 0;
        std::optional<OverlayViewport> viewport;
        if (overlay) {
            viewport = overlayViewport(width, height, scale_, content);
            if (!viewport) return false;
            logicalWidth = viewport->destinationWidth;
            logicalHeight = viewport->destinationHeight;
        } else {
            logicalWidth = logicalPixels(width, scale_);
            logicalHeight = logicalPixels(height, scale_);
            if (logicalWidth <= 0 || logicalHeight <= 0 || logicalWidth > area.width() || logicalHeight > area.height())
                return false;
            const fcitx::Rect contentLogical(logicalPixels(content.left(), scale_), logicalPixels(content.top(), scale_),
                                           logicalPixels(content.right(), scale_), logicalPixels(content.bottom(), scale_));
            const auto [left, top] = place(area, *global, contentLogical.width(), contentLogical.height());
            x = left - contentLogical.left();
            y = top - contentLogical.top();
        }
        const bool resized = !buffer_ || width != width_ || height != height_;
        if (resized && !createBuffer(width, height)) return false;
        const auto convert = std::chrono::steady_clock::now();
        if (!pixels_.prepare(rgba, width, height, stride, resized)) { discardBuffer(); return false; }
        if (pixels_.rowCount()) {
            const auto upload = std::chrono::steady_clock::now();
            std::memcpy(bufferPixels_ + static_cast<size_t>(pixels_.firstRow()) * width * 4,
                        pixels_.data() + static_cast<size_t>(pixels_.firstRow()) * width * 4,
                        static_cast<size_t>(pixels_.rowCount()) * width * 4);
            timing_.uploadBytes = static_cast<uint64_t>(pixels_.rowCount()) * width * 4;
            timing_.uploadNs = nanoseconds(std::chrono::steady_clock::now() - upload);
        }
        timing_.convertNs = nanoseconds(std::chrono::steady_clock::now() - convert);
        if (overlay) {
            // overlay 表面每次显示按需创建；与 layer-shell 表面互斥（先销毁另一种）。
            if (!ensureOverlaySurface(output->output)) return false;
            width_ = width;
            height_ = height;
            logicalWidth_ = logicalWidth;
            logicalHeight_ = logicalHeight;
            sourceX_ = viewport->sourceX;
            sourceY_ = viewport->sourceY;
            const auto commit = std::chrono::steady_clock::now();
            attachOverlayAndCommit(*viewport);
            bridge_->flush();
            timing_.commitNs = nanoseconds(std::chrono::steady_clock::now() - commit);
            return true;
        }
        if (!ensureSurface(output->output)) return false;
        sourceX_ = 0;
        sourceY_ = 0;
        zwlr_layer_surface_v1_set_size(layer_, logicalWidth, logicalHeight);
        zwlr_layer_surface_v1_set_anchor(layer_, ZWLR_LAYER_SURFACE_V1_ANCHOR_TOP | ZWLR_LAYER_SURFACE_V1_ANCHOR_LEFT);
        zwlr_layer_surface_v1_set_margin(layer_, y - area.top(), 0, 0, x - area.left());
        zwlr_layer_surface_v1_set_exclusive_zone(layer_, -1);
        zwlr_layer_surface_v1_set_keyboard_interactivity(layer_, ZWLR_LAYER_SURFACE_V1_KEYBOARD_INTERACTIVITY_NONE);
        width_ = width;
        height_ = height;
        logicalWidth_ = logicalWidth;
        logicalHeight_ = logicalHeight;
        const auto commit = std::chrono::steady_clock::now();
        if (configured_) {
            // 已配置的表面直接贴图：收到的 configure 都已在回执时 ack，这里不再欠 ack。
            attachAndCommit();
        } else {
            // 首帧空提交以等 configure；回执到了再贴。
            wl_surface_commit(surface_);
            pendingAttach_ = true;
        }
        bridge_->flush();
        timing_.commitNs = nanoseconds(std::chrono::steady_clock::now() - commit);
        return true;
    }
    void hide() override {
        clicks_.clear();
        pendingAttach_ = false;
        if (!current() || !bridge_->healthy()) return;
        if (mode_ == SurfaceMode::Overlay) {
            // panel 表面隐藏即销毁并摘除点击登记；不贴透明缓冲，合成器也不会发 closed。
            destroyOverlaySurface();
            bridge_->flush();
        } else if (mode_ == SurfaceMode::Layer && surface_ && ensureHideBuffer()) {
            // KWin 对空缓冲提交会发 closed 并作废 layer 表面；隐藏改贴 1x1 全透明缓冲并清空输入区。
            wl_surface_attach(surface_, hideBuffer_, 0, 0);
            wl_surface_damage_buffer(surface_, 0, 0, 1, 1);
            wp_viewport_set_destination(viewport_, logicalWidth_ > 0 ? logicalWidth_ : 1,
                                        logicalHeight_ > 0 ? logicalHeight_ : 1);
            wl_surface_set_input_region(surface_, emptyRegion_);
            wl_surface_commit(surface_);
            bridge_->flush();
        }
        drain();
    }
    void drain() override { bridge_->drain(); }
    bool poll(const std::function<bool(int, int, unsigned)> &click) override {
        if (!healthy()) return false;
        bridge_->dispatch();
        geometryChanged_ |= bridge_->outputs().takeChanged();
        geometryChanged_ |= bridge_->windows().takeChanged();
        auto events = clicks_;
        clicks_.clear();
        if (geometryChanged_) hide(); return true;
        // 回调可能换帧甚至销毁后端；之后只访问本地事件。
        for (const auto &[x, y, button] : events) if (!click(x, y, button)) break;
        return true;
    }
    int fd() const override { return bridge_->fd(); }
    bool healthy() override { return current() && bridge_->healthy() && !closed_; }
    bool stale() const override { return !current(); }
    SubmissionTiming timing() const override { return timing_; }
    bool wayland() const override { return true; }
    std::vector<fcitx::Rect> monitors() override { return bridge_->outputs().monitors(); }
    bool takeGeometryChanged() override { return std::exchange(geometryChanged_, false); }
private:
    enum class SurfaceMode { None, Layer, Overlay };
    bool current() const { return bridge_->generation() == generation_; }
    const WaylandOutput *overlayOutput() {
        const auto anchor = overlayAnchor(bridge_->windows().activeFrame(), bridge_->outputs().monitors());
        return anchor ? bridge_->outputs().at(anchor->left(), anchor->top()) : nullptr;
    }
    /// 空光标或换算不出全局坐标时的落点（只用于 layer 模式与倍率解析）：活动窗口所在输出左下角。
    fcitx::Rect fallbackCursor() {
        const auto *output = overlayOutput();
        if (!output) return fcitx::Rect();
        const auto &area = output->logical;
        return fcitx::Rect(area.left() + 8, area.bottom() - 20, area.left() + 9, area.bottom() - 8);
    }
    std::optional<fcitx::Rect> resolveCursor(const fcitx::Rect &cursor) {
        if (!current() || !bridge_->ready()) return {};
        if (cursor == fcitx::Rect()) return fallbackCursor();
        if (!relative_) return cursor;
        const auto client = bridge_->windows().activeClient();
        if (!client) return fallbackCursor();
        const auto global = globalCursor(cursor, clientScale_, *client);
        return global ? global : fallbackCursor();
    }
    bool ensureSurface(wl_output *output) {
        if (!current()) return false;
        if (mode_ == SurfaceMode::Layer && layer_ && currentOutput_ == output) return true;
        destroyOverlaySurface();
        destroyLayerSurface();
        mode_ = SurfaceMode::Layer;
        surface_ = wl_compositor_create_surface(bridge_->compositor());
        if (!surface_) { mode_ = SurfaceMode::None; return false; }
        layer_ = zwlr_layer_shell_v1_get_layer_surface(bridge_->layerShell(), surface_, output,
                                                       ZWLR_LAYER_SHELL_V1_LAYER_OVERLAY, "qingjian-candidate");
        if (!layer_) { destroyLayerSurface(); return false; }
        static const zwlr_layer_surface_v1_listener listener = {
            .configure = [](void *data, zwlr_layer_surface_v1 *layer, uint32_t serial, uint32_t width, uint32_t height) {
                auto *self = static_cast<WaylandBackend *>(data);
                self->configured_ = true;
                zwlr_layer_surface_v1_ack_configure(layer, serial);
                // 配置尺寸与当前期望不一致说明还有更新的 configure 在路上：只 ack，不贴旧尺寸。
                const bool matches = width == 0 || (width == static_cast<uint32_t>(self->logicalWidth_) &&
                                                   height == static_cast<uint32_t>(self->logicalHeight_));
                if (matches && self->pendingAttach_ && self->buffer_) {
                    self->pendingAttach_ = false;
                    self->attachAndCommit();
                    self->bridge_->flush();
                }
            },
            .closed = [](void *data, zwlr_layer_surface_v1 *) { static_cast<WaylandBackend *>(data)->closed_ = true; },
        };
        zwlr_layer_surface_v1_add_listener(layer_, &listener, this);
        viewport_ = wp_viewporter_get_viewport(bridge_->viewporter(), surface_);
        currentOutput_ = output;
        configured_ = false;
        bridge_->registerSurface(surface_, &sink_);
        return true;
    }
    bool ensureOverlaySurface(wl_output *output) {
        if (!bridge_->inputPanel()) return false;
        if (!current()) return false;
        if (mode_ == SurfaceMode::Overlay && overlay_ && surface_ && currentOutput_ == output) return true;
        destroyLayerSurface();
        destroyOverlaySurface();
        mode_ = SurfaceMode::Overlay;
        surface_ = wl_compositor_create_surface(bridge_->compositor());
        if (!surface_) { mode_ = SurfaceMode::None; return false; }
        overlay_ = zwp_input_panel_v1_get_input_panel_surface(bridge_->inputPanel(), surface_);
        if (!overlay_) { destroyOverlaySurface(); return false; }
        // input-panel 没有 configure：首次提交即映射，由合成器按当前文本光标矩形摆放。
        zwp_input_panel_surface_v1_set_overlay_panel(overlay_);
        viewport_ = wp_viewporter_get_viewport(bridge_->viewporter(), surface_);
        currentOutput_ = output;
        sourceX_ = 0;
        sourceY_ = 0;
        bridge_->registerSurface(surface_, &sink_);
        return true;
    }
    void attachAndCommit() {
        wl_surface_attach(surface_, buffer_, 0, 0);
        wl_surface_damage_buffer(surface_, 0, 0, static_cast<int32_t>(width_), static_cast<int32_t>(height_));
        wp_viewport_set_destination(viewport_, logicalWidth_, logicalHeight_);
        wl_surface_set_input_region(surface_, nullptr);
        wl_surface_commit(surface_);
    }
    void attachOverlayAndCommit(const OverlayViewport &viewport) {
        wl_surface_attach(surface_, buffer_, 0, 0);
        wl_surface_damage_buffer(surface_, 0, 0, static_cast<int32_t>(width_), static_cast<int32_t>(height_));
        wp_viewport_set_source(viewport_, wl_fixed_from_int(viewport.sourceX), wl_fixed_from_int(viewport.sourceY),
                               wl_fixed_from_int(viewport.sourceWidth), wl_fixed_from_int(viewport.sourceHeight));
        wp_viewport_set_destination(viewport_, viewport.destinationWidth, viewport.destinationHeight);
        wl_surface_set_input_region(surface_, nullptr);
        wl_surface_commit(surface_);
    }
    bool ensureHideBuffer() {
        if (hideBuffer_) return true;
        if (!emptyRegion_) emptyRegion_ = wl_compositor_create_region(bridge_->compositor());
        const auto name = "/qingjian-panel-hide-" + std::to_string(getpid());
        const int fd = shm_open(name.c_str(), O_CREAT | O_EXCL | O_RDWR, 0600);
        if (fd < 0) return false;
        shm_unlink(name.c_str());
        if (ftruncate(fd, 4) != 0) { close(fd); return false; }
        auto *pixel = static_cast<uint8_t *>(mmap(nullptr, 4, PROT_READ | PROT_WRITE, MAP_SHARED, fd, 0));
        if (pixel == MAP_FAILED) { close(fd); return false; }
        std::memset(pixel, 0, 4);
        auto *pool = wl_shm_create_pool(bridge_->shm(), fd, 4);
        close(fd);
        if (!pool) { munmap(pixel, 4); return false; }
        hideBuffer_ = wl_shm_pool_create_buffer(pool, 0, 1, 1, 4, WL_SHM_FORMAT_ARGB8888);
        wl_shm_pool_destroy(pool);
        munmap(pixel, 4);
        return hideBuffer_ != nullptr;
    }
    void destroyLayerSurface() {
        if (mode_ != SurfaceMode::Layer) return;
        if (surface_) bridge_->unregisterSurface(surface_);
        if (viewport_) { wp_viewport_destroy(viewport_); viewport_ = nullptr; }
        if (layer_) { zwlr_layer_surface_v1_destroy(layer_); layer_ = nullptr; }
        if (surface_) { wl_surface_destroy(surface_); surface_ = nullptr; }
        currentOutput_ = nullptr;
        configured_ = false;
        pendingAttach_ = false;
        mode_ = SurfaceMode::None;
    }
    void destroyOverlaySurface() {
        if (mode_ != SurfaceMode::Overlay) return;
        if (surface_) bridge_->unregisterSurface(surface_);
        if (viewport_) { wp_viewport_destroy(viewport_); viewport_ = nullptr; }
        if (overlay_) { zwp_input_panel_surface_v1_destroy(overlay_); overlay_ = nullptr; }
        if (surface_) { wl_surface_destroy(surface_); surface_ = nullptr; }
        currentOutput_ = nullptr;
        sourceX_ = 0;
        sourceY_ = 0;
        mode_ = SurfaceMode::None;
    }
    void destroyAnySurface() {
        destroyOverlaySurface();
        destroyLayerSurface();
    }
    bool createBuffer(uint32_t width, uint32_t height) {
        discardBuffer();
        const size_t size = static_cast<size_t>(width) * height * 4;
        const auto name = "/qingjian-panel-" + std::to_string(getpid()) + "-" + std::to_string(bufferSerial_++);
        bufferFd_ = shm_open(name.c_str(), O_CREAT | O_EXCL | O_RDWR, 0600);
        if (bufferFd_ < 0) return false;
        shm_unlink(name.c_str());
        if (ftruncate(bufferFd_, static_cast<off_t>(size)) != 0) { discardBuffer(); return false; }
        bufferPixels_ = static_cast<uint8_t *>(mmap(nullptr, size, PROT_READ | PROT_WRITE, MAP_SHARED, bufferFd_, 0));
        if (bufferPixels_ == MAP_FAILED) { bufferPixels_ = nullptr; discardBuffer(); return false; }
        bufferSize_ = size;
        auto *pool = wl_shm_create_pool(bridge_->shm(), bufferFd_, static_cast<int32_t>(size));
        if (!pool) { discardBuffer(); return false; }
        buffer_ = wl_shm_pool_create_buffer(pool, 0, static_cast<int32_t>(width), static_cast<int32_t>(height),
                                            static_cast<int32_t>(width * 4), WL_SHM_FORMAT_ARGB8888);
        wl_shm_pool_destroy(pool);
        if (!buffer_) { discardBuffer(); return false; }
        return true;
    }
    void discardBuffer() {
        if (buffer_) { wl_buffer_destroy(buffer_); buffer_ = nullptr; }
        if (bufferPixels_) { munmap(bufferPixels_, bufferSize_); bufferPixels_ = nullptr; }
        if (bufferFd_ >= 0) { close(bufferFd_); bufferFd_ = -1; }
        bufferSize_ = 0;
        width_ = 0;
        height_ = 0;
    }
    std::shared_ptr<WaylandBridge> bridge_;

    /// 后端创建时的连接代次；bridge 断开重连后旧代理必须丢弃。
    uint64_t generation_ = 0;

    wl_surface *surface_ = nullptr;

    zwlr_layer_surface_v1 *layer_ = nullptr;

    zwp_input_panel_surface_v1 *overlay_ = nullptr;

    wp_viewport *viewport_ = nullptr;

    wl_output *currentOutput_ = nullptr;

    wl_buffer *buffer_ = nullptr;

    wl_buffer *hideBuffer_ = nullptr;

    wl_region *emptyRegion_ = nullptr;

    uint8_t *bufferPixels_ = nullptr;

    size_t bufferSize_ = 0;

    int bufferFd_ = -1;

    unsigned bufferSerial_ = 0;

    uint32_t width_ = 0, height_ = 0;

    int logicalWidth_ = 0, logicalHeight_ = 0;

    /// panel 模式视口裁剪原点（位图像素），点击坐标需加回；layer 模式为 0。
    int sourceX_ = 0, sourceY_ = 0;

    double scale_ = 1.0;

    bool relative_ = false;

    double clientScale_ = 1.0;

    bool configured_ = false, pendingAttach_ = false, closed_ = false, geometryChanged_ = false;

    SurfaceMode mode_ = SurfaceMode::None;

    PointerSink sink_;

    std::vector<std::tuple<int, int, unsigned>> clicks_;

    PixelUpload pixels_;

    SubmissionTiming timing_;
};
}
std::unique_ptr<Backend> openWayland(const std::string &, const char **reason) {
    auto bridge = WaylandBridge::shared();
    if (!bridge->ready()) {
        if (reason) *reason = bridge->reason() ? bridge->reason() : "wayland backend unavailable";
        return {};
    }
    if (!bridge->viewporter()) {
        if (reason) *reason = "wayland viewporter unavailable";
        return {};
    }
    if (reason) *reason = nullptr;
    return std::make_unique<WaylandBackend>(std::move(bridge));
}
}
#else
namespace qingjian::panel {
std::unique_ptr<Backend> openWayland(const std::string &, const char **reason) {
    if (reason) *reason = "Wayland backend not built";
    return {};
}
}
#endif
