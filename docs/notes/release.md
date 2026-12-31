| `.github/workflows/ci.yml` | push main、PR | `core`（Linux）fmt / clippy / 全 workspace 测试（排除 IMK 壳）；`macos` 编 IMK 壳并跑它的测试；`windows` 编 Server / TSF DLL / Settings 并跑测试；`android` 用样例数据编 debug APK。仓库公开，Actions 不计费 |
| `.github/workflows/audit.yml` | 每周一、Cargo.lock 变动 | `cargo audit`（RustSec 已知漏洞） |
| `.github/dependabot.yml` | 每周一 | Cargo 依赖与钉 commit 的 actions 的更新 PR |# 发版流程

2026-09-07 搭起来的：GitHub Actions 按标签打包、建 Release、生成官网下载页用的 `releases.json`。
这里记怎么发一版、各环节的依赖，以及官网怎么消费产物。

## 一次发版做什么

0.1.4 起各平台共用版本号、共用一个 GitHub Release（标签 `v<版本>`）：同一个版本号、同一份更新日志只出现一次，各平台的安装包都挂在上面。0.3.0 起 Android 也在里面（之前没发过包，版本号从 0.1.0-dev 直接跳到 0.3.0）。

1. 改版本号，把 `-dev` 去掉：`apps/macos/Cargo.toml`（Info.plist 与 pkg 文件名从这里取）、`apps/windows/{server,tsf,settings}/Cargo.toml`（三个一起改，打包读 `server`）、
   `apps/linux/server/Cargo.toml`、`apps/android/core/Cargo.toml`（APK 的 versionName 与 versionCode 从这里算），
   iOS 是 `apps/ios/QingjianIOS.xcodeproj/project.pbxproj` 里的 `MARKETING_VERSION`（两处，不带 `-dev`），
   还有三平台共用的设置程序 `apps/settings/Cargo.toml`（关于页、手动检查更新、系统信息读它自己的版本，带 `-dev` 就当本地开发版不检查更新；门禁会查它），
   然后 `cargo update --workspace --offline` 同步 `Cargo.lock`。改完 `git grep -n '^version = "' apps/*/Cargo.toml apps/*/*/Cargo.toml` 核一遍。
   **发版之间版本号一直带 `-dev`**（Rust nightly / Firefox Nightly 那套）：Cargo.toml 写 `0.1.5-dev`，打包脚本再接上 git 短哈希，
   本地装的、CI 中间构建的都显示 `0.1.5-dev-1a2b3c4`（工作区有改动加 `+`），测试时一眼知道装的是哪个提交；版本号干净的一定是线上包；带 `-dev` 的标签 CI 直接拒绝。测试版不改这里的版本号，见下面「测试版」。
   pkg 的 `--version`、Inno 的 `VersionInfoVersion` 只认数字点号，`bundle.sh` / `build.ps1` 去掉后缀再传，文件名保留完整版本。
2. `CHANGELOG.md` 顶上那一节把「未发布」换成日期：`## <版本> · <日期> · <渠道>`，一行一条、面向用户的措辞，写法见下面「更新日志的写法」；
   定稿后跑 `python3 tools/release/releases_json.py --check`，有警告先改掉。
   渠道是**更新渠道**：正式版标 `stable`、版本号干净（`0.1.4`）；测试版的日志单独写在 `docs/changelog/`，渠道标 `beta`（见下面「测试版」）。
   「产品还在测试期」由 0.x 的版本号表达，不占渠道字段；0.1.2 及更早的条目标的 `beta` 是旧含义，不回改。
   **更新日志手写，不由提交自动生成**：发版前按上个标签以来的 `git log` 起草几条，人审一遍再定稿。
   标题下可以写一行 `网盘：[夸克网盘](链接)`（GitHub 下载不方便的用户用）：它不算更新条目，Release 说明把它放在最前面，`releases.json` 单独输出成 `mirrors`，官网显示成按钮。
   网盘文件在 CI 跑完后手动上传。
