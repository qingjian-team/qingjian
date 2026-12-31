---
title: Appearance and themes
order: 1
description: "The candidate window's seven built-in themes and light/dark modes, vertical and horizontal layouts, expanding horizontal layout into several rows (with arrow or paging keys), pinyin position and tones, fonts and sizes, transition animations, and the interface language of Settings."
---

Change how the candidate window looks under 设置 → 外观 (Settings → Appearance); the top of the page shows a preview drawn with your current settings. A theme looks the same on macOS and Windows.
Linux uses Fcitx's own candidate panel, whose look is set in Fcitx; for Android see [Android: vocabulary book and settings](../platforms/android-settings.md#Appearance).

## Themes

| Theme | Highlighted candidate |
|---|---|
| 青简绿 (Qingjian green, default) | Light green background, text colour unchanged |
| 系统蓝 (System blue) | System blue background, white text |
| 微信绿 (WeChat green) | WeChat green background, white text; AI candidates in blue |
| 玻璃 (Glass) | Blue capsule, white text; the horizontal layout is a single capsule. On macOS the window is clear glass that shows what's behind it, and the text turns darker or lighter with the background; on Windows 11 the window is translucent frosted glass, the text follows the system's light or dark mode, and the corners are a little less round than on macOS; on Windows 10, or with the system's Transparency effects turned off, it has a near-white opaque background |
| 樱花 (Sakura) | Pink-purple glass background, pink highlight block, serif candidates, part of speech and gloss on two lines; a character lying on the top left, with a cherry-blossom charm and ribbons |
| 大肥鱼 (Big fat fish) | Blue-edged glass background with ripples, light-blue highlight block, gloss on its own line below the word; a whale maid lying on the top edge of the window, clinging to the right side in vertical layout |
| 初音未来 (Hatsune Miku) | Cyan chamfered border and equalizer bars, cyan highlight block, gloss on its own line below the word; Hatsune Miku lying on the top edge of the window, clinging to the right side in vertical layout |
| 波奇酱 (Bocchi) | Pink double border, cream background, an audio cable looped around the window, pink highlight block; Bocchi with her guitar lying on the top edge of the window, hiding on the left in vertical layout |

Click a theme card to switch. 青简绿, 系统蓝, 微信绿 and 玻璃 each have a light and a dark version; choose follow system, light or dark under 外观 (Appearance) on the same page. 樱花, 大肥鱼, 初音未来 and 波奇酱 are light only.
Themes only apply when 渲染引擎 (Rendering engine) is set to 青简渲染器 (Qingjian renderer, the default).

On macOS, turn on Reduce transparency under System Settings → Accessibility → Display to give glass candidate windows an opaque background. Increase contrast adds a high-contrast outline around the opaque window.

To make a theme of your own, see [Custom themes](../advanced/custom-themes.md); once you've added a finished theme, reopen Settings and it appears among the theme cards.

### Download themes

