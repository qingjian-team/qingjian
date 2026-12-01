# 更新日志

这里只留未发布的那一节与最近发布的一版，更早的版本每版一个文件，在 [docs/changelog/](docs/changelog/)。
发版时 CI 从这里取该版本的说明写进 GitHub Release，并汇总成官网下载页用的 `releases.json`（`tools/release/releases_json.py`）。

一个版本一节，标题写「版本 · 日期 · 渠道」（渠道是更新渠道：定期发的版本标 stable，中间放给测试者的版本标 alpha / beta / rc、版本号带同名预发布后缀），
正文一层列表、一条一行、面向用户的措辞。官网下载页按下面的写法分块，写法细则见 [docs/notes/release.md](docs/notes/release.md)「更新日志的写法」：

- 开头加粗 `**标题**：正文` 是重点；整条加粗、以「已知问题」开头的是已知问题
- 只属于一个平台的加 `Windows：` `macOS：` `Linux：` `Android：` 前缀；涉及几个平台的不加前缀，句末括号注明
- 修复合成一条 `修：A；B；C`；最后一条是 `本版社区贡献：@login（贡献内容）、…`
- 可选的「网盘：[名称](链接)」一行放 GitHub 下载不方便时的网盘地址，官网单独显示成按钮，不算更新条目

`python3 tools/release/releases_json.py --check` 按这些写法检查全部版本。

## 0.3.6 · 未发布 · stable

## 0.3.5 · 2026-11-19 · stable

- Windows：修好升级到 0.3.4 后，部分电脑（关掉了「用户账户控制」，Win10 LTSC、企业版上常见）所有应用都打不出字、右键菜单里的「设置」打不开的问题（#1055、#1062）
