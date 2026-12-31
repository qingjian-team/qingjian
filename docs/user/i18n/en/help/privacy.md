---
title: Privacy
order: 1
description: "When Qingjian goes online, what it records on your device, what the input log is for and how to turn it off, and how password fields and private input fields are handled."
---

Qingjian doesn't upload what you type. Pinyin conversion, dictionaries, learning and glosses all happen on your device. No account, no usage reporting.

## When it goes online

Only in these cases:

- **Checking for updates**: once a day, see below.
- **Opening Settings**: the lists of dictionaries, models and themes you can download are read from Gitee and GitHub, and pictures load as you browse themes; files are only downloaded after you click 下载 (Download) or 更新 (Update). These requests carry no account, device identifier or anything you've typed.
- **AI services**: off by default; when on, data goes straight from your device to the provider you entered, never through Qingjian. For what's sent, see [AI services](../cloud/index.md#What-gets-sent).
- **Voice input on Android**: while you speak, the audio is sent to the speech recognition service you entered; see [Android](../platforms/android.md#Voice-input).
- **Voice input on iPhone**: dictating in the keyboard uses Apple's speech recognition, so the audio may be processed by Apple. When dictating inside the Qingjian app you can choose Volcengine instead, and the audio goes to that service.

### Checking for updates

Once a day, the macOS and Windows versions read the version list (a static file) from the official site qingjian.app. When there's a new version, it's announced in the input method menu (macOS), the right-click menu of the 中 / 英 icon on the taskbar (Windows) and the 关于 (About) page in Settings. The Android version reads it only when you open the Qingjian app, at most once a day, never while you type. Nothing is downloaded or installed automatically.
The request carries no account, device identifier or anything you've typed, only what any network request necessarily carries (your IP address and Qingjian's version number). The version list is digitally signed, and anything that fails verification is ignored.
On macOS and Windows, the installer is downloaded only after you click 下载更新 (Download update). Qingjian contacts GitHub and GitLab at the same time and uses whichever answers first, then checks the file against the checksum in the version list and deletes it if it does not match.

Turn off 自动检查更新 (Check for updates automatically) under 设置 → 关于 (Settings → About) and it no longer checks online; 渠道 (Channel) lets you see only stable releases or betas too.

## What it records on your device

Everything is kept in Qingjian's data folder on your own device, mostly as text files you can open and read:

- **Settings**. The AI service key is stored separately and is readable only by your user account.
- **Typing habits**: words you've picked, words you've created, which words go together, remembered English words and accepted corrections; see [Typing habits](../personalize/habits.md).
- **Vocabulary book**: glosses you've seen, with the matching Chinese and example sentences; see [Vocabulary book](../learning/vocabulary.md). You can turn off 记录生词本 (Record to vocabulary book) in 设置 → 生词本 (Settings → Vocabulary book) and clear what's recorded.
- **Statistics**: hourly character counts, keystrokes and so on — numbers only; see [Statistics](../learning/statistics.md).
- **Glosses filled in by AI** and AI service usage (numbers only).
- **Clipboard history**: what you copy and paste in the phone keyboard; you can turn off 记录剪贴板 (Record clipboard). On a computer it's recorded only after you turn on Qingjian Clipboard.
- **Input log** (desktop only) and **runtime logs**: see below.
- Dictionaries, code tables, themes and schemes you've imported.

For the folder location and what each file contains, see [Data files and logs](../advanced/data-files.md); to delete everything, see [Uninstalling](uninstall.md).

## On iPhone

