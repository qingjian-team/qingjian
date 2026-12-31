//! Wayland 候选窗工厂：有 cursorRect 走 layer-shell，空 cursorRect（text-input-v3）走 input-panel overlay；
//! 合成器不提供 layer-shell 时返回空。
#pragma once
#include "base.h"
#include <memory>
#include <string>
namespace qingjian::panel {
std::unique_ptr<Backend> openWayland(const std::string &display, const char **reason = nullptr);
}
