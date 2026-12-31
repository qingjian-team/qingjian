# 检查更新

「检查 + 提示」由输入法每天做，下载与安装在设置程序的「关于」页，由用户点。

## 目标与边界

- 用户不用再从群里拿包：发了新版，已装的青简一天内自己知道。测试者把渠道切到「测试版」就能收到 beta / rc。
- 不自动下载、不自动安装：用户点「下载更新」才下，点「安装」才装，安装由系统安装程序完成。Linux 有几种装法，仍打开 [下载页](https://qingjian.app/download)。
- 更新通道等于远程代码执行通道，所以索引从第一版起就签名；客户端只认签过名的索引。
- 隐私：请求是对静态文件的 GET，不带账号、设备标识或输入内容；`[update] check = false` 关掉后不联网。

## 数据流

```
发版（release.yml）
  releases_json.py → releases.json
  qingjian-release-sign sign → releases.json.sig      私钥：CI 密钥 QINGJIAN_INDEX_SIGNING_KEY
  两个文件挂到本次 Release 与 GitHub latest
官网构建（qingjian-web scripts/sync-releases.mjs）
  原样拷到 static/ → https://qingjian.app/releases.json 与 .sig
客户端（crates/qingjian-update）
  下载两者 → ed25519 验签 → 解析 → 按平台 / CPU / 渠道挑比当前新的最新版 → 写 update.json
```

索引放官网域名而不是直连 GitHub：国内访问 GitHub 不稳，官网是 Cloudflare 上的静态站（非浏览器 User-Agent 实测不被拦）。
签名是对文件字节的分离签名，所以官网必须原样拷贝，不能经 JSON 重排。

## 渠道与版本

- 索引里每个版本的 `channel` 是更新渠道：正式版 `stable`，放给测试者的 `beta`（版本号带 `-beta.<N>`；早期还有 `alpha`）。索引的 `latest` 是最新的正式版。
- 客户端两档：`stable` 只看 `stable`；`beta` 看全部，取版本号最大的，所以测试版用户在正式版出来后会升到正式版。
- 版本按语义化版本比较（`0.1.4-beta.2 < 0.1.4-beta.10 < 0.1.4`）；安装包的版本号在序号后面带短哈希（`0.1.4-beta.2-1a2b3c4`），比较时丢掉。
- 本地开发包（`0.1.3-dev-<哈希>`）不检查。调试用环境变量：`QINGJIAN_UPDATE_VERSION` 顶替当前版本，`QINGJIAN_UPDATE_INDEX` 换索引地址（签名照验）；
  `cargo run -p qingjian-update --example check -- 0.1.2 beta` 手动走一遍。
- 只有带本机安装包（`platform` + `cpu`）的版本才算数：只发了 macOS 的版本不会提示 Windows 用户。

## 调度

壳在已有的每秒定时器里调 `Checker::poll`：开关开着、上次成功超过 24 小时（或换了渠道）、上次尝试超过 1 小时、没有正在查的，才起一个一次性线程去查。
失败（断网、验签不过、格式版本不认识）只记日志。结果落在数据目录的 `update.json`，装上新版后旧结果因为「不比当前新」自然失效。

- macOS 菜单的坑（2026-09-17）：「有新版本」这一行是可点的条目，必须放在「打开日志目录」那一组里。第一版把它放在最后一条分隔线之后、
  夹在「配置文件有错误」与「青简 x.y.z」两个纯展示条目之间，结果 IMK 每次按键后都 `deactivateServer` 再新建控制器，
  第二个字母盖掉第一个、候选框闪；与条目是否隐藏、标题、tag 都无关，挪个位置或去掉 action 就好（对照构建逐个验过）。
- macOS：IMK 进程自己查；菜单里「有新版本 x.y.z…」一行与「关于」页的状态行，状态变了才刷界面。
- Windows：Server 查并写 `update.json`（DLL 不联网）；设置程序的「关于」页读这个文件，「立即检查」在设置程序自己的后台线程里查。
  任务栏「中 / 英」图标的右键菜单在查到新版本时多一项「有新版本，前往下载…」：Server 随 `ModeSync` 下发 `IndicatorState.update_available`，
  点了发 `IndicatorCommand::OpenDownload`，由 Server 打开设置的「关于」页（DLL 可能在 UWP 沙箱里起不了进程）。

## 下载与安装

只在 macOS 与 Windows 的设置程序里（`apps/settings/src/jobs/update_package.rs`、`system/installer.rs`）。菜单里的「有新版本」打开设置的「关于」页（`--page about`）。

- **来源**：索引里每个安装包有 `url`（GitHub）、`mirror_urls`（GitLab 上的同一个包）、`size`、`sha256`。`qingjian_download::PackageDownload` 同时连所有地址，先应答的先用；
  中途断了换下一个地址用 `Range` 从断开处接着下。GitLab 上还没传这个包时答 404，自然落到 GitHub。只用 `https://` 地址。
- **核对**：校验值来自验过签名的索引。边下边算，对上才改成正式文件名；点「安装」时再算一遍，防着放着的文件被换掉。对不上就删。
- **放哪**：缓存目录的 `updates/`，只放一个包，开始下载前清空。没装的包关掉设置后还在，再打开直接是「安装」；不再需要的在打开设置时删掉。
- **macOS**：打开 `.pkg`，用户在「安装器」里走完。`postinstall` 结束旧的设置窗口，再打开新的。
- **Windows**：`ShellExecuteExW` 打开安装包（不用 `runas`，由它自己申请管理员权限，才能以原用户身份重新打开程序），参数 `/SILENT /SUPPRESSMSGBOXES /NORESTART /FROMSETTINGS=1`，只显示进度。安装时会结束设置程序；
  静默安装没有完成页可点，所以带 `/FROMSETTINGS=1` 时安装程序自己以原用户身份起 Server、打开设置。别的静默安装不带它，什么都不打开。
- **装完**：点「安装」时把目标版本号写进 `updates/installing-version`；新版设置打开时发现它等于自己的版本，就停在「关于」页说「已更新到 x.y.z」，并清掉 `updates/`。
- 联网走一遍：`cargo run -p qingjian-update --example check -- 0.4.2 beta <目录>` 只下载核对；
  `QINGJIAN_UPDATE_VERSION=0.4.2 QINGJIAN_UPDATE_PNG=<目录> cargo test -p qingjian-settings update_page -- --ignored` 照用户的点法走到「安装」并存图。

## 签名密钥

`tools/release-sign`：`keygen --out <文件>` 生成密钥对（私钥只写文件），`sign <文件>` 按环境变量里的私钥写 `.sig`，`verify <文件>` 按内置公钥验。
公钥在 `crates/qingjian-update/src/index/signature.rs` 的 `PUBLIC_KEYS`，是个列表：换钥时新旧并列发一两个版本，等旧版本用户都升上来再去掉旧的。
`sign` 会先核对私钥与内置公钥对得上，对不上当场失败；`release.yml` 的门禁在没配私钥时直接失败——签不了名的索引等于所有用户收不到更新。

## 以后

- Android 在 App 里下载并调起系统安装。
- 系统通知里的提示。
- SignPath 要求「向非用户指定的系统发数据」的功能在安装时可关：安装向导里加一个「自动检查更新」勾选项。
