//! 鸿蒙输入法的 Rust 侧：装配、会话等平台无关逻辑都在 [`qingjian_shell`]（与安卓共用），
//! 这里只留 C ABI 出口（`entry/src/main/cpp/napi_init.cpp` 包成 NAPI），编成 `libqingjian_ohos.so`。
//!
//! 鸿蒙的输入法跑在 `InputMethodExtensionAbility` 进程里，Engine 直接装在这个 `.so` 里。

mod cloud;
mod out;
mod panels;
mod store;