3. 提交，打注释标签并推：`git tag -a v0.1.4 -m "青简 0.1.4" && git push origin main v0.1.4`。
4. 标签推出去之后，给历代配置回归测试补一份这一版的模板：`python3 crates/qingjian-platform/tests/config_history/extract.py v<版本> v<版本>`，
   新文件随下一个提交进库（`tests/config_history.rs` 要求以后的版本都读得进它）。
5. CI 跑完、GitHub Release 转正后，`tools/release/gitee-release.sh v<版本>` 在 Gitee 镜像上建同名发行版（官网下载页有它的链接）：
   标题、说明、预发布照搬 GitHub Release，不传安装包。要对 Gitee 仓库有推送权限的 `GITEE_TOKEN`；标签由镜像同步过去，还没到就先在 Gitee 仓库页点同步。
   测试版与正式版都要把安装包传到 GitLab 的同名发行版（`glab release create <标签> --use-package-registry <附件…>`，标签先推过去）：
   设置里「下载更新」同时连 GitHub 与 GitLab，`releases.json` 的 `mirror_urls` 指着 `packages/generic/qingjian/<标签>/<文件名>`，没传就只能走 GitHub。
6. 紧接一个普通提交把版本号改成下一个开发版（`0.1.5-dev`），再跑 `python3 tools/release/rotate_changelog.py --next 0.1.5`：
   CHANGELOG 顶上加 `## 0.1.5 · 未发布 · stable`，上一版挪进 `docs/changelog/<版本>.md`，`CHANGELOG.md` 只留未发布与刚发的这一版；-dev 版本永远没有标签与 Release。

`release.yml` 的流程：

- `prepare`（`ubuntu-26.04`）：门禁（要打的平台版本号都与标签一致、不带 `-dev`，测试版的要求见「测试版」；标签在 main 上、配了索引签名密钥与 macOS 签名公证的七个 Secrets）→ 用 CHANGELOG 那一节加各平台未签名提示建**草稿** Release。
- `macos`（`macos-26`）、`windows`（`windows-latest`）、`android`（`ubuntu-26.04`）并行：下载产品数据 → 打包 → `tools/release/upload-build.sh` 把安装包和
  这个平台的 `SHA256SUMS-<平台>`、`build-info-<平台>.json` 片段传到草稿上。
- `linux-packages`（`ubuntu-26.04`）与它们并行：在容器里打 deb / rpm（`apps/linux/packaging/build.sh`，含设置程序，见 [linux-packaging.md](linux-packaging.md)），在 Debian 13、Ubuntu 26.04、Fedora 42 的干净容器里装一遍自检，
  再同样传到草稿上（片段名 `linux-packages`）。它们不进 `releases.json`：每种格式两个包，检查更新与官网下载页按 AppImage 认 Linux。
- `linux-appimage`（`ubuntu-26.04`）也并行：`apps/linux/appimage/build.sh` 在 Debian 13 容器里打 AppImage（见 [linux-appimage.md](linux-appimage.md)），
  `test/test.sh` 在 Debian 13 容器里装、打字比对，Ubuntu 24.04（Fcitx5 5.1.7）应拒装，再传到草稿上（片段名 `linux-appimage`）。
  它进 `releases.json`，官网 Linux 的下载按钮直接给它；Linux 不再另发 tar.gz 预编译包。
- `publish`：要打的平台都成功才跑，`tools/release/finish-release.sh` 把片段合成一份 `SHA256SUMS` 与 `build-info.json`（各平台构建机记在 `platforms` 里）、删掉片段、草稿转正
  → `publish-releases-json.sh` 生成并签名 `releases.json` → `bump-website.sh` 触发官网构建。
  任何平台失败，Release 就停在草稿、用户看不到；修好后删掉草稿与标签重推，或在 Actions 页重跑失败的 job。

**单平台补丁**（只修一个平台的急事）：只改那个平台的版本号（连同 `apps/settings/Cargo.toml`，设置程序随每个平台的包一起发），打 `macos-v<版本>` / `windows-v<版本>` / `linux-v<版本>` / `android-v<版本>`，同一套流程只打那一个平台，Release 标题带平台名。