- **Microphone and speech recognition**: the microphone is on only while you dictate, after you tap the mic key or hold the space bar. It turns off when you finish or cancel, and nothing is recorded in the background. Qingjian doesn't keep recordings.
- **Allow Full Access**: optional; typing works without it. With it on, the keyboard can read settings you changed in the Qingjian app, use the microphone, connect to the AI service you entered, and paste or save images. Qingjian doesn't upload what you type because of it.
- **Clipboard**: by default the system clipboard is read only when you tap Paste. What you copy and paste in the keyboard is kept on your phone; you can turn off 记录剪贴板 (Record clipboard). If you turn on 剪贴板验证码 (Clipboard verification codes), the clipboard is read when you enter a text field, to look for a code.
- **Third-party cloud services**: off by default. Cloud suggestions, translation and extra glosses send the pinyin you're typing, the candidates and the text near the cursor, or the text to translate, straight to the provider you entered. How the provider handles them is governed by its own privacy policy. Nothing from password fields is sent.
- **Contacts**: off by default. If you turn on 通讯录里的名字 (Names from contacts) and allow access, names, phone numbers and email addresses are saved to a file on your phone for the keyboard to use, and never uploaded. Turning the switch off deletes the file.
- **Storage and deletion**: typing habits, vocabulary, statistics and clipboard history are kept in Qingjian's own storage on your phone, where other apps can't read them. Under 数据与日志 (Data and logs) you can export a backup or clear learning data. Deleting the app deletes this data too. API keys are stored in the system keychain, so tap 清除密钥 (Clear key) before you delete the app.
- **TestFlight**: when you test through TestFlight, Apple collects crash and usage information and shares it with us, and we can see the feedback and screenshots you submit there.

## Contacts on Android

Off by default. After you turn on 通讯录里的名字 (Names from contacts) under 设置 → 词库 (Settings → Dictionaries) and allow access to contacts, Qingjian reads your contacts' names, phone numbers and email addresses and keeps them only in the input method's memory, never in files and never uploaded:

- committing a name of two or more characters from your contacts doesn't learn typing habits or write to the input log; single-character names (妈) are common characters and are learned as usual;
- names of two or more characters aren't sent to AI services (they're removed from the local candidates that cloud prediction includes);
- turning the switch off clears the names from the keyboard.

## Password fields and private input fields

In password fields, and in input fields an app declares private (such as a browser's private window):

- typing habits aren't learned, nothing goes into the vocabulary book and nothing is written to the input log;
- nothing is sent to AI services;
- in password fields no candidates are shown and keys go straight to the app.

Whether private input fields are recognized on Linux depends on the app and the Fcitx version; see [Linux](../platforms/linux.md#Differences-from-the-desktop-versions).

## Input log

On by default in betas. Each commit records one line on your device: the keys, how the pinyin was segmented, the first page of candidates you saw, which one you picked, how many pages you turned, how long it took from the first key to the commit, and which app you were in.
A few other kinds of events get a line each: typing something different after Backspace while typing pinyin, punctuation and Enter typed directly when you weren't typing pinyin, candidates and sentences from AI, switching apps, and the input method starting.
It contains only what you typed through Qingjian, not text already in the app, and nothing from password fields or private input fields.

It's stored only on your device, to check offline how well candidates are ranked, and is never sent to anyone automatically.

- Turn it off: turn off 记录输入日志 (Record input log) under 设置 → 高级 (Settings → Advanced).
- Clear it: 清空输入日志 (Clear input log) on the same page; it needs two clicks to confirm.
- During testing, if you're willing to share this file with the author, it helps a lot with improving candidate ranking; it's entirely voluntary.

## Runtime logs

Runtime logs record how the input method itself is running, for troubleshooting, one file per day, kept for 7 days. By default they don't record what you type, only counts such as which app you're typing in, how many keys each composition took and how many characters were committed; only with 详细日志 (Verbose logging) on under 设置 → 高级 (Settings → Advanced) is each keystroke logged. Please turn it off when you're done troubleshooting.
Android also keeps them on the phone, one file per day for 7 days, and notes why Qingjian last stopped (a crash, cleared by the system and so on); 详细日志 (Verbose logging) is under 数据 → 日志 (Data → Logs) in the Qingjian app.
For how to attach logs when reporting a problem, see [Reporting problems](feedback.md).
