---
title: Start with your first input
order: 0
description: "Qingjian documentation: installing, typing, learning languages, personalization, AI services, platform differences, privacy and FAQ."
---

Qingjian is an open-source, cross-platform pinyin input method. Sentences, correction and learning all happen on your device. No account, and nothing you type is uploaded.

- **Sentences and correction**: sentence input, abbreviated pinyin, spelling correction and fuzzy pinyin. You can download an on-device sentence model for smoother first choices on long sentences. See [Sentences, abbreviations and correction](input/sentence.md).
- **Many ways to type**: full pinyin, nine double-pinyin schemes, Dachen Zhuyin, Wubi and auxiliary codes. See [Pinyin schemes and fuzzy pinyin](input/fuzzy-and-shuangpin.md) and [Wubi and mixed input](input/wubi.md).
- **Learns your habits**: words you pick, words you make and phrases you use often move to the front. See [Typing habits](personalize/habits.md).
- **Between computer and phone**: copied text and images sync between devices on the same network, never through a server. See [Clipboard sync over the local network](personalize/clipboard-sync.md).
- **Glosses beside candidates**: each candidate can carry a gloss in the language you are learning. See [Glosses beside candidates](learning/translation.md).

| Platform | Installation |
|---|---|
| macOS, Windows | Download the installer, see [Installation](getting-started/install.md). The two platforms have nearly the same features; keys follow each system's conventions |
| Linux | deb / rpm packages, AppImage or a source install; candidates use the Fcitx5, IBus or Fcitx4 candidate panel. See [Linux](platforms/linux.md) |
| Android | Preview; install the APK. See [Android](platforms/android.md) |

For which features each platform has, see [Platform differences](platforms/differences.md).

## Where to start

- Just installed: [Your first input](getting-started/first-input.md) covers switching between Chinese and English, picking words, paging and undoing a wrong pick.
- Looking up what a key does: [Key reference](getting-started/keys.md).
- Finding a setting and what it controls: [The settings window](getting-started/settings.md).
- Changing the look and theme: [Appearance and themes](personalize/appearance.md).
- Using AI to complete sentences, explain characters or translate selected text: [AI services](cloud/index.md). Off by default; you enter your own provider.
- What Qingjian does online and what it records on your device: [Privacy](help/privacy.md).
- Something's wrong: [FAQ](help/faq.md), [Reporting problems](help/feedback.md).

## Three principles

- **Never slow down typing.** Any delay, pop-up or distraction a feature adds counts as a design bug; slower work never blocks candidates, which always appear first.
- **Everything on your device.** Pinyin conversion, dictionaries, learning and glosses all work offline. AI services are an optional extra: data goes to the provider you enter, never through Qingjian.
- **Crashes don't corrupt your data.** Settings and learned data are replaced whole on every write, so even if the input method crashes midway it never leaves a half-written file.
