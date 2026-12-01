# 图标

- 图形：竹青（#336F33）圆角底上一个隶意「青」，最长那一横收笔上挑（燕尾）、用浅竹绿 #A9D98B 点睛。隶书一字只有一笔燕尾，所以只有这一横带。
  字形分三档：48px 起用标准版；20–32px 用小尺寸版（笔画加粗、横与横拉开、「月」里只留一横）；16px 逐像素画。各平台的栅格化脚本按这三档取源文件。
- `qingjian-mark.svg`：README 页头与官网使用的品牌图标，与 `windows/app.svg` 同一张。
- `logo.png`（1024×1024，圆角外透明）：`qingjian-mark.svg` 的栅格版，官网等处用；`rsvg-convert -w 1024 -h 1024 assets/icon/qingjian-mark.svg -o assets/icon/logo.png`。
- `macos/app.svg`：macOS 应用图标源文件（输入法包与设置程序共用），字形同 Windows 的 `windows/app.svg`，按 macOS 图标网格摆
  （1024 画布居中 824 的圆角方块；不照网格画，macOS 26 会给图标垫一块灰底）。`macos/render-app-icon.sh` 栅格化成 `macos/app.png`
  随仓库提交，`apps/macos/scripts/bundle.sh` 打包时用 `sips` + `iconutil` 由它生成 `Qingjian.icns`。
- `fcitx4.png`：由 `logo.png` 缩放到 48×48，供 Fcitx4 经典面板及托盘组件使用。
- `menu.svg`：macOS 输入法图标源文件，黑色键帽镂空「青」（小尺寸版字形；模板图，系统只取 alpha）。镂空必须是路径本身的洞（字转成轮廓再从键帽里减掉），
  用 `<mask>` 做的镂空导出成 PDF 后 macOS 画不出来，菜单栏显示成空白。`menu.pdf` 是它导出的
  22×16pt 矢量版，打包时拷成 `qingjian-menu.pdf`，Info.plist 的图标键都指向它。为什么是这个形式和尺寸见
  `docs/design/architecture.md`「Info.plist 约定」。改了 svg 重新导出：

  ```sh
  rsvg-convert -f pdf --page-width 22pt --page-height 16pt -w 22pt -h 16pt assets/icon/menu.svg -o assets/icon/menu.pdf
  ```
- `windows/mode-{zh,en,vi,caps}.svg`（另有 `-small` 一档）：Windows 任务栏的中 / 英 / 越 / A 图标源文件（16×16 画布，单色）。
  字形取自思源黑体（Noto Sans SC，SIL OFL 1.1）的轮廓，笔画粗细对齐系统托盘的原生图标：16 / 20px 用 Medium（`-small`），24 / 32px 用 Regular。
  `windows/render-mode-icons.sh` 用 rsvg-convert + magick 栅格化成 16 / 20 / 24 / 32 四档的 8 位 alpha 蒙版，
  写到 `apps/windows/tsf/resources/mode/`，DLL 用 `include_bytes!` 嵌入、运行时按任务栏深浅色填色（`com/mode/icon.rs`）。
  改了 svg 重跑脚本，生成物随仓库提交。
- `windows/app.svg` / `app-small.svg` / `app-16.svg`：Windows 应用图标源文件（安装器、开始菜单、Server exe、输入法列表共用的 `qingjian.ico`），
  标准 / 小尺寸 / 16px 像素三档，Linux 的 hicolor 也从这三张出。
  `windows/render-app-icon.sh` 栅格化成 16–256 八档写到 `apps/windows/tsf/resources/qingjian.ico`，改了 svg 重跑，生成物随仓库提交。
- `windows/app-mono-{dark,light}.svg`（另有 `-small` / `-16` 两档）：Windows 任务栏单色图标源文件（无边框版，任务栏缺省用它；
  彩色的 `app.svg` 仍用于开始菜单、安装包等带底板的场合）。「青」贴满画布，燕尾那一横用 #6FAE6A 点睛，
  深浅任务栏都透底色，与系统托盘的原生图标同一占格逻辑。两版几何一致，只有墨色不同（白 / 深绿 #336F33，与彩色图标底板同色；近黑在浅色任务栏上糊成一团），
  点睛色两版同值。生成物 `apps/windows/tsf/resources/qingjian-mono-{dark,light}.ico` 与 `qingjian.ico`
  同构（16–48 存 BMP，64 起存 PNG），`windows/render-app-mono-icon.sh` 生成，生成物随仓库提交。
  预览图 `windows/app-mono-preview.png` 是两版在深浅任务栏的 1:1 与放大效果。
- `windows/clipboard-tray.svg` / `clipboard-tray-16.svg`：青简剪贴板的托盘图标源文件：实心剪贴板、品牌绿夹子，四片竹简镂空，16px 那档按像素对齐单独画。
  `cargo run -p qingjian-clipboard-app --example render_tray_icon` 生成深浅两版 `apps/clipboard/resources/tray-{dark,light}.ico`，生成物随仓库提交。
- `linux/hicolor/<尺寸>x<尺寸>/apps/qingjian.png`：Linux 托盘与应用图标，freedesktop hicolor 八档
  （16/22/24/32/48/64/128/256）。`linux/render-icons.sh` 按三档字形从 `windows/app*.svg` 栅格化（需要 rsvg-convert），生成物随仓库提交，
  源码安装与预编译包都不带栅格化依赖；`apps/linux/scripts/files.py` 安装时按目录尺寸逐档拷到 `$XDG_DATA_HOME/icons/hicolor/`。
  改了源图重跑脚本；不要把 1024px 源图直接放进尺寸目录，不做缩放的托盘（如 Waybar）会显示成巨图。

## Linux 发行版打包

八档 PNG 已栅格化并随仓库提交，打包时不需要 ImageMagick，逐档装进系统 hicolor 主题即可，文件名保持 `qingjian.png`：

```sh
for size in 16 22 24 32 48 64 128 256; do
  install -Dm644 "assets/icon/linux/hicolor/${size}x${size}/apps/qingjian.png" \
    "${pkgdir}/usr/share/icons/hicolor/${size}x${size}/apps/qingjian.png"
done
```

- 目录名的名义尺寸必须与 PNG 实际像素一致：不要把 1024px 的 `logo.png` 塞进某个尺寸目录，也不要只装最大一档，
  否则不做缩放的托盘（如 Waybar）会显示成巨图，或找不到 16px 小图标（#547）。
- 装进 `/usr/share/qingjian/resources/assets/` 的那份是程序资源副本，图标主题不读这个路径，不能拿它代替 hicolor 安装。
- 多数发行版的 `gtk-update-icon-cache` hook（或 file trigger）会自动刷新缓存；没有的话在打包安装钩子中执行
  `gtk-update-icon-cache -q -t -f /usr/share/icons/hicolor`。

源码安装与官方预编译包走 `apps/linux/scripts/files.py`，装到 `$XDG_DATA_HOME/icons/hicolor/`（用户目录）；系统级发行版包不要复用该路径，应装 `/usr/share/icons/hicolor/`。
