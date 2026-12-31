---
title: Custom themes
order: 3
description: "Making your own candidate-window theme: where to put it, changing colours on top of a built-in theme, and how to write gradients and images, shadows, sizes and weights, fonts, text outlines, decorations, input status, the floating status bar, the symbol panel, key hints, transitions and looping animations, and when changes take effect."
---

A theme decides how the candidate window looks. A theme looks the same on macOS and Windows, and only applies when 设置 → 外观 → 渲染引擎 (Settings → Appearance → Rendering engine) is set to 青简渲染器 (Qingjian renderer).
For choosing a built-in theme, see [Appearance and themes](../personalize/appearance.md#Themes); this page is for people who want to make their own. Theme files are written in JSON.
On Linux, Fcitx draws the candidate panel, so themes and text sizes only affect how the settings app itself and its preview look for now.

## Where to put it

Custom themes go in the `custom/themes` folder of the [data folder](data-files.md#Data-files), one folder per theme, each containing a `theme.json` (packaged `.qjt` / `.zip` themes can also be imported and applied via 设置 → 外观 → 导入主题 (Settings → Appearance → Import theme)):

```text
themes/
└── pink/
    └── theme.json
```

The simplest approach is to start from a built-in theme and change a few colours. Here is a theme with a pink highlight:

```json
{
  "extends": "qingjian",
  "schema": 1,
  "meta": { "id": "pink", "name": "Pink" },
  "variables": {
    "accent": { "light": "#ffb7d5", "dark": "#b0507a" },
    "hl_text": "#ffffff"
  }
}
```

- `theme.json` can contain comments (`//` to the end of the line, or `/* … */`), and a trailing comma after the last item of an object or list is fine.
- When a theme grows long, you can move parts of it into separate files; see [Splitting a theme into files](#Splitting-a-theme-into-files).
- `extends` names the base theme: `qingjian` (青简绿), `system-blue` (系统蓝), `wechat` (微信绿), `sujian` (素笺), `glass` (玻璃), `slate` (墨岩), `sakura` (樱花), `dafeiyu` (大肥鱼), `miku` (初音未来) or `bocchi` (波奇酱). Anything you don't write is taken from the base theme, and the base theme's images don't need to be copied into your folder. Without `extends`, 青简绿 is the base.
- `meta.id` must be the same as the folder name, can't be the same as a built-in theme, and can't be `system`, `light` or `dark`; `meta.name` is the name shown in the theme list.
- When you modify someone else's theme, give it a new `meta.id` first (and rename the folder to match). If the id is the same as a theme listed under 获取更多主题 (Get More Themes), Qingjian treats them as the same theme: updating overwrites your changes, and removing it no longer asks for confirmation.
- If the theme uses something that only a later Qingjian supports (such as `"repeat": "round"` for image fills below), add the lowest version to `meta`, like `"min_qingjian": "0.4.2"`. From 0.4.2 on, Qingjian checks it when you import a theme package and asks you to update first if your version is too old; earlier versions don't know this key and may not be able to show the theme.
- Colours are written as `#rrggbb`, or `#rrggbbaa` with opacity; written as `{ "light": …, "dark": … }`, the light and dark appearances each use one.

Colours you can change:

| Name | Used for |
|---|---|
| `surface` | Window background |
| `accent` | Background of the highlighted candidate |
| `text` | Candidate words |
| `gloss` | Glosses, the pinyin line |
| `faint` | Numbers, part of speech, page number |
| `fresh` | Glosses of new words |
| `cloud` | Cloud candidates and the cloud icon |
| `status_accent` | The current mode and active full-width punctuation on the Windows floating status bar |
| `hl_text`, `hl_gloss`, `hl_faint`, `hl_fresh`, `hl_cloud` | The matching colours within the highlighted row |
| `kb_board`, `kb_function`, `kb_brand` | The phone keyboard's background, function keys and Enter key (worked out from `surface` and `accent` if not given) |

## Splitting a theme into files

`theme.json` holds the name, colours, fonts and shared components. Parts such as the candidate window and the status bar can each go in a file of their own, in the same folder as `theme.json`:

| File | What it holds |
| --- | --- |
| `candidates.json` | The candidate window (`windows` in `theme.json`) |
| `status_bar.json` | The floating status bar (`status_bar`) |
| `panel.json` | The symbol panel (`panel`) |
| `keyboard.json` | The key-hint keyboard (`keyboard`) |
| `menu.json` | The right-click menu (`menu`) |

- Write the contents of that part directly, without wrapping them again. For example, `status_bar.json` contains `{ "radius": 12 }`, not `{ "status_bar": { "radius": 12 } }`.
- The rules are the same as for `extends`: anything you don't write comes from `theme.json` and the base theme, and a list such as `children` is replaced as a whole.
- These files are all optional; a single `theme.json` is enough.
- If there's a mistake, the runtime log says which file it's in, and on which line or in which item.

## Gradients and images

Besides solid colours, parts such as the window and the highlight can be filled with gradients or images; images go in the theme folder, in PNG, JPG, WebP or SVG (JPG or WebP keeps photo backgrounds small; use PNG, WebP or SVG for transparency). For example, to replace the window background with a stretchable frame image:

```json
"windows": {
  "vertical": {
    "fill": { "image": "images/frame.png", "slice": [16, 16, 16, 16], "scale": 2 }
  }
}
```

- `slice` is the width of the image's four edges (top, right, bottom, left) that aren't stretched, in image pixels: when the window grows, the corners keep their shape and only the middle stretches. Without it, the whole image stretches.
- `scale` says what resolution the image is; write 2 for an image drawn at 2× size.
- With `"repeat": "round"`, the edges and middle are tiled with whole copies instead of stretched: the count is rounded to the nearest whole number and each copy is scaled slightly to fill the length exactly. Use it for repeating patterns such as airmail stripes, film sprocket holes or stitching, which then keep their shape along the edge without half copies at the ends. Without `slice`, the whole image is tiled, which suits fabric or paper textures. The default is `"stretch"`.
- SVG images are sharp at any scale and need no `scale`. Their width and height are the displayed size (in points), and `slice` uses the same unit; draw them at their actual size, since oversized drawings use more memory.
- Text in SVG isn't displayed, so convert it to outlines before exporting; bitmaps embedded in an SVG and external files it references aren't displayed either, so use separate PNGs for bitmaps.
- Gradients are written as `{ "linear": 90, "stops": ["#ffb7d5", "#ffffff"] }` (an angle of 90 runs left to right).
- A fill can differ by appearance: `{ "light": { "image": "images/day.svg" }, "dark": { "image": "images/night.svg" } }`, with any of the fills above (color, gradient or image) on each side.
- If the background is a light image, text becomes hard to read in the dark appearance: give the dark appearance its own image as above, or add `"appearance": "light"` to `meta` to keep the theme light at all times.

## Shadows

Parts such as the window and the highlight can have drop shadows (`drop-shadow`) or inner shadows (`inner-shadow`), written in `effects`; several layers can be stacked. For example, to make the window shadow lighter and give the highlight bar a pink drop shadow:

```json
"windows": {
  "vertical": {
    "effects": [{ "type": "drop-shadow", "y": 4, "blur": 10, "color": "#00000030" }]
  }
}
```

- `x` and `y` are offsets (positive is right and down), `blur` is how blurred it is, and `spread` expands the shadow outward (shrinks it inward for inner shadows), all in points; 0 if omitted.
- Shadows follow the shape: a rounded window has a rounded shadow, a border image casts a shadow along its transparent edges, and text can have a drop shadow too.
- The window shadow is the window's own drop shadow; write `"effects": []` to remove it.

## Sizes and weights

`text.styles` has four common kinds of text: `candidate` (candidate words), `annotation` (glosses), `index` (numbers and the page number) and `preedit` (the pinyin line). Among the built-in themes, 青简绿 and the themes based on it have no `preedit`, and their pinyin line uses `annotation`; to style pinyin separately, just add `preedit` to `text.styles` (from 0.4.3; earlier versions also need the `font` of the pinyin node set to `"preedit"`). Pinyin in the phone candidate bar isn't affected and stays the same as glosses. Each can change its size `size`, line height `line_height` and weight `weight`:

```json
"text": {
  "styles": {
    "candidate": { "size": 18, "line_height": 22, "weight": "medium" }
  }
}
```

Weights are `light`, `regular`, `medium`, `semibold`, `bold`, or a number from 100 to 900. If the system font doesn't have a given weight, the nearest one is used.

When 候选字号 (Candidate size) or 译文字号 (Gloss size) is changed in Settings, it overrides the theme's `candidate` and `annotation` sizes, and line heights scale in proportion; `index`, `preedit` and table row heights scale along with the candidate size so that rows line up. If the user sets 拼音字号 (Pinyin text size) or 序号字号 (Index text size), that size is used instead, whichever style the pinyin node borrows. Cells in a table row are aligned automatically on the text baseline, so themes don't need to adjust margins for different sizes. The floating status bar scales as a whole in proportion to the candidate size, which themes don't need to handle. Other styles you name yourself in the theme aren't affected. When 候选字粗细 (Candidate text weight) is set, only the `candidate` style's weight changes; 序号粗细 (Index text weight) changes only the `index` style, and 译文粗细 (Translation text weight) and 拼音粗细 (Pinyin text weight) change only gloss nodes (`"type": "annotation"`) and pinyin nodes (`"type": "preedit"`). Nodes that set their own `weight` keep it.

## Fonts and italics

Each kind of text can use a different font, written as `family`; italics are `"style": "italic"`. A `family` written under `text` is used by all text that doesn't set its own font:

```json
"text": {
  "family": ["PingFang SC", "system"],
  "styles": {
    "candidate": { "size": 18, "line_height": 22, "family": ["Songti SC", "STSong", "system"] },
    "annotation": { "size": 12, "line_height": 15, "family": "Georgia", "style": "italic" }
  }
}
```

- `family` is one font name, or several in order, of which the first installed one is used. `system` means the font chosen under 设置 → 外观 → 候选字体 (Settings → Appearance → Candidate font) (the system font if none is chosen); it's also used when none of the fonts are installed.
- When the user picks a font in Settings, it replaces the `family` under `text` and the `family` on `candidate`, `annotation`, `index` and `preedit`; other styles (taglines, decorations) keep what the theme wrote.
- Write the font family name, the English name shown in the system's font list, such as `Songti SC`, `Microsoft YaHei` or `Georgia`. macOS and Windows have different fonts, so list names for both if it should look good on both.
- Characters a font doesn't have (such as Chinese characters in an English font) are filled in from the system font automatically.
- If a font has no italic, the regular style is slanted instead; that's also how italics for Chinese characters are produced.

A theme can also bring its own fonts: put them in the theme folder, list them at the top level of `theme.json`, and set `family` to the font's own family name:

```json
"fonts": [{ "file": "fonts/LXGWWenKai-Regular.ttf" }],
"text": { "styles": { "candidate": { "size": 18, "line_height": 22, "family": "LXGW WenKai" } } }
```

TTF, OTF and TTC are supported, up to 32 MB per file. Only bundle fonts whose license allows redistribution (such as LXGW WenKai under the OFL); for fonts that come with the system, just write the name and don't copy them into the theme.

## Characters that differ from the first choice

When sentences or other long candidates look alike, Qingjian shows the characters that differ from the first choice in another colour. The colour is written on the candidate text:

```json
{ "type": "text", "bind": "text", "font": "candidate", "color": "@text",
  "diff": { "if": "highlighted", "then": "@hl_diff", "else": "@diff" } }
```

The built-in themes all define the variables `diff` and `hl_diff`, so a theme based on one of them only needs to change those two. If you write a candidate text node from scratch without `diff`, the whole candidate is one colour. Users can also turn this off for every theme with 候选差异字高亮 (Highlight differing characters) in Settings (`[general] candidate_diff_highlight = false`).

## Text outlines

Candidate words, glosses and the pinyin line can have an outline, written on the text in question: `"stroke": { "width": 1.5, "color": "#c2386b" }`, with `width` in points.
The outline widens outward from the glyphs and doesn't change where the text sits. The colour can depend on whether the row is highlighted, for example to outline only the highlighted candidate:

```json
"stroke": { "width": 1.5, "color": { "if": "highlighted", "then": "#c2386b", "else": "#00000000" } }
```

Text shadows and glows use the shadow syntax: add `effects` to the text; for example `[{ "type": "drop-shadow", "blur": 4, "color": "#e85a8c" }]` gives a pink glow.
Colour emoji aren't outlined.

## Decorations that stick out of the window

A decoration image can poke out past the edge of the candidate window (such as a little character lying on a corner of the window). Add an absolutely positioned frame to the window's `children`; negative `inset` values (distances from the top, right, bottom and left edges of the window) extend it outside:

```json
{ "type": "frame", "position": "absolute", "inset": [-24, -24, "auto", "auto"], "width": 48, "height": 48,
  "fill": { "image": "images/cat.png", "scale": 2 } }
```

The example sticks out 24 points at the top right. The candidate window is still positioned at the cursor by the window itself, so decorations don't affect its position; near the edge of the screen, a decoration may end up off-screen. Decorations don't block the mouse.

On the other hand, small things that drift around inside the window (snowflakes, falling leaves, fireflies) should only appear inside it. With few candidates the window gets narrower, and decorations placed at fixed distances end up outside it, as if floating on the screen. Put them in a frame that fills the window and has `"clip": true`, and whatever falls outside the frame isn't drawn:

```json
{ "type": "frame", "position": "absolute", "inset": [0, 0, 0, 0], "radius": 12, "clip": true,
  "children": [
    { "type": "use", "component": "snowflake", "inset": [10, "auto", "auto", 420] }
  ] }
```

`clip` cuts the corners to this frame's `radius`; use the same radius as the window so that nothing shows at the corners. Keep decorations that should stick out of the window outside this frame.

## Separating part of speech and meaning

By default the gloss is laid out on one line (`n. pure letters · …`). To put the part of speech and the meaning on separate lines, write two annotation nodes in the candidate, using `tones` to choose which kinds of content each one draws and `senses` to draw only the first few senses:

```json
{ "type": "annotation", "bind": "annotation", "font": "annotation", "tones": ["pos"], "senses": 1, "height": 15,
  "gloss": "@gloss", "fresh": "@fresh", "faint": "@faint" },
{ "type": "annotation", "bind": "annotation", "font": "annotation", "tones": ["gloss", "fresh"], "senses": 1,
  "gloss": "@gloss", "fresh": "@fresh", "faint": "@faint" }
```

- `tones` can be: `pos` (part of speech), `gloss` (meaning), `fresh` (meaning of a new word), `separator` (the ` · ` between senses), `faint` (Japanese kana readings), `code` (auxiliary code). Without it, everything is drawn.
- Some candidates have no part of speech (such as emoji); give the part-of-speech line a `height` so it keeps its space even when empty and the columns line up.
- The colours of the part of speech and separator can be set separately with `pos` and `separator`; otherwise `faint` is used.

## Showing input status

The candidate window can show which language you're typing (中, 英 or 越), Simplified or Traditional, full-width or half-width punctuation, and the name of the input scheme.
Show the current language with `"bind": "mode.input"`, which also covers input languages added later. For the others, use `when` so that only one of two texts appears, and `"bind": "mode.scheme"` for the scheme name:

```json
{ "type": "text", "bind": "mode.input", "font": "index", "color": "@gloss" },
{ "type": "text", "text": "繁", "when": "mode.traditional", "font": "index", "color": "@gloss" },
{ "type": "text", "bind": "mode.scheme", "font": "index", "color": "@faint" }
```

- `mode.input` is the character for the current language: 中 (Chinese), 英 (English) or 越 (Vietnamese). For ways of typing such as Zhuyin or Shuangpin, see `mode.scheme`.
- `mode.english`: English mode; `mode.traditional`: Traditional output; `mode.full_width`: full-width punctuation. A leading `!` means "not".
- `when` takes one condition; `"a|b"` holds if either does. If both must hold, wrap the node in another `frame` and put one condition on each. An unknown condition is reported, with its place, when the theme is imported.
- `mode.scheme` is the scheme name, such as 全拼, 小鹤双拼 or 五笔（86） + 全拼; in `when` it means "there is a scheme name".
- These nodes go in the window's `children`; `children` has to be written out in full (writing only the new nodes replaces the original contents entirely), so copy one from a built-in theme's `theme.json` and edit it.

## Frosted glass

To let the window show what's behind it like the system's popovers, add `material` at the top level:

```json
"material": { "kind": "glass" }
```

- `kind`: `glass` is the glass effect of macOS 26 and later, replaced by frosted glass on earlier versions; `blur` is frosted glass.
- `appearance`: for `glass` the default is `auto`: the glass turns darker or lighter with what's behind it and the text switches to the theme's light or dark colors to match, so write both `light` and `dark` in `variables`;
  with `system`, the text follows the system's light or dark mode and the glass becomes frosted glass, since the new glass changes color on its own. For `blur` the default is `system`. A theme that locks its appearance in `meta` always uses that appearance.
- With it, the system draws the window's `fill` and shadow. To lay a color over the material, write a translucent color such as `"tint": "#ffffff33"`.
- On Windows 11 both `glass` and `blur` are the system's acrylic frosted glass: the text follows the system's light or dark mode rather than what's behind the window; the corner radius is fixed to the system's window corners instead of the theme's `radius`, and the system draws the shadow too. Decorations that stick out of the window also get the frosted glass under them, so don't combine them with `material`.
- On Windows 10, with the system's Transparency effects turned off, and in generated previews, the window's `fill` and shadow are drawn as before, so keep `fill` an opaque color.

## Page arrows

To make the arrows beside the page number clickable, give the node an `action`: `previous_page` or `next_page`. On a frame, the whole frame and everything in it can be clicked;
small arrows don't need to be enlarged, since the clickable area reaches a little beyond them. The side that can't turn any further can be drawn fainter with the conditions `page.previous` (there is an earlier page) and `page.next` (there is a later page):

```json
{ "type": "frame", "when": "page", "gap": 3, "children": [
  { "type": "icon", "icon": "chevron-left", "size": 9, "height": 14, "action": "previous_page",
    "color": { "if": "page.previous", "then": "@faint", "else": "@dim" } },
  { "type": "text", "bind": "page", "font": "index", "color": "@faint" },
  { "type": "icon", "icon": "chevron-right", "size": 9, "height": 14, "action": "next_page",
    "color": { "if": "page.next", "then": "@faint", "else": "@dim" } }
] }
```

- `chevron-left` and `chevron-right` are built-in arrow icons that take their color from `color`. For arrows drawn with images, put `action` on the frame that holds the image.
- Images can't change color, so to fade one write it twice: once with `"when": "page.previous"` and once with `"when": "!page.previous", "opacity": 0.4`.

## Floating status bar (Windows)

The floating status bar on the Windows desktop is set under `status_bar`. Its first cell shows the language you're typing; to show different text, write `labels`:

```json
"status_bar": {
  "labels": { "chinese": "CN", "english": "EN" }
}
```

- You can set `chinese`, `english`, `vietnamese` and `zhuyin`; the ones you leave out show 中, 英, 越 and 注.
- The cell is as wide as the widest of these texts, so the bar keeps its length when you switch.
- Needs Qingjian 0.4.2 or later. `status_bar` used to be called `status` (and its file `status.json`); the old names still work, and themes that must also support earlier versions should use them.
- When 渲染引擎 (Renderer) is set to system drawing, the bar isn't drawn by the theme and the text isn't replaced.

You can also draw the whole bar yourself, written the same way as the candidate window: write `root` under `status_bar`, and use `repeat` bound to `cells` to lay out the cells one by one (currently four: Chinese/English, punctuation, symbol panel and the settings gear; clicking a cell toggles that item):

```json
"components": {
  "status-cell": { "type": "frame", "padding": [4, 8, 4, 8], "children": [
    { "type": "text", "bind": "text", "font": "candidate",
      "color": { "if": "emphasized", "then": "@status_accent", "else": "@gloss" } },
    { "type": "icon", "icon": "gear", "when": "gear", "size": 15, "color": "@gloss" }
  ] }
},
"status_bar": {
  "root": { "type": "frame", "fill": "@surface", "radius": 8, "children": [
    { "type": "frame", "width": 24, "height": 24, "fill": { "image": "images/sakura.svg" } },
    { "type": "repeat", "bind": "cells", "component": "status-cell" }
  ] }
}
```

- Available in each cell: `text` (the cell's text, after `labels`), `emphasized` (the active mode, or full-width punctuation), `gear` (the settings gear cell), `first` / `last`.
- The whole status bar can also use `mode.english` and the others from "Showing input status" to decide what to draw.
- Decorations can sit between cells; clicking a decoration counts as the cell before it.
- Without `root`, the status bar is drawn as usual, using only the colours and sizes in `status_bar`. macOS has no floating status bar.

## Symbol panel

The layout of the symbol panel (press ↑ while composing, or open it from the status bar or a menu) is fixed: a row of groups at the top, a row of categories below it, the cells in the middle, and the name of the selected item at the bottom. A theme can change its fonts, sizes and colours under `panel`. Write only what you want to change; the rest follows 青简绿:

```json
"panel": {
  "background": { "image": "images/panel-bg.svg", "slice": [24, 24, 24, 24] },
  "highlight": "@accent",
  "pill_fill": "@cyan",
  "pill_text": "#ffffff",
  "radius": 14
}
```

- `background` (the whole panel), `pill_fill` (the current group) and `highlight` (the selected cell) can be a solid colour, a gradient or an image, written as in "Gradients and images".
- Text colours: `text` (items and the current category), `highlight_text` (the item in the selected cell; same as `text` if omitted), `label` (the other groups and categories, and item names), `hint` (key hints and row numbers) and `pill_text` (the current group).
- Other colours: `underline_color` (the line under the current category), `divider` (the line below the categories), and `close_fill` and `close_icon` (the close button at the top right).
- Fonts: `label_font`, `hint_font`, `item_font` (items shown ten to a row) and `wide_item_font` (items too wide for ten to a row, such as kaomoji).
- Sizes in points: `padding`, `radius`, `cell` (cell height, and cell width when there are ten to a row), `cell_gap`, `cell_radius`, `pill_padding_x`, `pill_padding_y`, `pill_gap`, `tab_gap`, `underline`, `section_gap`, `close_size`, `pill_radius` (corner radius of the current group's pill; fully rounded ends if omitted) and `close_radius` (corner radius of the close button; a circle if omitted).
- Drop shadows go in `effects`, written as in "Shadows".
- The panel doesn't grow or shrink with the candidate size in Settings.
- You can also add decorations; see [Decorations on the panel and keyboard](#Decorations-on-the-panel-and-keyboard).

## Key-hint keyboard

The key-hint keyboard for Shuangpin and Wubi also has a fixed layout, and is set under `keyboard`:

- `background` (the whole keyboard) and the key faces can be a solid colour, a gradient or an image: `key_fill` (normal), `pressed_fill` (the key just pressed), `next_fill` (keys you can press next) and `dimmed_fill` (keys that don't form a syllable; same as `key_fill` if omitted).
- Text colours: `key_text`, `label` (small text such as finals), `initial` (zh / ch / sh at the top right), `pressed_text`, `next_text` and `dimmed_text`.
- Sizes in points: `key_width`, `key_height`, `root_key_width` and `root_key_height` (Wubi keys), `gap`, `padding`, `radius` and `key_radius`.
- Drop shadows go in `effects`.

## Decorations on the panel and keyboard

The cells of the symbol panel and the keys of the key-hint keyboard are fixed, but you can add decorations around them: borders, images and small ornaments. Write them under `decorations`: those in `back` are drawn behind the cells and keys, and those in `front` are drawn on top of everything:

```json
"keyboard": {
  "decorations": {
    "back": [
      { "type": "use", "component": "my-frame" },
      { "type": "frame", "position": "absolute", "inset": ["auto", 22, 16, "auto"],
        "width": 42, "height": 30, "fill": { "image": "images/whale.svg" } }
    ]
  }
}
```

- They're written like the nodes in the candidate window. You can reference components with `use`, so the candidate window's border component can be used here as it is.
- Position them with `"position": "absolute"` and `inset`, relative to the outer edge of the whole panel or keyboard; negative `inset` values let them stick out a little.
- Decorations don't push cells and keys aside, and can't be clicked.

## Transition animation

When the highlight moves to another candidate, the highlight bar can slide over instead of jumping (all three built-in themes do this). Give the highlight bar a name (`id`) and add `transition`:

```json
{ "type": "frame", "id": "highlight", "transition": { "duration": 120, "easing": "ease-out" },
  "when": "highlighted", "fill": "@accent", "radius": 4 }
```

- Parts with the same name in two consecutive displays transition from their old position, size and opacity to the new ones; colours don't transition.
- `duration` is the length in milliseconds; `easing` is the speed curve: `linear`, `ease`, `ease-in` (slow, then fast), `ease-out` (fast, then slow), `ease-in-out`,
  or four numbers `[x1, y1, x2, y2]` (like CSS `cubic-bezier`).
- Animations don't play when 过渡动画 (Transition animation) is off in Settings, or when the system's reduce-motion setting is on (macOS: System Settings → Accessibility → Display; Windows: Settings → Accessibility → Visual effects → Animation effects off).

## Looping animation

Decorations can keep moving gently, such as drifting petals or a breathing glow. Add `animation` to a node and describe one cycle with keyframes:

```json
"animation": {
  "duration": 2400, "easing": "ease-in-out",
  "keyframes": [
    { "at": 0, "y": 0, "rotate": 0 },
    { "at": 0.5, "y": 3, "rotate": 20 },
    { "at": 1, "y": 0, "rotate": 0 }
  ]
}
```

- `duration` is the length of one cycle in milliseconds, and `at` is the keyframe's position within the cycle (0 to 1).
- What can move: `x`, `y` (translation, in points), `rotate` (rotation angle, around its own centre), `scale` and `opacity`. Anything not written in a keyframe stays put.
- What moves is that part together with everything inside it, without pushing other parts around.
- It loops forever by default; `"loop": false` plays it once and stops on the last frame.
- It starts from the beginning when the candidate window appears and doesn't restart while you type; it doesn't move when 过渡动画 (Transition animation) is off or reduce motion is on.

## When changes take effect

- A newly added theme appears among the theme cards after you reopen Settings.
- Changes to the theme in use: after you save `theme.json` or one of the separate files, they take effect within about a second while you're typing, so you can see your edits as you go (on Linux, the change shows in the settings app and its preview; the candidate panel follows Fcitx).
- If a theme file has mistakes, that theme doesn't appear in the list; if the theme in use can't be read, the candidate window falls back to 青简绿. The reason is recorded in the runtime log (see [Runtime logs](data-files.md#Runtime-logs)).
