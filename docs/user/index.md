---
title: 从第一次输入开始
order: 0
description: 青简输入法使用文档：安装、打字、学语言、个性化、AI 服务、各平台差异、隐私与常见问题。
---

青简是一款开源、跨平台的拼音输入法。整句、纠错与学习全部在本机完成，没有账号，不上传你的输入。

- **整句与纠错**：整句输入、简拼、拼写纠错与模糊音；可下载本地整句模型，长句的首选更通顺。见 [整句、简拼与纠错](input/sentence.md)。
- **多种打法**：全拼、九套双拼、大千注音、五笔与辅码，见 [拼音方案与模糊音](input/fuzzy-and-shuangpin.md)、[五笔与混输](input/wubi.md)。
- **记住你的习惯**：选过的词、自己造的词与常用的搭配会排到前面，见 [输入习惯](personalize/habits.md)。
- **电脑与手机互传**：在同一网络的设备之间同步复制的文字和图片，不经过服务器，见 [局域网同步剪贴板](personalize/clipboard-sync.md)。
- **候选旁的译词**：候选右侧可附一条所学语言的译词，见 [候选旁的译词](learning/translation.md)。

| 平台 | 安装 |
|---|---|
| macOS、Windows | 下载安装包，见 [安装](getting-started/install.md)；两个平台功能基本相同，按键按各自系统的习惯设计 |
| Linux | deb / rpm 包、AppImage 或源码安装，候选使用 Fcitx5、IBus 或 Fcitx4 的候选面板，见 [Linux](platforms/linux.md) |
| Android | 预览版，下载 APK 安装，见 [Android](platforms/android.md) |

各平台有哪些功能见 [平台差异](platforms/differences.md)。

## 从哪里开始

- 刚装好：[第一次输入](getting-started/first-input.md)，介绍中英切换、选词、翻页与选错后的退回。
- 查某个键的作用：[按键速查](getting-started/keys.md)。
- 找某个设置在哪、管什么：[设置窗口](getting-started/settings.md)。
- 换外观与主题：[外观与主题](personalize/appearance.md)。
- 用 AI 补全整句、问字、翻译选中的文字：[AI 服务](cloud/index.md)，缺省关闭，需自行填写服务商。
- 青简联网做什么、在本机记了什么：[隐私](help/privacy.md)。
- 遇到问题：[常见问题](help/faq.md)、[反馈问题](help/feedback.md)。

## 三条原则

- **不拖慢输入。** 任何功能增加的延迟、弹窗与干扰都视为设计错误；较慢的工作不阻塞候选，候选先显示。
- **全部在本机。** 拼音转换、词库、学习、译词均不联网；AI 服务是可选的补充，数据发送给你自行填写的服务商，不经过青简。
- **数据不因崩溃损坏。** 设置与学习数据整体替换写入，输入法即使中途崩溃，也不会留下写到一半的文件。
