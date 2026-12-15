<p align="center"><a href="../../README.md">简体中文</a> | <a href="README.zh-Hant.md">繁體中文</a> | <b>English</b> | <a href="README.ja.md">日本語</a> | <a href="README.es.md">Español</a> | <a href="README.vi.md">Tiếng Việt</a> | <a href="README.de.md">Deutsch</a></p>

<p align="center">
  <img src="../../assets/icon/qingjian-mark.svg" alt="Qingjian icon" height="108">
</p>

<h1 align="center">Qingjian</h1>

<p align="center"><strong>Local intelligence. Precise sentences.</strong></p>

<p align="center">
  <a href="https://qingjian.app/download"><img src="https://img.shields.io/github/v/release/qingjian-team/qingjian?label=stable" alt="stable release"></a>
  <a href="https://github.com/qingjian-team/qingjian/releases"><img src="https://img.shields.io/github/downloads/qingjian-team/qingjian/total?label=downloads" alt="GitHub downloads"></a>
  <a href="https://github.com/qingjian-team/qingjian/actions/workflows/ci.yml?query=branch%3Amain"><img src="https://img.shields.io/github/actions/workflow/status/qingjian-team/qingjian/ci.yml?branch=main&amp;label=CI" alt="CI"></a>
  <a href="https://github.com/qingjian-team/qingjian/stargazers"><img src="https://img.shields.io/github/stars/qingjian-team/qingjian?style=flat&amp;label=Stars" alt="GitHub Stars"></a>
  <a href="../../LICENSE"><img src="https://img.shields.io/badge/license-GPL--3.0--or--later-blue" alt="License: GPL-3.0-or-later"></a>
  <a href="https://qingjian.app/docs/getting-started/install"><img src="https://img.shields.io/badge/macOS-13%2B-blue?logo=apple&amp;logoColor=white" alt="macOS 13+"></a>
  <a href="https://qingjian.app/docs/getting-started/install"><img src="https://img.shields.io/badge/Windows-10%2F11-blue?logo=data:image/svg%2bxml;base64,PHN2ZyB4bWxucz0iaHR0cDovL3d3dy53My5vcmcvMjAwMC9zdmciIHZpZXdCb3g9IjAgMCAyNCAyNCI%2BPHBhdGggZmlsbD0id2hpdGUiIGQ9Ik0wIDBoMTEuNHYxMS40SDB6TTEyLjYgMEgyNHYxMS40SDEyLjZ6TTAgMTIuNmgxMS40VjI0SDB6TTEyLjYgMTIuNkgyNFYyNEgxMi42eiIvPjwvc3ZnPg==" alt="Windows 10/11"></a>
  <a href="https://qingjian.app/docs/platforms/linux"><img src="https://img.shields.io/badge/Linux-Fcitx5%20%7C%20IBus%20%7C%20Fcitx4-blue?logo=linux&amp;logoColor=white" alt="Linux: Fcitx5, IBus, Fcitx4"></a>
  <a href="https://qingjian.app/docs/platforms/android"><img src="https://img.shields.io/badge/Android-8.0%2B%20preview-lightgrey?logo=android&amp;logoColor=white" alt="Android 8.0+: preview"></a>
</p>

<p align="center">
  <a href="https://trendshift.io/repositories/233641?utm_source=trendshift-badge&amp;utm_medium=badge&amp;utm_campaign=badge-trendshift-233641"><img src="https://trendshift.io/api/badge/trendshift/repositories/233641/daily?language=Rust" alt="qingjian-team/qingjian | Trendshift" width="250" height="55"></a>
  <a href="https://trendshift.io/repositories/233641?utm_source=trendshift-badge&amp;utm_medium=badge&amp;utm_campaign=badge-trendshift-233641"><img src="https://trendshift.io/api/badge/trendshift/repositories/233641/daily" alt="qingjian-team/qingjian | Trendshift" width="250" height="55"></a>
</p>

Qingjian is an open-source, cross-platform smart pinyin input method. Sentences, corrections and learning all happen on your device: no account, and your typing is never uploaded.

https://github.com/user-attachments/assets/d145fde9-a641-4543-8b15-dd7a2685de3d

The video shows Qingjian typing long sentences with a local sentence model on macOS.

## Highlights