发版后 GitHub Release 上有：`qingjian-<版本>-macos-arm64.pkg`、`-macos-x86_64.pkg`、`-windows-x86_64-setup.exe`、`-android-arm64.apk`、`-linux-x86_64.AppImage`，deb / rpm 各两个（`qingjian-<版本>-linux-x86_64.deb`、`qingjian-fcitx5-<版本>-linux-x86_64.deb`，rpm 同样），`SHA256SUMS`、`build-info.json`、`releases.json` 与 `.sig`。

官网由 Cloudflare Workers Builds 按官网仓库的提交自动构建，没有可调用的构建钩子，所以主仓库靠**往官网仓库推一个小提交**来触发：
`tools/release/bump-website.sh` 把版本标签与文档提交号写进官网的 `src/content/upstream.json` 并提交推送（提交者 qingjian-ci）。
配了 `QINGJIAN_WEB_TOKEN`（对 qingjian-web 有 Contents: read and write 的 fine-grained PAT）release.yml 末尾自动做；
官网文档只随正式版更新（`docs/user/` 平时改动不推官网，免得文档领先于用户装到的版本）。没配就在官网仓库随便提交一次（或本地跑这个脚本）。
官网构建时才拉最新 Release 的 `releases.json` 与主仓库 `docs/user`，所以提交内容本身不重要，`upstream.json` 只是留个记录、顺便让文档按记下的提交号拉（版本对得上）。

Rust 工具链由 `rust-toolchain.toml` 钉版本（现在 1.100.0），各 workflow 里 `dtolnay/rust-toolchain` 的 `toolchain:` 输入写同一个号；升级 Rust 时一起改。

## 测试版

正式版之前放给测试者的包，全平台或单平台都行。先写这一版的更新日志 `docs/changelog/0.4.3-beta.1.md` 并合进 main，再在 main 的提交上打标签，标签说明从日志生成：

```sh
python3 tools/release/releases_json.py --check
python3 tools/release/releases_json.py --notes-for 0.4.3-beta.1 | git tag -a v0.4.3-beta.1 --cleanup=whitespace -F -
git push origin v0.4.3-beta.1
```

- **版本号**：`<下一个正式版>-beta.<N>`，N 从 1 往后加，全平台与单平台共用一套序号、不重复用；到下一个正式版重新从 1 数。检查更新按 N 比新旧。
- **单平台**：`macos-v` / `windows-v` / `linux-v` / `android-v` 加版本号，如 `windows-v0.4.3-beta.2`，只打那一个平台。
- **不改版本号**：仓库里一直是 `0.4.3-dev`，各平台 job 用 `tools/release/stamp_version.py` 临时把版本号写进 `Cargo.toml` 与 `Cargo.lock`。
- **短哈希**：打包脚本自动接上，安装包叫 `qingjian-0.4.3-beta.1-1a2b3c4-<平台>-<cpu>…`，「关于」页同样带；标签与 `releases.json` 里的版本号不带。
- **更新日志**：每个测试版一个文件，标题写 `## 0.4.3-beta.1 · <日期> · beta`，写法与正式版相同，只写相对上一个版本（含测试版）的变化，想让人重点试的写在那一条里。`CHANGELOG.md` 不写测试版。
  `releases.json` 的更新日志取这个文件，没有文件时取 Release 说明。标签说明成为 Release 说明的开头，后面自动接上个版本标签以来的提交列表（`tools/release/beta-notes.sh`）。不带说明的标签会被拒绝。
- **门禁**：除正式版那几条外，仓库里的版本号要是对应的 `-dev`，这个提交在 main 上的 `ci.yml` 要已经通过。CI 还在跑就等它跑完，再重跑 `prepare`。
- **发到哪**：GitHub 预发布，不抢 latest；进 `releases.json`，只有把更新渠道切到「测试版」的用户收到提示。官网会重新构建，用户文档仍停在上一个正式版。
- 没合并的 PR 不走这条（会用上签名密钥），在本机或测试机上打包。

