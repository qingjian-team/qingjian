# iOS 工程要点

`apps/ios` 的工程结构与本机构建。键盘与面板本身在 `crates/qingjian-mobile`，设计见 [design/mobile-ui.md](../design/mobile-ui.md)。

## 工程结构

- 两个 target：`QingjianIOS`（宿主 App）与 `QingjianKeyboard`（键盘扩展，嵌在宿主里）。
- Xcode 工程用文件夹同步组：`App/` 进宿主，`KeyboardExtension/` 进扩展，`Shared/` 两边都进。新文件放进对应目录就会编进去，不用改 `project.pbxproj`。
- 不该进某个 target 的文件记在该目录的例外表里（Xcode 的 Target Membership）：各自的 `Info.plist`、entitlements、桥接头文件，以及 `Shared/` 里只给宿主用的 `M1BenchRunner.swift`。`Shared/` 里再加只给宿主用的文件，要同样从 `QingjianKeyboard` 去掉。
- `Resources/Data` 是文件夹引用，整个目录原样拷进扩展，由扩展只读 mmap。

## 云服务的收发

云联想、释义兜底、快捷翻译与测试连接由 Swift 的 `URLSession` 收发，不用桌面和安卓那套 Rust 网络栈（`qingjian-predict` 的 `network` 特性）：

- 键盘扩展的内存上限很紧，超了系统直接杀掉键盘、换回系统键盘；本项目按 48 MB 红线做，词库 mmap 与渲染缓冲已占大头。
  reqwest、hyper、tokio、rustls、ring 与内置根证书要另外链进扩展，还带运行时线程、连接池与 TLS 缓冲的常驻内存；
  `URLSession` 是每个进程本来就加载着的系统框架，不增加扩展的代码。两种做法的内存差没有在真机上量过。
- `URLSession` 跟着系统设置走：代理、VPN、企业证书、App 传输安全、按 App 限制的蜂窝数据，自带的 rustls 要逐项补。

只有收发在 Swift。请求体、被拒后的改写重发、取正文、解析、防抖与间隔、账户失败暂停都是 `qingjian-predict` 里各端共用的那份
（`chat`、`Pacing`、`Suspension`，见 [crate-notes.md](crate-notes.md)「crates/qingjian-predict」一节），由 `qingjian-mobile` 的 `ffi/cloud_bridge` 接到 C ABI。
Swift 只把 Rust 给的请求原样发出去、把 HTTP 状态码与响应原文交回；改请求规则改 `qingjian-predict`，不在 Swift 里写。

## 本机构建

1. `./build-rust.sh`：编两份 `qingjian-mobile` 静态库到 `RustBridge/`，扩展用不联网的一份，宿主用带 `host-services` 特性的一份；头文件一起拷过去。
2. `./prepare-data.sh`：把 `data/generated` 里的词库、语言模型与释义表拷进 `Resources/Data/`。
3. Xcode 打开 `QingjianIOS.xcodeproj` 编 `QingjianIOS`；命令行只验编译时：
   `xcodebuild -project QingjianIOS.xcodeproj -scheme QingjianIOS -destination generic/platform=iOS CODE_SIGNING_ALLOWED=NO build`。

`RustBridge/` 的库与头文件、`Resources/Data/` 都不进库。
