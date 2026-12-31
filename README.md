<p align="center"><b>简体中文</b> | <a href="docs/i18n/README.zh-Hant.md">繁體中文</a> | <a href="docs/i18n/README.en.md">English</a> | <a href="docs/i18n/README.ja.md">日本語</a> | <a href="docs/i18n/README.es.md">Español</a> | <a href="docs/i18n/README.vi.md">Tiếng Việt</a> | <a href="docs/i18n/README.de.md">Deutsch</a></p>

<p align="center">
  <img src="assets/icon/qingjian-mark.svg" alt="青简图标" height="108">
</p>

<h1 align="center">青简 Qingjian</h1>

<p align="center"><strong>本地智能，精准成句。</strong></p>

<p align="center">
  <a href="https://qingjian.app/download"><img src="https://img.shields.io/github/v/release/qingjian-team/qingjian?label=stable" alt="stable release"></a>
  <a href="https://github.com/qingjian-team/qingjian/releases"><img src="https://img.shields.io/github/downloads/qingjian-team/qingjian/total?label=downloads" alt="GitHub downloads"></a>
  <a href="https://github.com/qingjian-team/qingjian/actions/workflows/ci.yml?query=branch%3Amain"><img src="https://img.shields.io/github/actions/workflow/status/qingjian-team/qingjian/ci.yml?branch=main&amp;label=CI" alt="CI"></a>
  <a href="https://github.com/qingjian-team/qingjian/stargazers"><img src="https://img.shields.io/github/stars/qingjian-team/qingjian?style=flat&amp;label=Stars" alt="GitHub Stars"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-GPL--3.0--or--later-blue" alt="License: GPL-3.0-or-later"></a>
  <a href="https://qingjian.app/docs/getting-started/install"><img src="https://img.shields.io/badge/macOS-13%2B-blue?logo=apple&amp;logoColor=white" alt="macOS 13+"></a>
  <a href="https://qingjian.app/docs/getting-started/install"><img src="https://img.shields.io/badge/Windows-10%2F11-blue?logo=data:image/svg%2bxml;base64,PHN2ZyB4bWxucz0iaHR0cDovL3d3dy53My5vcmcvMjAwMC9zdmciIHZpZXdCb3g9IjAgMCAyNCAyNCI%2BPHBhdGggZmlsbD0id2hpdGUiIGQ9Ik0wIDBoMTEuNHYxMS40SDB6TTEyLjYgMEgyNHYxMS40SDEyLjZ6TTAgMTIuNmgxMS40VjI0SDB6TTEyLjYgMTIuNkgyNFYyNEgxMi42eiIvPjwvc3ZnPg==" alt="Windows 10/11"></a>
  <a href="https://qingjian.app/docs/platforms/linux"><img src="https://img.shields.io/badge/Linux-Fcitx5%20%7C%20IBus%20%7C%20Fcitx4-blue?logo=linux&amp;logoColor=white" alt="Linux：Fcitx5、IBus、Fcitx4"></a>
  <a href="https://qingjian.app/docs/platforms/android"><img src="https://img.shields.io/badge/Android-8.0%2B%20preview-lightgrey?logo=android&amp;logoColor=white" alt="Android 8.0+，预览版"></a>
</p>

<p align="center">
  <a href="https://trendshift.io/repositories/233641?utm_source=trendshift-badge&amp;utm_medium=badge&amp;utm_campaign=badge-trendshift-233641"><img src="https://trendshift.io/api/badge/trendshift/repositories/233641/daily?language=Rust" alt="qingjian-team/qingjian | Trendshift" width="250" height="55"></a>
  <a href="https://trendshift.io/repositories/233641?utm_source=trendshift-badge&amp;utm_medium=badge&amp;utm_campaign=badge-trendshift-233641"><img src="https://trendshift.io/api/badge/trendshift/repositories/233641/daily" alt="qingjian-team/qingjian | Trendshift" width="250" height="55"></a>
</p>

青简是一款开源、跨平台的智能拼音输入法。整句、纠错与学习都在你的设备上完成，没有账号，不上传你的输入。

https://github.com/user-attachments/assets/d145fde9-a641-4543-8b15-dd7a2685de3d

视频演示了青简在 macOS 上用本地整句模型输入长句。

## 特色

