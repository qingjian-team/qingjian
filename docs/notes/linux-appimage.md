# Linux AppImage

一个文件装下 Server、设置程序、Fcitx5 插件与产品数据，下载、加执行权限、运行一次就能用，不用编译也不用 root。
脚本在 `apps/linux/appimage/`：`build.sh` 打包，`AppRun` 是包的入口，`test/test.sh` 在各发行版的容器里实测。发版时由 `release.yml` 的 `linux-appimage` job 打包并跑 Debian 13 与 Ubuntu 24.04 两项实测。用户怎么装见 [user/platforms/linux.md](../user/platforms/linux.md#AppImage)。

## 输入法为什么不能「双击就跑」

AppImage 的思路是程序留在包里、运行时挂载，什么都不装。输入法的两半不一样：

- **Server 与设置程序**是独立进程，从挂载点里跑没问题（资源按 exe 上两级的 `share/qingjian/resources` 找，包里照 `usr/` 布局放，代码不用改）。
- **Fcitx5 插件**要被宿主的 Fcitx5 进程 `dlopen`，而 AppImage 每次挂载的位置都不同、退出就卸掉。所以必须拷到磁盘上。

于是 `AppRun install` 做四件事，全在用户目录，并把写过的文件记进 `~/.local/share/qingjian-appimage/installed`，`uninstall` 照单删：

| 文件 | 作用 |
|---|---|
| `~/.local/share/qingjian-appimage/qingjian.so` | 插件的拷贝；不放 `~/.local/share/qingjian`，那是学习数据 |
| `~/.local/share/fcitx5/{addon,inputmethod}/qingjian.conf` | `Library=` 指向上面那份拷贝 |
| `~/.config/autostart/qingjian-server.desktop` | 登录时 `"<AppImage 路径>" server`；XDG 自启，各桌面都认，不依赖 systemd 用户会话 |
| `~/.local/share/applications/qingjian-settings.desktop` | 菜单里的「青简设置」，`"<AppImage 路径>" settings` |
| `~/.local/share/gnome-shell/extensions/qingjian@qingjian.local/` | GNOME Shell 50 Wayland 的候选窗桥接扩展；GNOME 会话中安装时启用 |
| 同一扩展目录下的 `install-manifest.json` | 记录扩展 UUID、AppImage 版本、构建提交、安装时间、来源和路径 |

另拷 hicolor 图标（同名的已经在、又不是上次自己装的就不动）。装完立刻在后台起 Server，等它的进程真出现了才返回（不等的话紧接着的 `uninstall` 会漏停它），不用重新登录。

安装 AppImage 时，先检查 `/usr/share/gnome-shell/extensions/qingjian@qingjian.local`。只有该目录的 `metadata.json` UUID 确认为青简时才删除；无法确认归属就保留目录并中止安装。普通用户没有删除权限时，安装器会打印 `sudo rm -rf` 命令。安装完成后会检查用户目录中的扩展文件和 UUID，并显示 AppImage 版本、构建提交及 `gnome-extensions info` 状态。扩展升级后要注销当前桌面会话再登录，才能确认 GNOME Shell 已切到用户目录中的新版本。

- **挪动 AppImage 文件后要再 `install` 一次**：自启项与菜单项写的是它的绝对路径。重装时上次记下的文件（含图标）仍算自己的，照样覆盖并记下，否则卸载会把图标留下、之后的源码安装拒绝覆盖（虚拟机实测抓到的）。
- **同一路径换成新版本**：`server` 每次启动先比对包里的插件与拷出去的那份，不同就换掉，并提示重启 Fcitx5。
- **与其他装法共存**：上面几个文件第一行写着标记；同名文件没有标记（源码安装、发行包装的）就拒装，并提示先卸载那一份。
  只认「exe 旁边有 `AppRun`」的 Server 进程才会被停，源码装的那份不碰。
- Fcitx5 的 `addon` 配置是 INI，`#` 开头的行是注释，标记行不影响解析。

Fcitx5 插件静态链接 `qingjian-render-ffi`，把 Server 帧送入 `qingjian-render`，并按主题、字体、字号、字重绘制候选位图。X11/XWayland 后端由 XCB 承载，GNOME Shell 50 Wayland 通过用户扩展与受控 D-Bus 协议提交 memfd 位图、几何和点击区域。未能连接到自绘后端时回到 Fcitx5 默认面板。GNOME 扩展目前限定 Shell 50，AppImage 的现有虚拟机与容器验收尚未覆盖 GNOME 真会话。

## 构建环境与能跑在哪

构建与容器测试默认用 Docker，找不到 Docker 时用 Podman。可以显式指定 Podman，构建时保留宿主用户的 UID / GID。无 root 的 Podman 会话可先跑 Debian 13 的解包测试，用 Xvfb 和真实 Fcitx5 检查安装、输入和卸载。

```sh
tools/release/data-fetch.sh --platform linux
CONTAINER_ENGINE=podman apps/linux/appimage/build.sh
CONTAINER_ENGINE=podman apps/linux/appimage/test/test.sh "" debian13-extract
```

插件用到 Fcitx5 5.1.8 的接口（#90 定的下限），宿主 Fcitx5 低于它就加载不了，AppImage 改变不了这一点。所以构建环境选「Fcitx5 ≥ 5.1.8 的发行版里 glibc 最老的」：**Debian 13**（Fcitx5 5.1.12、glibc 2.41），见 `apps/linux/appimage/Dockerfile`。

| 要求 | 来自 | 不满足时 |
|---|---|---|
| glibc ≥ 2.41 | 在 Debian 13 上编 | `install` 报「要 glibc 2.41 及以上」（Ubuntu 22.04 实测） |
| Fcitx5 ≥ 5.1.8 | 插件的 API 下限 | `install` 报 Fcitx5 版本太旧（Ubuntu 24.04 的 5.1.7 实测） |
| OpenSSL 3（`libssl.so.3`） | 云联想的 TLS | 用宿主的，不打进包：CA 证书与配置的路径各发行版不同 |
| FUSE（`fusermount3`） | type2 runtime | 没有就 `APPIMAGE_EXTRACT_AND_RUN=1`（解到临时目录再跑，实测可用） |

按这两条，Debian 13、Ubuntu 25.04 及以后、Fedora 42 及以后、Arch 都满足；实测过的是 Debian 13、Ubuntu 26.04、Fedora 44 与 Arch（见下）。
插件只依赖宿主的 `libFcitx5Core.so.7` / `libFcitx5Utils.so.2` / `libFcitx5Config.so.6` 与 libstdc++，这些都不打进包（打进去反而会和 Fcitx5 进程里已加载的那份冲突）。

runtime 用 AppImage 官方的 type2 runtime（静态链接，宿主不用装 libfuse2），版本与 SHA256 钉在 `build.sh` 里；
换版本时下载 `runtime-x86_64`、`.sig` 与 `signing-pubkey.asc`，`gpg --verify` 过了再改（主密钥指纹 `570C 77AC EA40 C0F1 B758 902C BF96 CCA5 6490 F695`）。
squashfs 由 `mksquashfs`（zstd）直接打，再接在 runtime 后面，不依赖只有 continuous 版的 appimagetool。产品数据照源码安装那样经 `files.py` 按 `dicts.lock` / `models.lock` 校验后放进包。

## 实测

`apps/linux/appimage/test/test.sh` 每个发行版一个容器，装真的 Fcitx5、Mousepad（GTK3）、Xvfb 与 FUSE，以普通用户跑 `test/guest.sh`：

1. 把 AppImage 放到带空格与中文的路径（`~/Applications/青简 测试/`），`--version`、`install`；
2. 先用错误 UUID 与只读目录验证旧系统扩展的保留和权限提示，再安装确认属于青简的系统扩展并检查它已被清理；检查用户扩展安装清单中的 UUID、版本、构建提交、时间、来源与路径；
3. 检查装出的文件、`Library=` 指的插件在、两个 `.desktop` 过 `desktop-file-validate`；
4. 确认 `install` 起了 Server，停掉后**照自启项的 `Exec=` 原样再起一次**（引号与转义错了登录时就起不来）；
5. Xvfb + `dbus-run-session` 里起 Fcitx5（profile 里只放键盘与青简）、开 Mousepad，xdotool 打字，全选复制读剪贴板比对；
6. 设置程序 `--png` 截图（只验能从 AppImage 起来、画得出页面）；
7. 重装一次再 `uninstall`，确认文件（含扩展安装清单与图标）删了、Server 停了、用户数据还在。

真桌面的整套场景（重启后靠登录自启打字、插件同步、卸载后再重启）由 `tools/verify/linux/appimage.sh` 在 Linux 虚拟机里跑，见 [testing.md](testing.md)。

拒装的两组（Ubuntu 24.04、22.04）只验提示对不对。

在 Ubuntu 宿主上跑容器测试有个坑：宿主的 AppArmor 按路径给 `/usr/bin/fusermount3` 套配置，容器里别家发行版的 fusermount3 也被套上；
Debian 13 的 fusermount3 3.17 要 `dac_override`，被拦下后普通用户挂不上 AppImage（内核日志里是 `apparmor="DENIED" … capname="dac_override"`）。
真机上不会遇到（别家没有这份配置，Ubuntu 自己的 fusermount3 与配置配套），测试镜像里把它挪个位置、原处留符号链接绕开。

### 2026-12-28 的 Podman 验证

用无 root 的 Podman 5.7.0 在 Debian 13 构建开发版 AppImage。FUSE 挂载与解包运行两组都通过安装、登录自启命令、Mousepad 打字 4/4、设置截图和卸载。另在 Xvfb 与 xcompmgr 下用 Fcitx5 5.1.12 打 `nihao`，读取候选窗像素，确认从青简绿的白底切到自定义主题指定的底色，空格仍上屏「你好」。容器验证了 GNOME 扩展文件随包安装和卸载，Shell 50 原生 Wayland 展示仍待桌面验收。

在 Ubuntu 26.04 的隔离 GNOME Shell 50.1 会话中，使用同一 AppImage 的插件、服务和扩展搭配 Fcitx5 5.1.19。GTK4 原生 Wayland 应用通过 Fcitx5 输入模块显示 Miku 主题，点击第一项上屏「你好」。Zed 1.33.0 通过 XWayland 和 XIM 显示同一主题，空格选词后保存的文件含「你好」。原生 Wayland 的 IBus 兼容前端现在也会尝试通过 GNOME 扩展展示青简主题，无法取得按键凭证时保留 Fcitx5 默认面板。

### 2026-10-17 的结果

容器矩阵（`test/test.sh`，AppImage 0.2.2-dev，148 MB）：

| 发行版 | Fcitx5 | glibc | 结果 |
|---|---|---|---|
| Debian 13 | 5.1.12 | 2.41 | 15 项全过：打字 4/4、设置程序截图 28 张 |
| Ubuntu 26.04 | 5.1.19 | 2.43 | 同上 |
| Fedora 44 | 5.1.23 | 2.43 | 同上（设置程序要带上 Fedora 字体路径的修复，见下） |
| Arch | 5.1.23 | 2.44 | 同上 |
| Debian 13，不用 FUSE | 5.1.12 | 2.41 | 同上（`APPIMAGE_EXTRACT_AND_RUN=1`） |
| Ubuntu 24.04 | 5.1.7 | 2.39 | 按预期拒装，提示 Fcitx5 太旧 |
| Ubuntu 22.04 | 5.0.14 | 2.35 | 按预期拒装，提示 glibc 太旧 |

打字用例：`nihao` 空格 → 你好、`nihao` 回车 → nihao、`jintiantianqihenhao` 空格 → 今天天气很好、`firefoxliulanqi` 空格 → Firefox浏览器（后两条要正式词库与含章模型）。
设置程序的截图脚本在 Linux 上会停在没有的统计页（脚本自身的问题，#682 修），这里只看它能从 AppImage 起来、画得出页面。

Fedora 桌面默认装的是 Noto 可变字体，设置程序原来的字体清单一个都对不上，画不出任何页面；中文可变字体还是 CFF2 轮廓，要一并认。
这与 AppImage 无关（Fedora 上源码安装一样），单独修在 bamboo-slip 的字体清单里。

真桌面（QEMU/KVM 虚拟机，Debian 13.7 官方 generic 镜像 + XFCE 4.20 + LightDM 自动登录，Fcitx5 5.1.12 由 im-config 设为输入法）：

1. AppImage 放在 `~/Applications/青简 测试/`，`install` 后起了 Server，把青简加进 Fcitx5 后在 Mousepad 里打字 4/4，候选窗是 Fcitx5 的默认面板（带译词注记）；
2. 照「青简设置」菜单项（`gio launch`）打开设置窗口，界面正常；
3. **重启虚拟机**：自动登录后 Server 由 XFCE 的自启项拉起（进程在 `/tmp/.mount_*` 下），不做任何操作直接打字 4/4；
4. 把拷出去的插件改坏一个字节再起 `server`：提示「插件已换成这个 AppImage 里的版本」，校验值复原，重启 Fcitx5 后打字照常；
5. `uninstall` 后再重启：没有 Server 进程，自启项与 addon 配置都没了，配置与学习数据还在。

没验：GNOME Shell 50 真会话的扩展启用与候选窗验收；KDE 等非 GNOME Wayland 桌面使用 Fcitx 默认面板；Qt 应用与浏览器（输入链路与源码安装相同，那边验过）。