设置 → 外观 → 获取更多主题 (Settings → Appearance → Get More Themes) lists the themes on the [website](https://qingjian.app/themes), so you can download them without opening a browser.

- **Find a theme**: search by name, author or description, or filter by style. Click a cover for larger pictures of the horizontal and vertical layouts, symbol panel, key hints and status bar, in light and dark.
- **Download**: click 下载 (Download). The theme is applied as soon as it's downloaded; a line above the list lets you go back with 撤销 (Undo).
- **Update**: when installed themes have new versions, the 获取更多主题 row shows how many. Inside, those themes come first; click 更新 (Update). Themes are never updated automatically.
- **Needs a newer Qingjian**: if a theme says 需要 0.4.2+ (Needs 0.4.2+) or similar, update Qingjian before downloading it.

The `.qjt` package is requested from Gitee and GitHub at the same time, downloaded from whichever answers first, and checked against its checksum.
To install a package someone sent you, click 导入主题 (Import theme).

### Remove themes

Right-click a theme card and choose 移除 (Remove); 查看详情 (Details) has the same button. Built-in themes can't be removed.
Downloaded themes are removed right away and can be downloaded again; themes you imported yourself ask for confirmation first. Removing the theme in use switches back to 青简绿.

## Layout

- **Vertical or horizontal**: vertical shows one candidate per row; horizontal puts the candidates in one row, with only the highlighted candidate's gloss on a separate line below and the page number at the end of the row.
- **List upward above the cursor**: when the input box is near the bottom of the screen and the candidate window goes above the cursor, candidates run from bottom to top and `↑` / `↓` follow the visual direction. With the Qingjian renderer, the page controls move to the top and the pinyin line sits below the first candidate, near the cursor. Unticked by default (1 is always at the top); available on macOS and Windows (requires the Qingjian renderer on Windows).
- **Candidates per page**: choose 1 to 9 under 设置 → 候选 (Settings → Candidates).
- **Pinyin position**: inline and in the window, inline only, or in the window only. "Inline" shows the pinyin you're typing in the app's input box; terminals and some apps don't display inline pinyin well, so choose "in the window only" for them.

### Expanding horizontal layout into several rows

On macOS and Windows, in horizontal layout, you can tick 横排时 ↑ / ↓ 展开成多行 (Expand to rows with ↑ / ↓ in horizontal layout) (unticked by default). When ticked:

- `↑` / `↓` expand the row into a grid of 6 rows (one row per page of candidates) and move to the previous or next row at the same time; pressing `↑` on the first row returns to the first candidate.
- `←` / `→` move between candidates (also when not expanded); after `←` reaches the first candidate, pressing it again moves the pinyin cursor, and once `→` brings the cursor back to the end it moves between candidates again.
- Number keys pick within the row the highlight is on; when the highlight moves past the top or bottom edge of the grid it scrolls by row, and paging keys turn a whole screen by default.
- Once expanded, the window keeps its size for the rest of that input; candidates longer than four characters are cut off with "…" in their cell. Type more pinyin or press `Esc` to collapse back to one row.

When unticked, keys in horizontal layout work as in vertical layout: `↑` / `↓` move the highlight one at a time and `←` / `→` move the pinyin cursor.

A second tick box, 横排时翻页键也展开成多行 (Paging keys also expand to rows in horizontal layout) (unticked by default), is for people who would rather not reach for the arrow keys: when ticked, in horizontal layout the paging keys (main paging keys such as `-` `=`, any extra paging keys you ticked, `PageUp` / `PageDown`, `Tab` / `Shift + Tab`, clicking the arrows beside the page number, and on Windows scrolling the wheel over the candidates) expand the row into the grid like `↓` and move to the next (or previous) row; once expanded, each press turns a whole screen by default.
Once expanded, `↑` `↓` `←` `→` move as in the grid described above, whether or not 横排时 ↑ / ↓ 展开成多行 is ticked.

To step one row at a time with paging keys once the grid is expanded instead of jumping a whole screen, also tick 矩阵展开后翻页键逐行移动（不翻整屏） (Page keys step one row at a time when expanded) (unticked by default; available on macOS and Windows when in horizontal layout with either expansion option ticked, controlled by `[general] grid_page_keys_by_row`).

## Showing tones on the pinyin line

On macOS and Windows you can turn on 拼音行显示声调 (Show tones on the pinyin line) under 设置 → 候选 (Settings → Candidates): the pinyin at the top of the candidate window is marked with the tones of the highlighted candidate's reading (`ganga` with 尴尬 highlighted shows `gān'gà`), and abbreviated pinyin is replaced with the full reading.
For candidates whose reading doesn't match the input (fuzzy pinyin, corrections, AI suggestions), the pinyin you typed is shown; characters whose reading is uncertain aren't marked. The pinyin in the app's input box doesn't change.

## Candidate difference highlight

For longer candidates (four or more characters), Qingjian colours the characters in secondary choices that differ from the top candidate using the theme's diff colour so you can spot the difference at a glance.
If you prefer candidates in a single colour, turn off 候选差异字高亮 (Highlight differing characters) under 设置 → 外观 (Settings → Appearance) on macOS, Windows (`[general] candidate_diff_highlight = false`) and Android. It applies with the Qingjian renderer; Linux uses Fcitx's own candidate panel and does not draw diff highlights.

## Text

- **渲染引擎 (Rendering engine)**: 青简渲染器 (Qingjian renderer, default) or system drawing. Themes, fonts, key hints and so on only apply with the Qingjian renderer.
- **Rare characters on Windows**: when the system's extended SimSun fonts are installed, the candidate window uses them automatically for rare characters. There is no need to change your theme or font. Characters not covered by the installed fonts may still appear as missing glyphs.

Candidates, pinyin, glosses and numbers each have their own font, size and weight. They apply only with the Qingjian renderer, and not when Linux uses the framework's own candidate panel.

- **候选字体 (Candidate font)**: follows the theme by default (the system font when the theme doesn't set one). The font you pick replaces the theme's own body font, such as 樱花's Songti or a theme's bundled pixel font; decorative text such as 樱花's Georgia italic tagline stays as it is. Pinyin, glosses and numbers use it too unless you pick a font for them.
- **候选英文字体 (Candidate Latin font)**: a separate font for Latin letters, digits and English punctuation in the candidate window; the same as the candidate font by default.
- **拼音字体 (Pinyin font), 序号字体 (Index font)**: change only the pinyin line, or only the numbers and page number; the same as the candidate font by default. Once you pick one, its letters and digits use that font too instead of the candidate Latin font.
- **译文字体 (Gloss font)**: changes glosses only; the same as the candidate font by default.
- **译文英文字体 (Gloss Latin font)**: Latin letters, digits and English punctuation in glosses. By default it follows the gloss font if you picked one, otherwise the candidate Latin font.
- **These fonts are remembered per theme**: a font you pick applies only to the current theme; switching to another theme or importing a new one keeps each theme's own settings.
- **Candidate size, gloss size**: the theme's sizes by default, following the new theme when you switch.
- **Pinyin size, index size**: until you change them, numbers scale with the candidate size, and pinyin follows whatever the theme uses: the gloss size in some themes (such as 青简绿), the candidate size in others (such as 樱花). Once changed, each keeps its own size.
- **Candidate, pinyin, gloss and index weight**: 100 thinnest, 400 regular, 500 medium, 700 bold, in steps of 50; all follow the theme by default and don't affect each other. If a font doesn't have a given weight, the nearest one is used, so with some fonts a step or two makes no visible difference.
- **恢复主题字号与粗细 (Restore theme sizes and weight)**: each of the four groups has one, and it restores only that group; the fonts you picked stay.
 - **Candidate window size**: on Linux, adjustable under 外观 → 候选 (Appearance → Candidates), 75%–150%, 100% by default. Text, spacing and shadow scale together; the same setting is `[general] candidate_window_size` in the configuration file. It applies only with the Qingjian renderer.
 - **Pinyin size, index size**: until you change them, numbers scale with the candidate size, and pinyin follows whatever the theme uses: the gloss size in some themes (such as 青简绿), the candidate size in others (such as 樱花). Once changed, each keeps its own size.
 - **Candidate, pinyin, gloss and index weight**: 100 thinnest, 400 regular, 500 medium, 700 bold, in steps of 50; all follow the theme by default and don't affect each other. If a font doesn't have a given weight, the nearest one is used, so with some fonts a step or two makes no visible difference.
 - **恢复主题字号与粗细 (Restore theme sizes and weight)**: each of the four groups has one, and it restores only that group; the fonts you picked stay.

In the Windows Start menu and taskbar search, a gloss can use only one font: the first of the gloss Latin font, the gloss font, the candidate Latin font and the candidate font that has all of its characters. Candidate words there use only the candidate font.

## Motion

With 过渡动画 (Transition animation) off, the highlight jumps straight into place and decorations that keep moving in a theme stop too. Animations also don't play when the system's Reduce Motion is on.

## Interface language

The “文A” item at the bottom left of the Settings window (showing the current language in its own name) sets the language of Settings and of the candidate window's menus and messages: Simplified Chinese, Traditional Chinese, English, Japanese, Spanish, Vietnamese or German, Simplified Chinese by default; choose 跟随系统 (Follow system) to use the system language (English if the system language isn't one of these).
It only changes the interface text, not typing, candidates or translations.