## 各平台的特别之处

- **Windows**：没有代码签名证书时 workflow 设 `QINGJIAN_UIACCESS=0`：没签名的 exe 带 uiAccess=true 起不来。
  代价是候选窗在任务栏搜索 / 设置这类 UWP 宿主里可能被盖住，用户文档与 CHANGELOG 已列为已知问题。
  Certum 开源证书办下来后：在 `build.ps1` 加 signtool 一步（`sign-local.ps1` 是本机自签的参考），workflow 去掉那个环境变量；SmartScreen 对无签名安装包的拦截也一并消失。
  Inno Setup 钉 7.1.0（与开发机同版本、钉死 GitHub Release 上的安装程序与哈希）。
- **Linux**：`apps/linux/scripts/package.sh` 打的包里是编好的 Server、设置程序与 Fcitx5 插件、产品数据压缩包、`install.sh` / `uninstall.sh` / `files.py`，按仓库相对路径放，
  安装与源码安装走同一份清单与校验；打完先装进临时目录冒烟测试（文件齐、校验过、`ldd` 无缺库）再上传。
  插件链接构建机的 Fcitx5（`build-info.json` 的 `platforms.linux.runner` 记了版本），所以只承诺 Ubuntu 26.04，其他发行版走源码安装。
- **Android**：runner 自带 SDK 与 JDK，job 里按 `app/build.gradle.kts` 的 `ndkVersion` 装 NDK、装 cargo-ndk，`./gradlew assembleRelease` 带产品数据出 arm64 APK，
  签名用 Secrets 里的密钥库（见下文「签名与公证」），`apksigner verify` 过了才上传。只出 APK，不进应用商店；Android 宿主应用的「关于」页会读签过名的 `releases.json` 检查新版本（支持正式版 / 测试版渠道，点下载跳浏览器打开 APK 或镜像链接），官网下载页目前跳过 `android`。
- **官网**：安装包按文件名识别平台（`ASSET_KINDS`），下载页按访问者平台取「有该平台安装包的最新版本」（`latestFor`）；0.1.3 及更早按平台分开的 Release 照样识别，同版本号合在一条里。

## 提交前检查与 CI

本地 `git config core.hooksPath .githooks` 启用一次后，每次提交前 `.githooks/pre-commit` 先拒绝装饰性分隔注释（`// ====` / `// ────`，只做视觉分组不带「为什么」），再跑 `cargo fmt --check` 与 `cargo clippy -D warnings`（含 IMK 外壳，增量几十秒）；
`.githooks/pre-push` 在推之前跑全 workspace 测试。外部 PR 走同一套 `ci.yml`，不过不合。

供应链：workflow 里的 actions 一律钉到 commit（注释写对应标签），`.github/dependabot.yml` 每周一提 Cargo 与 actions 的更新 PR；`audit.yml` 每周与 Cargo.lock 变动时跑 `cargo audit`；
cargo 命令全 `--locked`（含 `bundle.sh` 与 `build.ps1`）。普通 CI 只有 `contents: read`，checkout 不留凭据；release 的 secrets 不放顶层 env，只注入用它的那一步。

发版门禁（`release.yml` 第一步）：要打的平台随包程序的版本号都与标签一致且不带 `-dev`（macOS 壳、Windows 的 Server / TSF / 设置、Linux 的 Server、Android 的 core，以及共用的 `apps/settings`）；标签指向的提交必须在 `main` 上（`git merge-base --is-ancestor`）；产品数据下载后按 `data` Release 的 `SHA256SUMS` 校验，摘要写进 `build-info.json` 的 `data_sha256`。
**正式版前还欠**：产品数据改成不可变 tag 并在仓库里锁定版本（现在滚动覆盖，同一源码 tag 重跑可能拿到不同数据）、安装包内容验证（词库 / 模型 / 许可齐不齐、签名校验）。

## 几个 workflow

