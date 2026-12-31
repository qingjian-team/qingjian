---
title: Linux
order: 2
description: "Installing Qingjian on Linux (and FreeBSD): deb / rpm system packages, AppImage, installing Fcitx5 / IBus / Fcitx4 from source, your first input, updating and uninstalling, and how it differs from the desktop versions."
---

The Linux version of Qingjian runs as an input method in Fcitx5, IBus or Fcitx4. Pick the option that matches your distribution:

- **deb / rpm packages (recommended for Debian, Ubuntu and Fedora)**: installed via `apt` / `dnf`, bundling the background service, IBus front end, Fcitx5 add-on, Qingjian Settings app and dictionaries, with automatic startup at login; see "deb / rpm packages" below.
- **AppImage (recommended for Arch and other recent distributions, or without administrator rights)**: a single file with the background service, Fcitx5 add-on, Qingjian Settings app and dictionaries, suitable for Debian 13, Ubuntu 25.04, Fedora 42, Arch and later, with automatic startup at login; see "AppImage" below.
- **Source install**: for older distributions with Fcitx5 older than 5.1.8 (such as Ubuntu 24.04), Fcitx4 users, and FreeBSD 15.1; see the source-install sections below.

Local candidates, learning, local sentence models (including Zhiyi and Hanzhang Tongbian under 设置 → 实验功能 (Settings → Experimental features); see [Sentences, abbreviations and correction](../input/sentence.md#Experimental-features)) and the optional AI services are supported, and the Qingjian settings app is included. For differences from macOS / Windows, see [Platform differences](differences.md).

With Fcitx5, keys remain in order; unconfirmed codes are not emitted as literal letters on timeout. Pending input from an old window is not delivered to a new window or password field. On GNOME Wayland (IBus front end), KDE / Sway Wayland, GTK4 and other clients without asynchronous forward-key ordering, shortcuts and editing keys not used by the input method are returned synchronously within the original key request (total waiting budget 200 ms). If the background service is not running, new keys pass straight through to the application, and typing resumes automatically once the service recovers.

## deb / rpm packages (Debian, Ubuntu, Fedora)

Download the two packages for your distribution from [GitHub Release](https://github.com/qingjian-team/qingjian/releases/latest): `qingjian` is Qingjian itself (background service, IBus front end, Qingjian Settings app and bundled dictionaries), and `qingjian-fcitx5` is the Fcitx5 add-on. With IBus install only the first; with Fcitx5 install both. Qingjian then starts automatically when you log in, no terminal needed.

```sh
# Debian / Ubuntu
sudo apt install ./qingjian-<version>-linux-x86_64.deb ./qingjian-fcitx5-<version>-linux-x86_64.deb

# Fedora 42 and later
sudo dnf install ./qingjian-<version>-linux-x86_64.rpm ./qingjian-fcitx5-<version>-linux-x86_64.rpm
```

- `qingjian` installs on Debian 12 and Ubuntu 22.04 or later; `qingjian-fcitx5` needs Fcitx5 5.1.8 or newer and installs on Debian 13, Ubuntu 25.04, Fedora 42 or later. On older systems use IBus or the source install.
- With IBus, log out and back in once before Qingjian shows up.
- To update: download the new packages and run the `apt install` / `dnf install` command above again.
- To uninstall: `sudo apt remove qingjian qingjian-fcitx5` or `sudo dnf remove qingjian qingjian-fcitx5`. Settings and learned data are kept.

## AppImage

One file is all of Qingjian: nothing to compile and no administrator rights needed. It suits newer systems such as Debian 13, Ubuntu 25.04 and later, Fedora 42 and later, and Arch.
Your system's Fcitx5 has to be 5.1.8 or newer (the 5.1.7 shipped with Ubuntu 24.04 is too old; use the source install there). First install Fcitx5 and GTK / Qt input support with your package manager, for example on Debian / Ubuntu:

```sh
sudo apt install fcitx5 fcitx5-frontend-gtk3 fcitx5-frontend-gtk4 fcitx5-frontend-qt6 fcitx5-config-qt
```

Download `qingjian-<version>-linux-x86_64.AppImage` from the [download page](https://qingjian.app/download), put it somewhere permanent (such as `~/Applications`), then:

```sh
chmod +x ~/Applications/qingjian-*-linux-x86_64.AppImage
~/Applications/qingjian-*-linux-x86_64.AppImage install
```

You can also make it executable in your file manager and double-click it; the first run installs it and opens Qingjian Settings.
Installing hooks Qingjian into Fcitx5, makes it start at login and adds "Qingjian Settings" to the application menu; the Qingjian service starts right away, no need to log in again.
Then restart Fcitx5 (`fcitx5 -r`), untick "Only Show Current Language" in the Fcitx5 configuration tool and add "Qingjian".

- **After moving or renaming the AppImage file**, run `install` again: autostart and the menu entry remember where it used to be.
- **Updating**: replace the old file with the new one (keeping the same path and file name is easiest), log out and back in or run `install` once, then restart Fcitx5.
- **Uninstalling**: run `qingjian-*-linux-x86_64.AppImage uninstall`, then restart Fcitx5; after that you can delete the file. Your configuration, personal dictionaries and learning data are kept.
- If you already installed Qingjian from source or from a package, uninstall that copy before installing the AppImage; two copies would replace each other, and the installer will tell you.
- If the system lacks FUSE and says it can't mount, run `export APPIMAGE_EXTRACT_AND_RUN=1` first, then the commands above.

## Fcitx5 source install

First install Rust 1.100 or later and the packages needed to build. On Debian / Ubuntu:

```sh
sudo apt install cmake g++ pkg-config python3 libssl-dev \
  libfcitx5core-dev libfcitx5utils-dev libfcitx5config-dev nlohmann-json3-dev \
  libxcb1-dev libxcb-render0-dev libxcb-randr0-dev \
  fonts-noto-core fonts-noto-cjk fonts-noto-color-emoji \
  fcitx5 fcitx5-frontend-gtk3 fcitx5-frontend-gtk4 fcitx5-frontend-qt6 fcitx5-config-qt
```

The three font packages can be replaced by fonts you already have: with no usable interface font at all the settings app won't open, and without a Chinese or color emoji font the Chinese text or emoji in the interface can't be displayed. The install script lists anything missing at the start.

On FreeBSD:

```sh
pkg install bash cmake pkgconf python3 rustup-init nlohmann-json \
  fcitx5 fcitx5-gtk3 fcitx5-qt6 fcitx5-configtool
rustup-init   # install Rust
```

Enable Fcitx5 as your distribution describes; X11 apps usually need `GTK_IM_MODULE=fcitx`, `QT_IM_MODULE=fcitx` and `XMODIFIERS=@im=fcitx` set, then log in again.

In the source folder, run:

```sh
# Download and verify the full dictionaries and the local sentence model
tools/release/data-fetch.sh
apps/linux/scripts/install.sh

# Start Qingjian and keep this terminal open
~/.local/bin/qingjian-linux-server
```

- To try out the install process first, use `apps/linux/scripts/install.sh --sample --debug`: it doesn't download the full dictionaries and has only a few sample words (such as 你好).
- It installs to `~/.local` by default; `--prefix /absolute/path` changes the location.
- Install and run it as your own user, without `sudo`.

## Fcitx4 source install (Ubuntu 22.04)

If you already use Fcitx4, `fcitx-frontend-qt5` is enough for Qt5 apps. First install Rust 1.100 or later, plus:

```sh
sudo apt install cmake g++ pkg-config python3 libssl-dev fcitx-libs-dev libx11-dev libxres-dev nlohmann-json3-dev \
  fonts-noto-core fonts-noto-cjk fonts-noto-color-emoji \
  fcitx fcitx-frontend-gtk3 fcitx-frontend-qt5 fcitx-config-gtk
```

In the source folder, run:

```sh
tools/release/data-fetch.sh
apps/linux/scripts/install.sh --fcitx4
~/.local/bin/qingjian-linux-server
```

Keep the terminal open for the last command. Run `fcitx -r` to restart Fcitx4, and add 青简 (Qingjian) to the input method list in the configuration tool.
To try out the install process first, use `apps/linux/scripts/install.sh --fcitx4 --sample --debug`.
When you switch to Qingjian, the input method icon in the tray shows the Qingjian logo.

## Your first input

1. Restart Fcitx, or log out and back in.
2. Open the Fcitx configuration tool, untick "Only Show Current Language", and add 青简 (Qingjian).
3. Switch to Qingjian, type `nihao` and press Space to get 你好.

Tap `Shift` to switch between Chinese and English; for keys see the [Key reference](../getting-started/keys.md). Settings are under 青简设置 (Qingjian Settings) in the application menu.
Closing the terminal you started Qingjian from stops Qingjian; after your next login, run `~/.local/bin/qingjian-linux-server` again.

## Differences from the desktop versions

- **Candidate panel**: under Fcitx5, Qingjian draws the candidate window itself, with its own themes and fonts, on X11, XWayland, KDE Plasma 6 on Wayland and GNOME 50 on Wayland (animations don't play). Other Wayland desktops, IBus and Fcitx4 use the framework's panel, whose look comes from the framework's theme and which shows only the first gloss, with part of speech and Japanese readings. On GNOME this needs the bundled extension: with deb / rpm, run `gnome-extensions enable qingjian@qingjian.local` once, then log out and back in. To go back to the framework's panel, change the renderer under Settings → Appearance. The expanded horizontal layout and key hints don't apply.
  On KDE, browsers using Wayland's native input method (for example Chrome) get the candidate window placed by the desktop directly under the text cursor; XWayland apps such as WorkBuddy also use Qingjian's themed panel.
- **Chinese/English mode**: each window keeps its own; new windows start in Chinese, or can be set to start in English, see [Chinese and English](../input/english-mode.md#Default-mode-and-per-app-memory). Fcitx5's left `Shift` hotkey needs to be turned off; see the same page.
- **Tab**: goes to the app when you're not typing; while typing pinyin it accepts the sentence completion, or goes to the next page if there's none; among English candidates it picks the highlighted one.
- **Digits**: when the current page has no matching candidate, the digit is appended to the pinyin, and `hao6` followed by Enter is output as typed.
- **Direct English input**: once in it, digits and punctuation keep being appended, and ending with a space keeps the space (`gpt-6` then Space gives `gpt-6 `).
- **Sentence completion** is shown in the hint line below the candidate panel; press `Tab` to accept it.
- **Private input**: you can type in input fields Fcitx5 recognizes as private, but nothing is recorded, learned or sent; password fields are handed straight back to the app. This relies on apps marking fields correctly, and GTK4 apps' private hints currently don't come through. Fcitx4 only recognizes the password-field mark, not other private fields; if you don't want records kept, turn off learning and the input log, see [Editing the configuration file](../advanced/config-file.md#Linux).
- **Not yet supported**: auxiliary code and key/root hints, the symbol panel, extra paging keys and highlight keys, the punctuation shortcut, automatic spacing between Chinese and Latin text, toned pinyin.

## Wubi and custom schemes

Open Qingjian Settings from the application menu or run `qingjian-settings` (`~/.local/bin/qingjian-settings` for source installs). In the Fcitx5 configuration tool, you can also select Qingjian and click the configure icon to open Qingjian Settings directly. Choose 五笔（86） under 输入 → 形码 (Input → Shape-based); turn 拼音 (Pinyin) off for pure Wubi, or keep it on for mixed input. No server restart is needed. Fcitx5, Fcitx4 and IBus share this support.

Older configuration tools, including `fcitx5-config-qt 5.1.4` shipped with Ubuntu 24.04, show an intermediate window with another configure button. Click that button to open Qingjian Settings. Skipping this window requires a newer configuration tool with direct external-settings launch support; restarting Fcitx5 alone does not change this behavior.

Unique full-code auto-commit, commit-on-next-code, imported Wubi dictionaries and custom double pinyin / shape-based schemes are supported. Effective scheme changes cancel uncommitted codes; root charts and auxiliary codes remain unsupported. See [Wubi and mixed input](../input/wubi.md). Older installations missing the bundled scheme need the updated installer to copy its resources.

## Missing letters or a disappearing candidate window

Changes to dictionaries and input schemes are checked and loaded without making you stop typing. If storage is busy, Qingjian keeps using the current settings and dictionaries until the update is ready. Checks do not clear an ongoing composition when the effective scheme has not changed.

If letters go missing or the candidate window disappears while using Fcitx5, finish your current composition, then restart Fcitx5 with logging enabled:

```sh
log_dir="${XDG_STATE_HOME:-$HOME/.local/state}/qingjian/logs"
mkdir -p "$log_dir"
fcitx5 -r -d >> "$log_dir/fcitx5.log" 2>&1
```

Test again and note the approximate time of the problem. Qingjian's new diagnostic entries start with `Qingjian` and record only timing, connection state, and focus or reset reasons, not individual keys, codes, candidates, selected text, or committed text. These diagnostics are independent of the input-log setting. Include the diagnostic entries near that time when reporting the problem; there is no need to share personal dictionaries or input records.

## Updating and uninstalling

- **deb / rpm packages**: download the new packages and re-run `apt install` / `dnf install` to update; uninstall with `sudo apt remove qingjian qingjian-fcitx5` or `sudo dnf remove qingjian qingjian-fcitx5`.
- **AppImage**: replace the old file with the new one and re-run `install` (see "AppImage" above); uninstall with `uninstall` and restart Fcitx5.
- **Source install**: re-run the matching install command (close any terminal running Qingjian manually first, then restart Fcitx). The installer checks files and keeps installed files you've modified, telling you so; back them up first.

To uninstall a source install:

```sh
apps/linux/scripts/uninstall.sh
# If you chose a custom install location:
apps/linux/scripts/uninstall.sh --prefix /absolute/path/used/when/installing
```

Uninstalling stops the login-autostarted Qingjian service; if you started it manually, close that terminal yourself. Then restart Fcitx (or log out and back in for IBus). Uninstalling keeps your settings, personal dictionaries, learning data and other input methods.
