//! 无法事后回送按键的客户端复用同一 IPC 队列，在原始请求内返回消费结果。
#include "../qingjian.h"

namespace fcitx {
bool QingjianEngine::nativeKey(InputContext *context, const Key &key, bool release, int time) {
    const auto result = std::make_shared<std::optional<bool>>();
    const auto alive = alive_;
    auto generation = shared_->generation;
    // 没发出的按键会随 resume 进入下一代连接，等待跟着过去；其他断线照旧放弃。
    auto waiting = [&] {
        if (generation + 1 == resumed_ && resumed_ == shared_->generation) generation = resumed_;
        return generation == shared_->generation && !result->has_value() && busy_;
    };
    if (!nativeWaiting_)
        nativeDeadline_ = std::chrono::steady_clock::now() + std::chrono::milliseconds(200);
    const auto deadline = nativeDeadline_;
    ++nativeWaiting_;
    queueKey(context, key, release, time, result);
    while (*alive && waiting()) {
        if (std::chrono::steady_clock::now() >= deadline || !async_->wait(deadline)) {
            disconnectAll("native-key-timeout");
            break;
        }
    }
    if (!*alive) return true;
    --nativeWaiting_;
    pump();
    return result->value_or(true);
}
}
