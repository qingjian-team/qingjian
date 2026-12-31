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

## App Store 审核的约束

TestFlight 与 App Store 用同一份审核指南，`scripts/check-archive.sh` 查得出的都写进了脚本，改 iOS 壳时照着守：

- **只用公开接口**（指南 2.5.1）：不按名字取类、方法或函数，不读系统没写进文档的设置项。
  App 因此不知道系统里有没有添加青简键盘：键盘开着完全访问时会往 App Group 报到，没开时由用户在首页点「已经添加好了」。
- **键盘不打开任何 App**（指南 4.4.1，只许打开「设置」）：连自己的宿主也不行。要去宿主做的事（设置、云服务）只在键盘上给一句提示。
- **没有完全访问也能打字**（指南 4.4.1）：要完全访问的功能在用到时提示，不拦打字。
- **只支持 iPhone**：键盘布局没有在 iPad 上验过。
- **隐私清单**：宿主与扩展各一份 `PrivacyInfo.xcprivacy`。用到新的「需要说明理由的接口」（文件时间、开机时间、磁盘空间、键盘列表、`UserDefaults`）时两份都要核对。
- **测试入口只在 Debug 里**：`HomeViewController`、`M1BenchRunner` 与启动参数都包在 `#if DEBUG` 里。

## 在键盘里说话

- 键盘扩展自己开不了麦克风（有完全访问也不行）。`KeyboardVoiceRecorder` 在键盘里藏一个网页视图，由网页用 `getUserMedia` 采音：
  录音跑在系统的网页进程里，用的是宿主 App 的麦克风权限，扩展要有 `NSMicrophoneUsageDescription` 与完全访问。
- 键盘弹不出授权框，第一次要在宿主的「语音识别」里说一次。
- 锁定模式下采不到音；系统以后也可能收紧这条路。所以采不到音要当成正常情况处理：提示到宿主里说，宿主的录音与上屏一直保留。
- 键盘里一律用系统识别：扩展不链接网络库，火山引擎只在宿主里用。
- 不要改成宿主在后台代录：系统不让后台 App 开始录音，只能提前一直开着麦克风；靠播放静音留在后台不符合审核指南 2.5.4。

## 归档

`scripts/archive.sh` 编 Rust、备数据、归档并检查，产物在 `target/ios/Qingjian.xcarchive`，不上传。
CI 的 `ios` job 跑同一个脚本，带 `--unsigned`：不签名、用样例词库，只验证编得过、检查得过。
版本号是工程里的 `MARKETING_VERSION`（只认数字点号，不带 `-dev`），构建号用提交数，逐次变大；「关于」页另显示 git 短哈希，工作区有改动时带 `+`。