- **端侧整句模型**：两款模型全程离线运行，可在设置的「实验功能」里下载。知意由[知意输入法](https://github.com/dd1000001000/zhiyi_ime)的作者训练并授权，结合光标前的文字挑选首选；含章·通变由青简自己训练，按拼音直接生成整句。见[本地整句模型](https://qingjian.app/docs/input/sentence#本地整句模型)。
- **整句与纠错**：整句输入、简拼、拼写纠错与模糊音，见[整句、简拼与纠错](https://qingjian.app/docs/input/sentence)。
- **多种打法**：全拼、九套双拼、大千注音、五笔与辅码，见[拼音方案与模糊音](https://qingjian.app/docs/input/fuzzy-and-shuangpin)、[五笔与混输](https://qingjian.app/docs/input/wubi)。
- **记住你的习惯**：选过的词、自己造的词与常用的搭配会排到前面，见[输入习惯](https://qingjian.app/docs/personalize/habits)。
- **电脑与手机互传**：同一网络的设备之间同步复制的文字和图片，不经过服务器，见[局域网同步剪贴板](https://qingjian.app/docs/personalize/clipboard-sync)。
- **候选旁的译词**：候选右侧附一条英语、日语、西班牙语、越南语或德语的译词，也可以选不显示，见[候选旁的译词](https://qingjian.app/docs/learning/translation)。

## 下载与开始使用

| 平台 | 安装 |
|---|---|
| macOS 13+、Windows 10 / 11 | [下载安装包](https://qingjian.app/download)，安装步骤见[安装](https://qingjian.app/docs/getting-started/install) |
| Linux | deb / rpm 包、AppImage 或源码安装，候选使用 Fcitx5、IBus 或 Fcitx4 的候选面板，见 [Linux](https://qingjian.app/docs/platforms/linux) |
| Android 8.0+ | 预览版，arm64 的 APK 在 [GitHub Releases](https://github.com/qingjian-team/qingjian/releases/latest) 下载，启用步骤见 [Android](https://qingjian.app/docs/platforms/android)，从源码构建见 [apps/android](apps/android/README.md) |

各平台有哪些功能见[平台差异](https://qingjian.app/docs/platforms/differences)。装好后在系统的输入法里选中青简就能打字，第一次使用可从[第一次输入](https://qingjian.app/docs/getting-started/first-input)读起。

**官方发布渠道**：目前只有以下几个，其他地方的「青简」都不是官方发布的。

- [官网下载页](https://qingjian.app/download)
- [GitHub Releases](https://github.com/qingjian-team/qingjian/releases)
- 每版更新日志里给出的夸克网盘链接

青简目前没有上架任何包管理器。

## 数据与隐私

- **无需账号，无统计上报，没有自己的服务器。**
- 拼音转换、词库、本地模型与输入习惯的学习都在本机完成，输入量与词汇记录也只存在本机。输入日志可以在设置中关闭或清空。
- 检查更新会向官网请求版本列表，可以在设置中关闭。
- **AI 服务缺省关闭**。开启后，青简把当前输入和附近的文字直接发给你自行填写的服务商，不经过青简；密码框中从不发送。

联网做什么、在本机记了什么，见[隐私](https://qingjian.app/docs/help/privacy)。

## 文档、反馈与参与开发

- [使用文档](https://qingjian.app/docs)：安装、设置、输入、卸载与常见问题。
- [反馈问题或建议](https://github.com/qingjian-team/qingjian/issues/new/choose)；也可以加入 [QQ 内测交流群](https://qm.qq.com/q/jBvn2gGTxm)。
- 想参与开发？从[开发文档](docs/)和[开发约定](docs/contributing.md)开始。

青简在[官方渠道](https://qingjian.app/download)免费提供。代码采用 [GPL-3.0-or-later](LICENSE) 许可，另附一条 [App Store 分发例外](LICENSE-EXCEPTION.md)；项目名称与 logo 不包含在代码授权中。随包数据有各自的来源与许可，见[数据来源清单](docs/design/landscape.md)。

## 社区项目

以下是社区开发者为青简做的工具与资源，由作者独立维护，青简团队不审核其内容。

| 项目 | 简介 |
| --- | --- |
| [青简词库制作技能包](https://skillhub.cn/skills/user_7ce48f6f/qingjian-dict-skillhub)（SkillHub） | 让 AI Agent 构建、扩充和校验青简的拼音与五笔词库。 |
| [青简词库案例库](https://gitee.com/seaworld/qingjian-vocabulary-bank) | 用上面的技能包生成的专业领域词库（数学、物理、机械、材料、网络流行语等），在「设置 → 词库 → 导入词库」中直接导入。 |

做了基于青简的项目，欢迎[提 issue](https://github.com/qingjian-team/qingjian/issues/new/choose) 告诉我们。

## Star History

<p align="center">
  <a href="https://www.star-history.com/#qingjian-team/qingjian&Date">
    <picture>
      <source media="(prefers-color-scheme: dark)" srcset="https://api.star-history.com/svg?repos=qingjian-team/qingjian&type=Date&theme=dark">
      <img src="https://api.star-history.com/svg?repos=qingjian-team/qingjian&type=Date" alt="青简的 GitHub Star 增长曲线" width="600">
    </picture>
  </a>
</p>