- **On-device sentence models**: two models that run fully offline, downloadable under "Experimental" in Settings. Zhiyi, trained and licensed by the author of [Zhiyi IME](https://github.com/dd1000001000/zhiyi_ime), reads the text before the cursor to pick the top candidate; Hanzhang Tongbian, trained by Qingjian, writes whole sentences straight from the pinyin. See [Sentences, abbreviations and correction](https://qingjian.app/docs/input/sentence).
- **Sentences and correction**: sentence input, abbreviated pinyin, spelling correction and fuzzy pinyin.
- **Many ways to type**: full pinyin, nine double-pinyin schemes, Dachen Zhuyin, Wubi and auxiliary codes. See [Pinyin schemes and fuzzy pinyin](https://qingjian.app/docs/input/fuzzy-and-shuangpin) and [Wubi and mixed input](https://qingjian.app/docs/input/wubi).
- **Learns your habits**: words you pick, words you create and phrases you use often move up. See [Typing habits](https://qingjian.app/docs/personalize/habits).
- **Computer to phone**: copied text and images sync between devices on the same network, without going through a server. See [Clipboard sync over the local network](https://qingjian.app/docs/personalize/clipboard-sync).
- **Glosses beside candidates**: each candidate can carry one gloss in English, Japanese, Spanish, Vietnamese or German, or none at all. See [Glosses beside candidates](https://qingjian.app/docs/learning/translation).

## Download and get started

| Platform | Install |
|---|---|
| macOS 13+, Windows 10 / 11 | [Download the installer](https://qingjian.app/download); see [Installation](https://qingjian.app/docs/getting-started/install) for the steps |
| Linux | deb / rpm packages, AppImage or a source install; candidates use the Fcitx5, IBus or Fcitx4 candidate panel. See [Linux](https://qingjian.app/docs/platforms/linux) |
| Android 8.0+ | Preview. Download the arm64 APK from [GitHub Releases](https://github.com/qingjian-team/qingjian/releases/latest); see [Android](https://qingjian.app/docs/platforms/android) for how to enable it, and [apps/android](../../apps/android/README.md) to build from source |

For what each platform supports, see [Platform differences](https://qingjian.app/docs/platforms/differences). Once installed, select Qingjian in your system's input methods and start typing; for a first run, read [Your first input](https://qingjian.app/docs/getting-started/first-input).

**Official release channels**: these are the only ones for now; a "Qingjian" from anywhere else isn't an official release.

- [The download page on the website](https://qingjian.app/download)
- [GitHub Releases](https://github.com/qingjian-team/qingjian/releases)
- The Quark Drive link given in each version's changelog

Qingjian isn't published in any package manager yet.

## Data and privacy

- **No account, no telemetry, no servers of our own.**
- Pinyin conversion, the dictionary, local models and habit learning all run on your device; input volume and vocabulary records stay on this machine too. The input log can be turned off or cleared in Settings.
- Update checks ask the website for the release list and can be turned off in Settings.
- **AI services are off by default.** Once on, Qingjian sends your current input and nearby text directly to the provider you configure yourself, never through Qingjian; nothing is ever sent from password fields.

For what goes over the network and what is stored on this machine, see [Privacy](https://qingjian.app/docs/help/privacy).

## Docs, feedback and contributing

- [User docs](https://qingjian.app/docs): installation, settings, input, uninstall and FAQ.
- [Report a problem or send a suggestion](https://github.com/qingjian-team/qingjian/issues/new/choose); you can also join the [QQ beta group](https://qm.qq.com/q/jBvn2gGTxm).
- Want to contribute? Start from the [developer docs](../) and the [contributing guide](../contributing.md).

Qingjian is free through the [official channel](https://qingjian.app/download). The code is licensed under [GPL-3.0-or-later](../../LICENSE); the project name and logo are not covered by the code license. Bundled data has its own sources and licenses — see the [data provenance list](../design/landscape.md).

## Community projects

Tools and resources built for Qingjian by community developers. They are maintained independently by their authors; the Qingjian team does not review their contents.

| Project | Description |
| --- | --- |
| [Qingjian dictionary skill](https://skillhub.cn/skills/user_7ce48f6f/qingjian-dict-skillhub) (SkillHub) | Lets an AI agent build, extend and check pinyin and Wubi dictionaries for Qingjian. |
| [Qingjian dictionary collection](https://gitee.com/seaworld/qingjian-vocabulary-bank) | Domain dictionaries generated with the skill above (mathematics, physics, mechanical engineering, materials, internet slang and more); import them directly from Dictionaries → Import dictionary in Settings. |

Built something on top of Qingjian? [Open an issue](https://github.com/qingjian-team/qingjian/issues/new/choose) and let us know.

## Star History

<p align="center">
  <a href="https://www.star-history.com/#qingjian-team/qingjian&Date">
    <picture>
      <source media="(prefers-color-scheme: dark)" srcset="https://api.star-history.com/svg?repos=qingjian-team/qingjian&type=Date&theme=dark">
      <img src="https://api.star-history.com/svg?repos=qingjian-team/qingjian&type=Date" alt="Qingjian GitHub star history" width="600">
    </picture>
  </a>
</p>
