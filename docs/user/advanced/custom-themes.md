---
title: 自制主题
order: 3
description: 自己做候选窗口主题：存放位置、以内置主题为底改颜色，以及渐变与图片、阴影、字号与粗细、字体、文字描边、装饰、输入状态、悬浮状态条、过渡与循环动画的写法和生效方式。
---

主题决定候选窗口的样子，macOS 与 Windows 上同一个主题显示效果一致，只在「设置 → 外观 → 渲染引擎」选「青简渲染器」时生效。
选择内置主题见 [外观与主题](../personalize/appearance.md#主题)；本页写给想自己做主题的人，主题文件用 JSON 格式书写。
Linux 版当前候选面板由 Fcitx 绘制，主题与字号暂时只影响设置程序自身的观感与预览。

## 放在哪里

自制主题放在[数据文件夹](data-files.md#数据文件)的 `custom/themes` 文件夹中，一个主题一个文件夹，文件夹里放一个 `theme.json`（从官网或他人处拿到打包好的 `.qjt` / `.zip` 主题包时，也可以在「设置 → 外观 → 导入主题」导入并启用）：

```text
themes/
└── pink/
    └── theme.json
```

最简单的写法是以一个内置主题为底，只改几种颜色。下面是一个粉色高亮的主题：

```json
{
  "extends": "qingjian",
  "schema": 1,
  "meta": { "id": "pink", "name": "粉色" },
  "variables": {
    "accent": { "light": "#ffb7d5", "dark": "#b0507a" },
    "hl_text": "#ffffff"
  }
}
```

- `theme.json` 里可以写注释（`//` 到行尾，或 `/* … */`），对象和列表的最后一项后面多一个逗号也没关系。
- 主题写得多了，可以把各部分拆到单独的文件里，见[分文件写](#分文件写)。
- `extends` 写底子主题：`qingjian`（青简绿）、`system-blue`（系统蓝）、`wechat`（微信绿）、`sujian`（素笺）、`glass`（玻璃）、`slate`（墨岩）、`sakura`（樱花）、`dafeiyu`（大肥鱼）、`miku`（初音未来）或 `bocchi`（波奇酱）。没写的部分都沿用底子主题；底子主题的图片不用拷进自己的文件夹。不写 `extends` 就以青简绿为底。
- `meta.id` 必须与文件夹名相同，且不能与内置主题重名，也不能是 `system`、`light`、`dark`；`meta.name` 是主题列表里显示的名字。
- 在别人的主题上改，先换一个 `meta.id`（文件夹名一起改）。id 与「获取更多主题」里的某个主题相同时，青简会当成同一个主题：更新会覆盖你的改动，移除时也不再确认。
- 用到了某一版青简才有的写法（比如下文图片填充的 `"repeat": "round"`）时，在 `meta` 里写 `"min_qingjian": "0.4.2"` 这样的最低版本。青简 0.4.2 起导入主题包时会检查它，版本不够就提示先更新青简；更早的版本不认识这个键，导入后可能显示不出来。
- 颜色写作 `#rrggbb` 或带不透明度的 `#rrggbbaa`；写成 `{ "light": …, "dark": … }` 时浅色与深色外观各用一个。

可改的颜色：

| 名字 | 用在 |
|---|---|
| `surface` | 窗口背景 |
| `accent` | 高亮候选的底色 |
| `text` | 候选词 |
| `gloss` | 译词、拼音行 |
| `faint` | 序号、词性、页码 |
| `fresh` | 生词的译词 |
| `cloud` | 云端候选与云朵 |
| `status_accent` | Windows 悬浮状态条上的当前模式与生效的全角标点 |
| `hl_text`、`hl_gloss`、`hl_faint`、`hl_fresh`、`hl_cloud` | 高亮那一行里对应的颜色 |
| `kb_board`、`kb_function`、`kb_brand` | 手机键盘的底板、功能键、回车键（不写就按 `surface` 与 `accent` 自动配） |

## 分文件写

`theme.json` 放名字、颜色、字体和共用组件；候选窗口、状态条这些部分可以各放一个文件，和 `theme.json` 放在同一个文件夹：

| 文件 | 写的是 |
| --- | --- |
| `candidates.json` | 候选窗口（`theme.json` 里的 `windows`） |
| `status_bar.json` | 悬浮状态条（`status_bar`） |
| `panel.json` | 符号面板（`panel`） |
| `keyboard.json` | 键位提示键盘（`keyboard`） |
| `menu.json` | 右键菜单（`menu`） |

- 文件里直接写那一部分的内容，不用再包一层。例如 `status_bar.json` 写 `{ "radius": 12 }`，不写 `{ "status_bar": { "radius": 12 } }`。
- 规则和 `extends` 一样：没写的沿用 `theme.json` 和底子主题的，`children` 这类列表写了就整组换掉。
- 只写一个 `theme.json` 也完全可以，这些文件都是可选的。
- 写错时，运行日志里会写出是哪个文件、第几行或哪一项。

## 渐变与图片

主题的窗口、高亮等部分除了纯色，还可以用渐变或图片填充，图片放在主题文件夹里，支持 PNG、JPG、WebP 与 SVG（照片类背景用 JPG 或 WebP 文件小，要透明的用 PNG、WebP 或 SVG）。例如把窗口背景换成一张可拉伸的边框图：

```json
"windows": {
  "vertical": {
    "fill": { "image": "images/frame.png", "slice": [16, 16, 16, 16], "scale": 2 }
  }
}
```

- `slice` 是图片四边（上、右、下、左）不拉伸的宽度，单位是图片像素：窗口变大时四角保持原样，只拉伸中间；不写则整张拉伸。
- `scale` 表示图片是几倍图，按 2 倍尺寸绘制的图片写 2。
- 加 `"repeat": "round"` 后，四边和中间不再拉伸，而是按整块平铺：块数取最接近的整数，每块略微伸缩，正好铺满。航空信封的斜条纹、胶片齿孔、缝线这类重复图案用它，贴边时不会变形，两端也不会出现半块。不写 `slice` 时整张图平铺，可以用来铺布纹、纸纹。缺省是 `"stretch"`（拉伸）。
- SVG 图片在任何缩放比例下都清晰，不用写 `scale`。它的宽高就是显示的大小（单位是点），`slice` 也按这个单位写；按实际大小来画，画得过大会多占内存。
- SVG 里的文字不显示，导出前请转成轮廓；SVG 里嵌入的位图和引用的外部文件也不显示，位图请单独用 PNG。
- 渐变写作 `{ "linear": 90, "stops": ["#ffb7d5", "#ffffff"] }`（角度 90 为从左到右）。
- 填充可以按外观分开写：`{ "light": { "image": "images/day.svg" }, "dark": { "image": "images/night.svg" } }`，两边各写一种上面的填充（颜色、渐变、图片都行）。
- 背景是浅色图片时，深色外观下的文字会看不清：可以像上一条那样给深色另配一张图，也可以在 `meta` 中加 `"appearance": "light"`，让主题始终使用浅色。

## 阴影

窗口、高亮等部分可以加投影（`drop-shadow`）或内阴影（`inner-shadow`），写在 `effects` 里，可以叠几层。例如把窗口阴影改淡、给高亮条加一层粉色投影：

```json
"windows": {
  "vertical": {
    "effects": [{ "type": "drop-shadow", "y": 4, "blur": 10, "color": "#00000030" }]
  }
}
```

- `x`、`y` 是偏移（向右、向下为正），`blur` 是模糊程度，`spread` 让阴影向外扩（内阴影为向里缩），单位都是点；不写为 0。
- 阴影跟着形状走：圆角窗口是圆角阴影，边框图片按图片的透明边投影，文字也可以加投影。
- 窗口阴影就是窗口本身的投影，写 `"effects": []` 可以去掉。

## 字号与粗细

`text.styles` 里常用的文字有四种：`candidate`（候选词）、`annotation`（译词）、`index`（序号与页码）、`preedit`（拼音行）。内置主题里，青简绿和以它为底的主题没有 `preedit`，拼音行用的是 `annotation`；要单独改拼音，在 `text.styles` 里加上 `preedit` 就行（0.4.3 起；更早的版本还要把拼音节点的 `font` 写成 `"preedit"`）。手机候选条的拼音不受影响，仍与译词一样。每种可以改字号 `size`、行高 `line_height` 与粗细 `weight`：

```json
"text": {
  "styles": {
    "candidate": { "size": 18, "line_height": 22, "weight": "medium" }
  }
}
```

粗细写 `light`（细）、`regular`（常规）、`medium`（中等）、`semibold`（半粗）、`bold`（粗），或 100–900 的数字。系统字体没有某一档粗细时，用最接近的一档。

设置里改了「候选字号」「译文字号」时，盖过主题里 `candidate`、`annotation` 的字号，行高按同样比例缩放；`index`、`preedit` 与表格行高跟着候选字号一起缩放，同一行才对得齐；用户单独设了「拼音字号」「序号字号」时用设的，拼音节点不管借用哪种样式都一样。表格一行里的各格按文字底线自动对齐，主题不用为不同字号调边距。悬浮状态条按候选字号的比例整体缩放，主题不用管。主题里其它自己起名的样式不受影响。设置里调了「候选字粗细」时只换 `candidate` 样式的字重，「序号粗细」只换 `index` 样式的，「译文粗细」「拼音粗细」只换译文节点（`"type": "annotation"`）、拼音节点（`"type": "preedit"`）的；节点上自己写了 `weight` 的不变。

## 字体与斜体

每种文字可以用不同的字体，写 `family`；斜体写 `"style": "italic"`。写在 `text` 下的 `family` 是没单独写字体的文字都用的：

```json
"text": {
  "family": ["PingFang SC", "system"],
  "styles": {
    "candidate": { "size": 18, "line_height": 22, "family": ["Songti SC", "STSong", "system"] },
    "annotation": { "size": 12, "line_height": 15, "family": "Georgia", "style": "italic" }
  }
}
```

- `family` 写一个字体名，或按顺序写几个：用第一个装了的。`system` 表示「设置 → 外观 → 候选字体」里选的字体（没选就是系统字体）；一个都没装时也用它。
- 用户在设置里选了字体时，`text` 下的 `family` 和 `candidate`、`annotation`、`index`、`preedit` 上写的 `family` 都让给那个字体；别的样式（标语、装饰字）照主题写的。
- 字体名写字族名，即系统字体列表里显示的英文名，如 `Songti SC`、`Microsoft YaHei`、`Georgia`。macOS 与 Windows 的字体不同，两边都要好看时把两边的名字都写上。
- 字体里没有的字（比如英文字体遇到汉字）自动用系统字体补上。
- 字体没有斜体时，把正体倾斜显示；汉字的斜体也是这样来的。

字体也可以随主题带：放进主题文件夹，在 `theme.json` 顶层列出来，`family` 写字体本身的字族名：

```json
"fonts": [{ "file": "fonts/LXGWWenKai-Regular.ttf" }],
"text": { "styles": { "candidate": { "size": 18, "line_height": 22, "family": "LXGW WenKai" } } }
```

支持 TTF、OTF、TTC，单个文件不超过 32 MB。只带许可允许再分发的字体（如 OFL 许可的霞鹜文楷），系统自带的字体只写名字、不要拷进主题。

## 和首选不一样的字

整句、长句的候选看着差不多时，青简把次选里和首选不一样的字换一种颜色。颜色写在候选词的文字上：

```json
{ "type": "text", "bind": "text", "font": "candidate", "color": "@text",
  "diff": { "if": "highlighted", "then": "@hl_diff", "else": "@diff" } }
```

内置主题都写了 `diff` 与 `hl_diff` 两个变量，继承内置主题时改这两个变量就行。自己从头写的候选词节点不写 `diff`，就整条同色、不标。用户也可以在设置里关掉「候选差异字高亮」（`[general] candidate_diff_highlight = false`）统一不标差异字。

## 文字描边

候选词、译词、拼音行的文字可以加描边，写在对应的文字上：`"stroke": { "width": 1.5, "color": "#c2386b" }`，`width` 单位是点。
描边向字的外侧加宽，不改变文字占的位置。颜色可以按是否高亮区分，例如只给高亮的候选描边：

```json
"stroke": { "width": 1.5, "color": { "if": "highlighted", "then": "#c2386b", "else": "#00000000" } }
```

文字阴影与发光用阴影的写法：在文字上加 `effects`，例如 `[{ "type": "drop-shadow", "blur": 4, "color": "#e85a8c" }]` 就是一圈粉色光晕。
彩色 emoji 不描边。

## 伸出窗口的装饰

装饰图可以探出候选窗口的边缘（比如趴在窗口角上的小角色）。在窗口的 `children` 里加一个绝对定位的框，`inset`（上、右、下、左到窗口边的距离）写负数就伸到窗口外面：

```json
{ "type": "frame", "position": "absolute", "inset": [-24, -24, "auto", "auto"], "width": 48, "height": 48,
  "fill": { "image": "images/cat.png", "scale": 2 } }
```

上例是右上角探出 24 点。候选窗口仍按窗口本身贴着光标摆放，装饰不影响位置，贴近屏幕边缘时装饰可能露在屏幕外。装饰不挡鼠标。

反过来，在窗口里四处飘的小东西（雪花、落叶、萤火虫）只该出现在窗口里面。候选少时窗口变窄，按固定距离摆的装饰会落到窗口外面，像在屏幕上乱飘。把它们装进一个铺满窗口、写了 `"clip": true` 的框，框外的部分就不画：

```json
{ "type": "frame", "position": "absolute", "inset": [0, 0, 0, 0], "radius": 12, "clip": true,
  "children": [
    { "type": "use", "component": "snowflake", "inset": [10, "auto", "auto", 420] }
  ] }
```

`clip` 按这个框的 `radius` 裁圆角，和窗口的圆角写成一样就不会露角。想探出窗口的装饰放在这个框外面。

## 词性与释义分开排

译文默认排成一行（`n. pure letters · …`）。想让词性和释义各占一行，在候选里写两个译文节点，用 `tones` 指定每个只画哪几种内容，`senses` 指定只画前几个义项：

```json
{ "type": "annotation", "bind": "annotation", "font": "annotation", "tones": ["pos"], "senses": 1, "height": 15,
  "gloss": "@gloss", "fresh": "@fresh", "faint": "@faint" },
{ "type": "annotation", "bind": "annotation", "font": "annotation", "tones": ["gloss", "fresh"], "senses": 1,
  "gloss": "@gloss", "fresh": "@fresh", "faint": "@faint" }
```

- `tones` 可写：`pos`（词性）、`gloss`（释义）、`fresh`（生词的释义）、`separator`（义项之间的 ` · `）、`faint`（日文的假名注音）、`code`（辅码）。不写全画。
- 有的候选没有词性（比如 emoji），给词性那一行写上 `height`，空着也占住位置，几列才对得齐。
- 词性和分隔符的颜色可以单独写 `pos`、`separator`，不写用 `faint`。

## 显示输入状态

候选窗口里可以显示当前在打哪种语言（中 / 英 / 越）、简体还是繁体、标点全角还是半角，以及输入方案名。
当前语言用 `"bind": "mode.input"` 直接显示，以后新加的输入语言也会跟着显示；其余用 `when` 让两个文字只出现一个，方案名用 `"bind": "mode.scheme"`：

```json
{ "type": "text", "bind": "mode.input", "font": "index", "color": "@gloss" },
{ "type": "text", "text": "繁", "when": "mode.traditional", "font": "index", "color": "@gloss" },
{ "type": "text", "bind": "mode.scheme", "font": "index", "color": "@faint" }
```

- `mode.input` 是当前语言的那个字：中、英、越（越南语）。注音、双拼这类打法看 `mode.scheme`。
- `mode.english`：英文模式；`mode.traditional`：繁体输出；`mode.full_width`：标点是全角。前面加 `!` 表示「不是」。
- `when` 一次写一个条件，`"a|b"` 表示有一个成立就行；要两个都成立，就在外面再套一个 `frame`，里外各写一个。写了不认识的条件，导入主题时会提示写在哪。
- `mode.scheme` 是方案名，如「全拼」「小鹤双拼」「五笔（86） + 全拼」；写在 `when` 里表示「有方案名」。
- 这几个节点放在窗口的 `children` 里；`children` 要整组写出来（只写新加的会把原来的内容整个换掉），可以从内置主题的 `theme.json` 复制一份再改。

## 毛玻璃

想让窗口像系统的弹出层一样透出后面的内容，在顶层写 `material`：

```json
"material": { "kind": "glass" }
```

- `kind`：`glass` 是 macOS 26 起的玻璃效果，更早的系统自动换成毛玻璃；`blur` 是毛玻璃。
- `appearance`：`glass` 缺省是 `auto`，玻璃跟着背后的内容变深变浅，文字随之换成主题的浅色或深色那一套颜色，所以 `variables` 的 `light`、`dark` 两套都要写好；
  写 `system` 时文字跟系统的浅色 / 深色模式走，玻璃会换成毛玻璃，因为新玻璃会自己变色。`blur` 缺省就是 `system`。主题在 `meta` 里锁定了外观的，始终跟锁定的外观。
- 写了之后窗口的 `fill` 和阴影交给系统来画；想在材质上叠一层颜色，写 `"tint": "#ffffff33"` 这样的半透明颜色。
- Windows 11 上 `glass` 与 `blur` 都是系统的亚克力毛玻璃：文字跟系统的浅色 / 深色模式走，不跟背后的内容变；圆角固定是系统窗口的圆角，不按主题写的 `radius`，阴影也由系统画；伸出窗口的装饰下面也会铺上毛玻璃，别和 `material` 一起用。
- Windows 10、关了系统「透明效果」，以及生成预览图时，照旧画窗口的 `fill` 与阴影，所以 `fill` 还要写成不透明的颜色。

## 翻页箭头

页码两侧的箭头要能点，给节点写上 `action`：`previous_page` 上一页，`next_page` 下一页。写在框上，整个框连同里面的内容都能点；
箭头小的话也不用特意放大，点中的范围会往外放一点。翻不动的那一侧可以画淡，条件是 `page.previous`（前面还有页）和 `page.next`（后面还有页）：

```json
{ "type": "frame", "when": "page", "gap": 3, "children": [
  { "type": "icon", "icon": "chevron-left", "size": 9, "height": 14, "action": "previous_page",
    "color": { "if": "page.previous", "then": "@faint", "else": "@dim" } },
  { "type": "text", "bind": "page", "font": "index", "color": "@faint" },
  { "type": "icon", "icon": "chevron-right", "size": 9, "height": 14, "action": "next_page",
    "color": { "if": "page.next", "then": "@faint", "else": "@dim" } }
] }
```

- `chevron-left`、`chevron-right` 是自带的箭头图标，颜色跟着 `color` 走；用图片画的箭头，在写着图片的框上写 `action` 即可。
- 图片改不了颜色，想画淡就写两份：`"when": "page.previous"` 一份，`"when": "!page.previous", "opacity": 0.4` 一份。

## 悬浮状态条（Windows）

Windows 桌面上的悬浮状态条写在 `status_bar` 下。第一格显示当前在打哪种语言，想换成别的字就写 `labels`：

```json
"status_bar": {
  "labels": { "chinese": "CN", "english": "EN" }
}
```

- 可以写 `chinese`（中文）、`english`（英文）、`vietnamese`（越南语）、`zhuyin`（注音），没写的显示「中」「英」「越」「注」。
- 这一格按写的几个字里最宽的留位置，切换时状态条不会变长变短。
- 要 0.4.2 或更新的青简。`status_bar` 以前叫 `status`（文件叫 `status.json`），旧名字照样能用；还要给更早的青简用的主题请写旧名字。
- 「渲染引擎」选了系统绘制时，状态条不按主题画，字也不换。

整条状态条的样子也可以自己画，写法与候选窗口相同：在 `status_bar` 下写 `root`，格子用 `repeat` 绑定 `cells` 一格一格展开（现在是「中 / 英」「标点」「符号面板」「设置齿轮」四格，点哪格就是切换哪一项）：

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

- 每一格里可用：`text`（这一格的文字，第一格是 `labels` 换过的）、`emphasized`（当前生效的模式或全角标点）、`gear`（设置齿轮那一格）、`first` / `last`。
- 整条状态条也能用「显示输入状态」里的 `mode.english` 等，自己决定画什么。
- 格子之间可以夹装饰，点到装饰算前一格。
- 不写 `root` 时状态条按原来的样子画，只用 `status_bar` 里的颜色与尺寸。macOS 没有悬浮状态条。

## 符号面板

符号面板（组句时按 ↑，或从状态条、菜单打开）的排法是固定的：顶上一行分组，下面一行分类，中间是格子，底下一行显示选中条目的名字。主题里能改的是字体、尺寸和颜色，写在 `panel` 下面，只写想改的几项就行，其余照青简绿：

```json
"panel": {
  "background": { "image": "images/panel-bg.svg", "slice": [24, 24, 24, 24] },
  "highlight": "@accent",
  "pill_fill": "@cyan",
  "pill_text": "#ffffff",
  "radius": 14
}
```

- `background`（整块的底）、`pill_fill`（当前分组）、`highlight`（选中的格子）可以写纯色、渐变或图片，写法同「渐变与图片」。
- 文字颜色：`text`（条目和当前分类）、`highlight_text`（选中格子里的条目，不写和 `text` 一样）、`label`（其余分组与分类、条目名字）、`hint`（按键提示和行号）、`pill_text`（当前分组的字）。
- 其余颜色：`underline_color`（当前分类下划线）、`divider`（分类下面的分隔线）、`close_fill`、`close_icon`（右上角的关闭按钮）。
- 字体：`label_font`、`hint_font`、`item_font`（一行十格时的条目）、`wide_item_font`（颜文字这类一行放不满十格的条目）。
- 尺寸（点）：`padding`、`radius`、`cell`（格子高，也是一行十格时的格宽）、`cell_gap`、`cell_radius`、`pill_padding_x`、`pill_padding_y`、`pill_gap`、`tab_gap`、`underline`、`section_gap`、`close_size`；`pill_radius`（当前分组胶囊的圆角，不写两头全圆）、`close_radius`（关闭按钮的圆角，不写是圆形）。
- 投影写在 `effects`，写法同「阴影」。
- 面板不跟设置里的候选字号变大变小。
- 还可以加装饰，见[面板和键盘的装饰](#面板和键盘的装饰)。

## 键位提示键盘

双拼、五笔的键位提示键盘排法也是固定的，写在 `keyboard` 下面：

- `background`（整块的底）和各状态的键面可以写纯色、渐变或图片：`key_fill`（平常）、`pressed_fill`（刚敲下的键）、`next_fill`（能接着敲的键）、`dimmed_fill`（拼不出音节的键，不写和 `key_fill` 一样）。
- 文字颜色：`key_text`、`label`（韵母等小字）、`initial`（右上角的 zh / ch / sh）、`pressed_text`、`next_text`、`dimmed_text`。
- 尺寸（点）：`key_width`、`key_height`、`root_key_width`、`root_key_height`（五笔键）、`gap`、`padding`、`radius`、`key_radius`。
- 投影写在 `effects`。

## 面板和键盘的装饰

符号面板和键位提示的格子、按键是固定的，但可以在上面另加装饰：边框、图片、小挂件。写在 `decorations` 下面，`back` 里的画在格子和按键后面，`front` 里的画在最前面：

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

- 写法和候选窗口里的节点一样，可以用 `use` 引用组件，候选窗口的边框组件可以直接拿来用。
- 用 `"position": "absolute"` 和 `inset` 摆位置，相对整块的外框；`inset` 写负数可以伸出去一点。
- 装饰不会挤开格子和按键，也点不中。

## 过渡动画

高亮换到另一个候选时，高亮条可以滑过去，而不是直接跳（三个内置主题都是这样）。给高亮条起个名字（`id`）并加上 `transition`：

```json
{ "type": "frame", "id": "highlight", "transition": { "duration": 120, "easing": "ease-out" },
  "when": "highlighted", "fill": "@accent", "radius": 4 }
```

- 前后两次显示中同名的部分会从旧的位置、大小、不透明度过渡到新的；颜色不过渡。
- `duration` 是时长（毫秒）；`easing` 是快慢曲线：`linear`（匀速）、`ease`、`ease-in`（先慢后快）、`ease-out`（先快后慢）、`ease-in-out`，
  或写四个数 `[x1, y1, x2, y2]`（同网页的 `cubic-bezier`）。
- 设置里关了「过渡动画」，或系统开了「减少动态效果」（macOS：系统设置 → 辅助功能 → 显示；Windows：设置 → 辅助功能 → 视觉效果 → 动画效果关闭）时不播动画。

## 循环动画

装饰可以一直轻轻地动，比如飘动的花瓣、呼吸的光晕。在节点上加 `animation`，用关键帧写它在一轮里怎么动：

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

- `duration` 是一轮的时长（毫秒），`at` 是关键帧在一轮里的位置（0 到 1）。
- 可以动的有：`x`、`y`（平移，点）、`rotate`（旋转角度，绕自身中心）、`scale`（缩放）、`opacity`（不透明度）。关键帧里没写的就保持不动。
- 动的是这个部分连同它里面的所有内容，不会挤动别的部分。
- 缺省一直循环；写 `"loop": false` 只播一次，停在最后的样子。
- 候选窗口出现时从头播，打字过程中不重播；关了「过渡动画」或开着「减少动态效果」时不动。

## 生效方式

- 新放入的主题：重新打开设置后出现在主题卡片中。
- 修改正在使用的主题：保存 `theme.json` 或分出去的文件后，在输入状态下约一秒内生效，可以边改边看（Linux 上改的是设置程序自身的观感与预览，候选面板跟随 Fcitx）。
- 主题文件写错时，该主题不出现在列表中；正在使用的主题读不进来时，候选窗口改用青简绿。原因记录在运行日志中（见[运行日志](data-files.md#运行日志)）。
