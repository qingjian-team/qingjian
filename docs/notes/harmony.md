# Harmony 工程记录

鸿蒙端（`apps/ohos`）怎么接到框架与 Rust 内核、踩过的坑。设计见 [design/harmony-ui.md](../design/harmony-ui.md)，任务规划见 [plan/ohos-core.md](../plan/ohos-core.md)。
对应安卓端各功能怎么接 Core 的记录是 [notes/android.md](android.md)，本文件同它的角色，按时间追加。

## 2026-11-27 M0：Rust 内核接入

`.so` 装配、交叉编译、hvigor 接线与 NAPI 冒烟。要点在 crate-notes 的 `apps/ohos` 一节，这里记坑：

- **路径带空格**：DevEco SDK 装在 `D:/Program Files/...`，cargo 的 `RUSTFLAGS` 环境变量按空格切分、不解析引号，`--sysroot` 会碎掉。交叉编译的 linker / rustflags / CC / AR 全写在 `apps/ohos/core/.cargo/config.toml`（TOML 数组不吃空格亏），由 CMakeLists 配置阶段生成、不入库。cargo config 按调用 CWD 向上发现，构建时要 `WORKING_DIRECTORY` 在 crate 目录里跑。
- **NDK 的 target 封装是 sh 脚本**：`llvm/bin/aarch64-unknown-linux-ohos-clang` 在 Windows 用不了，直接用 `clang.exe` 带 `--target` 与 `--sysroot` 参数，效果一致。
- **rust-toolchain 升 1.97.1**：rustup 镜像（mirrors.hust）上 1.96.0 的 `x86_64-pc-windows-gnu` 包 404，每次 rustc 调用都会触发下载重试。
- **edition 2024**：workspace 用 edition 2024，C 出口要写 `#[unsafe(no_mangle)]`（裸 `#[no_mangle]` 是硬错误）。
- **napi_get_value_string_utf8** 的缓冲区参数是 `char *` 不是 `const char *`（比 NAPI 标准严），`std::string::data()` 返回 const，要 `&s[0]`。
- **rustls / ring 一次过**：`qingjian-predict` 的 rustls（ring 编 C）在 `aarch64-unknown-linux-ohos` 交叉编译无补丁直接过，整棵依赖树 release 编 2m31s。`x86_64-unknown-linux-ohos`（模拟器）同配置也过。
- **IMPORTED 库会进 HAP**：CMake 里 `add_library(qingjian_ohos SHARED IMPORTED)` 链进 entry 后，hvigor 的 `ProcessLibs` 把 `libqingjian_ohos.so` 拷进包里，不用手工塞。
- **ArkTS 接 NAPI 的类型**：`.so` 的类型声明放 `cpp/types/libentry/Index.d.ts`（oh-package 已有 `libentry.so → file:./src/main/cpp/types/libentry` 映射），ArkTS 侧 `import native from 'libentry.so'` 直接得类型；`.ets` 里对 native 返回值 `as ESObject` 会撞 `arkts-no-any-unknown`，帧 JSON 用 `JSON.parse` 转接口。
- **OpenMode 截断常量叫 `TRUNC`** 不是 `TRUNCATE`（`@ohos.file.fs`）。
- **shell 的 `ime enable/activate` 静默失败**（exit 0 无输出、不生效）：切输入法要系统设置或应用引导页，当前切换输入法没有可靠的命令行验证路径。
- **分支遗留**：`bd2e8e3a 优化ui` 提交时 ImeSession 调的 `PanelController.applyKeyboardScale` 与 SymbolPanel 用的 `SymbolData` 三个导出不存在，构建本来就是坏的；本次补齐（PanelController 加 `syncPanelSize` / `applyKeyboardScale`，SymbolData 加 catalog.tsv 装载）。
- 构建命令（命令行，Windows）：

```sh
$env:JAVA_HOME = "D:/Program Files/Huawei/DevEco Studio/jbr"
$env:DEVECO_SDK_HOME = "D:/Program Files/Huawei/DevEco Studio/sdk"
$env:Path = "D:/Program Files/Huawei/DevEco Studio/tools/node;$env:Path"
D:/Program Files/Huawei/DevEco Studio/tools/hvigor/bin/hvigorw.bat --mode module -p module=entry@default assembleHap --no-daemon
hdc install -r entry/build/default/outputs/default/entry-default-signed.hap
```