| 文件 | 触发 | 做什么 |
|---|---|---|
| `.github/workflows/ci.yml` | push main、PR | Linux 上 `cargo fmt --check` / clippy / test，排除 `qingjian-macos`（IMK 外壳只能在 macOS 编译，macOS runner 计费是 Linux 的 10 倍） |
| `.github/workflows/clipboard-release.yml` | 推 `clipboard-v*` 标签 | 打青简剪贴板的独立安装包，发到 qingjian-clipboard 的 Release（见下文「青简剪贴板」） |
| `.github/workflows/release.yml` | 推 `v*`（全部平台）或 `macos-v*` / `windows-v*` / `linux-v*` / `android-v*`（单平台）标签，正式版与 `-beta.<N>` 测试版都是它 | `prepare` 门禁并建草稿 Release → `macos` / `windows` / `linux-packages` / `linux-appimage` / `android` 并行打包上传 → `publish` 合并摘要、转正、生成 `releases.json`、触发官网构建（见上文） |

## 产品数据从哪来

语言模型、模型与词库都不在 git 里，发在两个数据仓库的 Release 上，主仓库用锁文件钉住标签与 SHA-256，
跟用到新数据的代码同一个提交进去：checkout 哪个提交就拿到它对应的那版数据，离线自编译的人不会因为我们改了数据而编出坏包。

