//! 承载工厂只接受上下文 display；GNOME Wayland 由 `gnome/` 单独协商。
#pragma once
#include "base.h"
#include <memory>
#include <string>
namespace qingjian::panel {
std::unique_ptr<Backend> openBackend(const std::string &display, const char **reason = nullptr);
}
