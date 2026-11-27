# the minimum version of CMake.
cmake_minimum_required(VERSION 3.5.0)
project(ohos)

set(NATIVERENDER_ROOT_PATH ${CMAKE_CURRENT_SOURCE_DIR})

if(DEFINED PACKAGE_FIND_FILE)
    include(${PACKAGE_FIND_FILE})
endif()

include_directories(${NATIVERENDER_ROOT_PATH}
                    ${NATIVERENDER_ROOT_PATH}/include)

# ---------------------------------------------------------------------------
# Rust 内核（libqingjian_ohos.so，源码在 apps/ohos/core，与安卓共用 qingjian-shell）。
# 工具链来自 DevEco 的 OHOS NDK：hvigor 传进 OHOS_SDK_NATIVE（命令行构建可设 OHOS_NDK_HOME）；
# ABI 用 OHOS_ARCH（arm64-v8a 真机 / x86_64 模拟器），对应 Rust 的 *-unknown-linux-ohos target。
# cargo 的 target linker 与 link-arg 写进 core/.cargo/config.toml（路径带空格，
# 环境变量 RUSTFLAGS 会按空格切开，不能用来传 sysroot）。
# ---------------------------------------------------------------------------

set(QINGJIAN_CORE_DIR ${CMAKE_CURRENT_SOURCE_DIR}/../../../../core)
set(QINGJIAN_SO_NAME libqingjian_ohos.so)

find_program(CARGO_EXE cargo HINTS "$ENV{USERPROFILE}/.cargo/bin" "$ENV{HOME}/.cargo/bin")
if(NOT CARGO_EXE)
    message(FATAL_ERROR "qingjian: 找不到 cargo（Rust），确认 rustup 已安装并在 PATH 里")
endif()

if(DEFINED OHOS_SDK_NATIVE)
    set(OHOS_NDK ${OHOS_SDK_NATIVE})
elseif(DEFINED ENV{OHOS_NDK_HOME})
    set(OHOS_NDK $ENV{OHOS_NDK_HOME})
else()
    message(FATAL_ERROR "qingjian: 找不到 OHOS NDK，需要 hvigor 传入 OHOS_SDK_NATIVE 或设置 OHOS_NDK_HOME")
endif()

if(WIN32)
    set(CLANG clang.exe)
    set(CLANGXX clang++.exe)
    set(LLVM_AR llvm-ar.exe)
else()
    set(CLANG clang)
    set(CLANGXX clang++)
    set(LLVM_AR llvm-ar)
endif()
set(OHOS_LLVM ${OHOS_NDK}/llvm/bin)

# 生成交叉编译配置：两个 ABI 都写上，谁构建都齐（机器相关，core/.cargo/ 不入库）。
# soname 必须写：Rust 的 cdylib 默认不带 SONAME，ld 会把 NEEDED 记成构建时的相对路径
# （rust/<target>/release/libqingjian_ohos.so），真机上按这个名字找不到库，dlopen 失败、
# ArkTS 里 libentry.so 导进来的模块对象是 undefined（2026-11-27 真机踩过）。
file(WRITE ${QINGJIAN_CORE_DIR}/.cargo/config.toml
"# 交叉编译工具链：entry 的 CMakeLists.txt 在配置阶段生成（机器相关，不入库）。\n"
"# 路径含空格，必须用 TOML 数组形式写 rustflags，不能用环境变量 RUSTFLAGS（空格会被切开）。\n\n"
"[target.aarch64-unknown-linux-ohos]\n"
"linker = \"${OHOS_LLVM}/${CLANG}\"\n"
"rustflags = [\n"
"    \"-C\", \"link-arg=--target=aarch64-linux-ohos\",\n"
"    \"-C\", \"link-arg=--sysroot=${OHOS_NDK}/sysroot\",\n"
"    \"-C\", \"link-arg=-Wl,-soname,${QINGJIAN_SO_NAME}\",\n"
"]\n\n"
"[target.x86_64-unknown-linux-ohos]\n"
"linker = \"${OHOS_LLVM}/${CLANG}\"\n"
"rustflags = [\n"
"    \"-C\", \"link-arg=--target=x86_64-linux-ohos\",\n"
"    \"-C\", \"link-arg=--sysroot=${OHOS_NDK}/sysroot\",\n"
"    \"-C\", \"link-arg=-Wl,-soname,${QINGJIAN_SO_NAME}\",\n"
"]\n\n"
"[env]\n"
"CC_aarch64-unknown-linux-ohos = \"${OHOS_LLVM}/${CLANG}\"\n"
"CXX_aarch64-unknown-linux-ohos = \"${OHOS_LLVM}/${CLANGXX}\"\n"
"AR_aarch64-unknown-linux-ohos = \"${OHOS_LLVM}/${LLVM_AR}\"\n"
"CC_x86_64-unknown-linux-ohos = \"${OHOS_LLVM}/${CLANG}\"\n"
"CXX_x86_64-unknown-linux-ohos = \"${OHOS_LLVM}/${CLANGXX}\"\n"
"AR_x86_64-unknown-linux-ohos = \"${OHOS_LLVM}/${LLVM_AR}\"\n"
)

if(OHOS_ARCH STREQUAL "arm64-v8a")
    set(RUST_TARGET aarch64-unknown-linux-ohos)
elseif(OHOS_ARCH STREQUAL "x86_64")
    set(RUST_TARGET x86_64-unknown-linux-ohos)
else()
    message(FATAL_ERROR "qingjian: 未知 ABI ${OHOS_ARCH}，只支持 arm64-v8a 与 x86_64")
endif()

file(GLOB_RECURSE QINGJIAN_RUST_SRC ${QINGJIAN_CORE_DIR}/src/*.rs)
set(QINGJIAN_RUST_DIR ${CMAKE_CURRENT_BINARY_DIR}/rust)
set(QINGJIAN_SO ${QINGJIAN_RUST_DIR}/${RUST_TARGET}/release/${QINGJIAN_SO_NAME})

add_custom_command(
    OUTPUT ${QINGJIAN_SO}
    COMMAND ${CMAKE_COMMAND} -E env
        "CARGO_TARGET_DIR=${QINGJIAN_RUST_DIR}"
        ${CARGO_EXE} build --release --target ${RUST_TARGET} --manifest-path ${QINGJIAN_CORE_DIR}/Cargo.toml
    WORKING_DIRECTORY ${QINGJIAN_CORE_DIR}
    DEPENDS ${QINGJIAN_CORE_DIR}/Cargo.toml ${QINGJIAN_RUST_SRC}
    COMMENT "qingjian: cargo build --release --target ${RUST_TARGET}"
    VERBATIM
)
add_custom_target(qingjian_ohos_rust ALL DEPENDS ${QINGJIAN_SO})

add_library(entry SHARED napi_init.cpp)
add_dependencies(entry qingjian_ohos_rust)

add_library(qingjian_ohos SHARED IMPORTED GLOBAL)
set_target_properties(qingjian_ohos PROPERTIES IMPORTED_LOCATION ${QINGJIAN_SO})
target_link_libraries(entry PUBLIC libace_napi.z.so qingjian_ohos)