- 随包模型（桌面端「含章·章句」完整版 `zhangju-full.qjm`、安卓端轻量版 `zhangju-lite.qjm`、Linux 版随包的含章·通变）在模型仓库 [qingjian-models](https://github.com/qingjian-team/qingjian-models) 发版（`hanzhang-zhangju-full-v1.0.0`、`hanzhang-zhangju-lite-v1.0.0`、`hanzhang-tongbian-v1.0.0`，打包与标签约定见那边的 `docs/maintaining.md`），
  `tools/release/models.lock` 钉住每个的标签、压缩包 SHA-256、安装路径与适用平台。`tools/release/models-fetch.py` 按 `manifest.json` 逐块下载、拼回后按锁文件核对，
  解出模型文件放到锁文件写的位置（`data/generated/zhangju-full.qjm`、`data/generated/zhangju-lite.qjm`、`data/models/hanzhang-tongbian/`；压缩包缓存在 `target/release-data/models/`，支持 `--platform` 只拉取指定平台）。
  语言模型重训打包（`dict-convert pack trigram` 打成 `.qjm`）或神经模型重训（`tools/release/pack-model.sh` 打成 `.qjm`）之后，在模型仓库发新版本，再改 `models.lock` 提交。
- 随包词库（基础词库、成语词库、英文词表、英语与中文释义表、越南语词表与越南语→中文对照）与码表（五笔、笔画）在词库仓库 [qingjian-dicts](https://github.com/qingjian-team/qingjian-dicts) 发版，
  `tools/release/dicts.lock` 钉住每本的标签与 `.qjz` 的 SHA-256。`tools/release/dicts-fetch.py` 核对后解成 `.qj` 放进 `data/generated/`（`.qjz` 缓存在 `target/release-data/dicts/`）。
  词库仓库发了新版或改了随包哪几本，跑 `dicts-fetch.py --update` 按它的 `index.json` 重写锁文件，提交（`chore(data): 随包词库 …`）；
  换了随包词库的文件名还要同步 `qingjian.iss`、`build.ps1`、安卓的 `build.gradle.kts` 和各壳加载的路径。别的词库与释义表不随包，在设置里下载。
- 两个脚本都是 Gitee 与 GitHub 同时请求、先回来的用（共用 `tools/release/mirror.py`）。`tools/release/data-fetch.sh` 依次调它们，
  `release.yml` 各平台的 job、mac 的 `bundle.sh` 与离线自编译都走它，Windows 的 `build.ps1` 直接调这两个脚本；已下过的只核对，`--verify` 不联网只核对。
  随包语言模型与含章·通变的摘要记进 `build-info.json`（`lm_sha256` / `p2c_model_sha256`）。文件缺失或哈希不符时打包失败，不会静默地发出错数据的包。

2026-11-10 之前语言模型与含章·通变装在主仓库的 `data-vN` 预发布 Release 里（`data.lock` 钉住，最后一版 `data-v10`），已停用；
2026-09-16 之前用的是滚动覆盖的 `data` Release，已冻结不再更新。

## 版本索引的签名

软件内「检查更新」只认签过名的 `releases.json`（设计见 `docs/design/update.md`）。`publish-releases-json.sh` 生成索引后用 `tools/release-sign` 签出 `releases.json.sig`，
两个文件一起挂到本次 Release 与 GitHub latest；官网构建时原样拷到 `https://qingjian.app/releases.json` 与 `.sig`。

- 私钥是仓库 Secret `QINGJIAN_INDEX_SIGNING_KEY`（base64 的 32 字节）；没配时 `release.yml` 的门禁直接失败。维护者本机留一份在 `~/.config/qingjian/index-signing.key`（不进仓库）。
- 换钥：`cargo run -p qingjian-release-sign -- keygen --out <新文件>`，把打印的公钥加进 `crates/qingjian-update/src/index/signature.rs` 的 `PUBLIC_KEYS`（新旧并列），
  发一两个版本后再换 Secret、去掉旧公钥。直接换 Secret 会让所有已装版本收不到更新。
- 改了 CHANGELOG 后用 `publish-releases-json.sh` 重刷索引同样要带这个环境变量。

## 签名与公证

macOS 的包由 CI 签名、公证、钉票据，用户下载双击即装。仓库 Secrets 里要有 `release.yml` 头部注释列的七个值（.p12 与 .p8 都 base64），缺一个门禁就停下：
没签名的包会被系统拦下，已装的用户升级后辅助功能授权也会失效。`bundle.sh` 本身通过 `QINGJIAN_SIGN_IDENTITY` /
`QINGJIAN_INSTALLER_IDENTITY` / `QINGJIAN_NOTARY_PROFILE` 三个环境变量工作，本机有证书也能这样打。

**Android**：APK 必须签名才装得上，`release.yml` 的 android job 没配密钥库就失败。密钥库只生成一次，**丢了或换了，已装的用户就不能覆盖升级**（只能卸载重装、丢掉学习数据），
本机与密码管理器各留一份备份。生成与配置：

```sh
keytool -genkeypair -v -keystore qingjian-release.jks -alias qingjian -keyalg RSA -keysize 4096 -validity 36500 -dname "CN=Qingjian"
base64 -i qingjian-release.jks | gh secret set QINGJIAN_ANDROID_KEYSTORE
gh secret set QINGJIAN_ANDROID_KEYSTORE_PASSWORD   # 下面三个按提示粘贴
gh secret set QINGJIAN_ANDROID_KEY_ALIAS           # qingjian
gh secret set QINGJIAN_ANDROID_KEY_PASSWORD
```

本机打签名包：把这四个值设成同名环境变量（`QINGJIAN_ANDROID_KEYSTORE` 写 .jks 的路径）再 `./gradlew assembleRelease`；没设时出未签名的 `app-release-unsigned.apk`。

## 更新日志的写法

`CHANGELOG.md` 只留未发布的那一节与最近发布的一版，更早的每版一个文件放 `docs/changelog/<版本>.md`，文件内容就是原来那一节（标题行起），
文件名与标题里的版本号一致。`releases_json.py` 两处合起来读，同一个版本出现两次直接报错；文件列表按字典序排，不代表版本先后，排序一律按标题。
`docs/changelog/` 不在 `docs/user/` 下，官网文档页不会收它。

官网下载页（官网仓库 `src/lib/release-notes.ts` 的 `groupNotes`）按条目的写法分块，认不出的写法落进「新功能与改进」，不会出错：

| 写法 | 官网放到 |
|---|---|
| `**标题**：正文`，只有开头一段加粗 | 重点更新卡片，加粗部分当标题 |
| `**标题**（Windows、macOS）：正文` | 重点卡片，括号里的平台显示成小字 |
| `Windows：` `macOS：` `Linux：` `Android：` 开头 | 各平台对应那一栏，前缀去掉 |
| `修：A；B；C` | 问题修复，按全角「；」拆开 |
| `**已知问题：…**`、`**已知问题（Windows）：…**` | 已知问题 |
| `本版社区贡献：@login（贡献内容）、@login` | 贡献者头像，悬停显示括号里的内容 |
| 其他（含 `双拼：` `五笔：` 这类按功能分的前缀） | 新功能与改进 |

- 加粗只用来标重点，每版两三条、排在最前；条目中间不加粗。
- 平台前缀只用这四个英文名加全角冒号；涉及几个平台的不加前缀，句末括号注明「（Windows、Android）」。0.3.4 及更早有写成「安卓：」的，官网仍认，新条目不再这么写。
- 正文只用一层 `- ` 列表，一条一行；节里其他非空行（除「网盘：」）哪里都不会出现。
- `releases_json.py --check` 检查全部版本、`--notes-for` 检查要发的那一版：非条目行、不规范的平台前缀、中间加粗、半角「修:」都打警告，不拦发版。

## releases.json：官网下载页的数据源

`tools/release/releases_json.py` 从 `CHANGELOG.md` 与 `docs/changelog/`（日期、渠道、更新日志）、GitHub Releases API（附件、地址、大小）
与每次发布的 `SHA256SUMS` / `build-info.json`（每个包的 sha256、提交哈希、构建时间、工具链）生成，挂在每个版本的 Release 上；官网固定取
`https://github.com/<repo>/releases/latest/download/releases.json`（仓库私有期间要带令牌走 API 下载附件）。

结构对应官网 `src/lib/releases.ts` 里的 `Release` / `Asset` 类型：

```json
{
  "schema_version": 1,
  "generated": "2026-09-07T12:00:00Z",
  "repository": "owner/qingjian",
  "latest": "0.1.3",
  "releases": [
    {
      "version": "0.1.3",
      "date": "2026-09-18",
      "channel": "stable",
      "notes": ["整句输入：……", "候选旁有词性和译词……"],
      "mirrors": [{ "name": "夸克网盘", "url": "https://pan.quark.cn/s/…" }],
      "commit": "869ad00…（40 位）",
      "built_at": "2026-09-07T08:38:12Z",
      "toolchain": "rustc 1.100.0 (0ef1bc386 2026-11-09)",
      "assets": [
        { "platform": "macos", "arch": "Apple Silicon", "cpu": "arm64", "file": "qingjian-0.1.3-macos-arm64.pkg",
          "url": "https://github.com/owner/qingjian/releases/download/macos-v0.1.3/qingjian-0.1.3-macos-arm64.pkg",
          "size": 35989277, "sha256": "…" },
        { "platform": "macos", "arch": "Intel", "cpu": "x86_64", "file": "qingjian-0.1.3-macos-x86_64.pkg", "url": "…", "size": 36172871, "sha256": "…" }
      ]
    }
  ]
}
```

- `releases` 从新到旧，`latest` 是第一条的版本号；官网「当前版本」取它，历史版本列表就是整个数组。
- `channel` 是 `alpha` / `beta` / `rc` / `stable`，显示成什么字由官网定；`commit` / `built_at` / `sha256` 给用户核对下载的包，下载页应显示 sha256 与提交短哈希。
- 安装包文件名固定为 `qingjian-<版本>-<平台>-<cpu>[-setup].<扩展名>`（全小写，AppImage、deb、rpm 也照这个，deb / rpm 的 fcitx5 插件包是 `qingjian-fcitx5-…`；平台 `macos` / `windows` / `linux` / `android`，cpu `arm64` / `x86_64`，2026-09-17 定，
  包管理器的地址模板与检查更新都靠它稳定）。平台与架构由文件名判定（`ASSET_KINDS`，同时认 0.1.2 及更早的 `Qingjian-<版本>-arm64.pkg` / `-Setup.exe` 旧名），
  `arch` 给人看（Apple Silicon / Intel / x64），`cpu` 给程序比对。
- `schema_version` 现在是 1：只加字段不用动，改了已有字段的含义或结构才加一。
- `mirrors` 来自 CHANGELOG 那一节的「网盘：」行，没有就是空数组；官网在下载按钮旁单独显示。
- `SHA256SUMS` 与 `releases.json` 自己不列进 `assets`。
- 官网构建时由 `scripts/sync-releases.mjs` 下载这个文件；本地开发时还会把 `CHANGELOG.md` 里未发布的那一节合进去预览。

## 青简剪贴板

剪贴板单独发版，版本号与输入法无关（`apps/clipboard/Cargo.toml`，从 0.1.0 起），源码留在这个仓库，安装包与 issue 在 [qingjian-team/qingjian-clipboard](https://github.com/qingjian-team/qingjian-clipboard)。
输入法的安装包照常内置一份（缺省关闭），独立安装包给只要剪贴板的人：
- Windows：按用户装、不要管理员，见 `apps/clipboard/installer/clipboard.iss`。
- macOS：`QingjianClipboard.app` 压成 zip，Apple Silicon 与 Intel 各一个，用户解压后拖进「应用程序」。和输入法包里那份是同一个 bundle id、同一套 `assemble.sh` 装出来的；两份不会同时跑（单实例锁），单独装的那份在菜单栏菜单里多一个「开机启动」（系统登录项）。

1. `apps/clipboard/Cargo.toml` 去掉 `-dev`，`cargo update --workspace --offline`；`apps/clipboard/CHANGELOG.md` 顶上那节的「未发布」换成日期。
2. 提交、合进 main 后打注释标签并推：`git tag -a clipboard-v0.1.0 -m "青简剪贴板 0.1.0" && git push origin main clipboard-v0.1.0`。
3. `clipboard-release.yml`：`gate` 过门禁（版本号 = 标签、不带 `-dev`、标签在 main 上）后在 qingjian-clipboard 建 `v<版本>` 的**草稿** Release，说明取自 CHANGELOG 那节，附两个平台的未签名提示与源码提交；
   `windows`、`macos` 并行打包传到草稿上；两边都成功 `publish` 才补上 `SHA256SUMS`、转正。任何一边失败就停在草稿，修好后删掉草稿与标签重推，或重跑失败的 job。
   跨仓库发布要 Secret `QINGJIAN_CLIPBOARD_TOKEN`（fine-grained PAT，对 qingjian-clipboard 有 Contents: read and write），没配门禁直接失败。
4. 紧接一个提交把版本号改成下一个 `-dev`，CHANGELOG 顶上加新的「未发布」节。

本机打包：
- Windows：`powershell -ExecutionPolicy Bypass -File apps\clipboard\installer\build.ps1`，成品在 `target\installer\qingjian-clipboard-<版本>-windows-x86_64-setup.exe`。
- macOS：`apps/clipboard/macos/build.sh`（`QINGJIAN_TARGET=x86_64-apple-darwin` 打 Intel；设 `QINGJIAN_SIGN_IDENTITY` 用 Developer ID 签并验签，再设 `QINGJIAN_NOTARY_PROFILE` 提交公证并将票据钉进 `.app` 后重打 zip；`clipboard-release.yml` 共用 `release.yml` 的 macOS 签名与公证 Secrets），成品在 `target/installer/qingjian-clipboard-<版本>-macos-<arm64|x86_64>.zip`。
剪贴板的标签不进 `release.yml`（它只认 `v*` 与各平台前缀），也不进 `releases.json`：输入法的检查更新与官网下载页不认它。

## 本机打包

`apps/macos/scripts/bundle.sh --pkg` 打本机架构；`QINGJIAN_TARGET=x86_64-apple-darwin` 交叉编译 Intel 包（要先 `rustup target add`，
本机不需要时不必装，CI 上两个都打）。成品在 `target/pkg/qingjian-<版本>-macos-<arch>.pkg`，每个架构一个工作目录，连着打互不覆盖。
