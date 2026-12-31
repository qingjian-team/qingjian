---
title: Pinyin schemes and fuzzy pinyin
order: 5
description: "Choosing full pinyin, one of nine double pinyin schemes or Dachen Zhuyin; turning on the ten fuzzy pinyin pairs and your own rules, and how they're ranked; how the double pinyin schemes differ, and key hints; keys for Dachen Zhuyin."
---

## Choosing a scheme

设置 → 输入 (Settings → Input) has two independent settings:

| Setting | Options |
| --- | --- |
| 拼音 (Pinyin) | Full pinyin (default), Xiaohe, Ziranma, Microsoft, Sogou, Zhineng ABC, Xiaolang, Shoudao, Pinyin Jiajia and Ziguang double pinyin, plus [double pinyin schemes you make yourself](../advanced/custom-schemes.md#Custom-double-pinyin-schemes); Dachen Zhuyin; Off |
| 形码 (Shape-based) | Off (default), Wubi (86 edition), plus shape-based schemes you make yourself; see [Wubi and mixed input](wubi.md) |

Each can be on by itself, or both can be on at once (that's mixed input). They can't both be off: when one is off, the other's Off option is greyed out.
Full pinyin, double pinyin and Zhuyin share the same dictionary, sentence conversion and typing habits, so what Qingjian has learned still applies after you change schemes. The Chinese/English switch doesn't depend on the scheme.

## A few spellings in full pinyin

- `lue` / `nue` are equivalent to `lve` / `nve`; `v` after j / q / x / y is accepted too (`tiqv` → 提取), including with a final (`xvexi` → 学习, `jvan` → 卷, `yvn` → 云). The pinyin line spells ü the way Hanyu Pinyin does: `ü` after l and n (typing `lve` or `lue` shows `lüe`, `nv` shows `nü`), and `u` after j / q / x / y (typing `qv` shows `qu`, `jvan` shows `juan`). Pinyin decoded from shuangpin and the nine-key pinyin line are shown the same way.
- 嗯 is typed as `en` by convention (`enen` → 嗯嗯); `ng` on its own also gives 嗯, but use `en` when it's joined to other pinyin. Likewise `hng` on its own gives 哼, and 噷 is among the candidates for `hm`.
- In shuangpin, `ng` on its own (the neng keys in every scheme) keeps 能 first with 嗯 second.
- `lo` shares its key sequence with `luo` and is treated as luo.

## Fuzzy pinyin

Ten pairs: z/zh, c/ch, s/sh, n/l, f/h, l/r, an/ang, en/eng, in/ing, eng/ong. All are off by default.

Tick them under 设置 → 输入 → 模糊音 (Settings → Input → Fuzzy pinyin); on macOS you can also tick them in the 模糊音 (Fuzzy pinyin) submenu of the input method menu. With z/zh on, `zi` also gives 知 / 之; with f/h on, `kaiha` also gives 开发.
Words matching what you actually typed still come first, followed by fuzzy matches. The four final pairs only apply to complete syllables. Not available when Pinyin is set to Off.

### Custom rules

You can add pairs beyond these ten: under 设置 → 输入 → 模糊音, write them in 自定义规则 (Custom rules) as sound=sound, separated by spaces, and press Enter.

- Two initials: `zh=j`, so `ji` also gives 知.
- Two finals: `ian=iang`, so `xian` also gives 想. Like the built-in final pairs, this only applies to complete syllables.
- Two whole syllables: `fa=hua`, so `hua` also gives 发; other syllables aren't affected.

Added rules appear after the ten above and can be ticked on or off at any time; delete one from the box to remove it. Anything that can't be read (an initial paired with a final, a misspelled syllable) isn't added, and a note says so. In the config file they're `custom` (all rules) and `custom_off` (the ones turned off) under `[fuzzy]`; see [Config file](../advanced/config-file.md).

## Double pinyin

Nine schemes: Xiaohe, Ziranma, Microsoft, Sogou, Zhineng ABC, Xiaolang, Shoudao, Pinyin Jiajia, Ziguang.

- By default both the app's input box and the pinyin line in the candidate window show the decoded full pinyin (`nihc` → `ni'hao`). 设置 → 输入 (Settings → Input) has two switches, one for each: with 输入框显示按键 (Show keys in the input box) on, the app's input box shows the keys you typed, with `'` between syllables (`nihc` → `ni'hc`); with 候选窗显示按键 (Show keys in the candidate window) on, the pinyin line in the candidate window shows the keys you typed. Turn both on to show keys in both places. When the first candidate is an English word it is shown whole (`hello`), and pressing Return commits the keys you typed without the added `'`. 候选窗显示按键 is available on macOS, Windows and Linux; with IBus on Linux the candidate window has no pinyin line, so the switch has no effect. Typing habits are recorded by the decoded full pinyin.
- Double pinyin supports fuzzy pinyin too. With s/sh on, `sd` in Ziranma / Microsoft / Sogou and `sl` in Xiaohe find 双.
- When no opening syllable can be formed or the tail cannot be decoded, it falls back to single-key initials (including zero-initial lead keys) and hybrid readings: Pinyin Jiajia `im` → 什么, `zm` → 怎么, Xiaohe `ab` → 安保, `eh` → 二号, `zgrm` → 中国人民. Input that decodes cleanly as full double pinyin is unaffected.
- Double pinyin supports two layers of typo tolerance: invalid broken tails trigger adjacent transposition and neighbor-key correction, and valid-but-nonsense physical neighbor-key slips of 2+ syllables (e.g. Xiaohe `njhc` → 你好, `womg` → 我们) are rescued in the sentence lattice while keeping fluent as-typed words and sentences intact (`nihv` → 你会).
- Multi-character words picked via full double pinyin also feed back into abbreviated pinyin ranking (shared with full pinyin for non-retroflex words, ranked below direct abbreviated picks, and retracted on backspace).
- In double pinyin, v / u / i are all syllable keys, so calculations and asking about characters start with `Shift + V` and `Shift + U` instead; see [Dates, calculations and special characters](shortcuts.md#Changing-the-prefix-letters).

**Full pinyin too** (off by default): when turned on under 设置 → 输入 (Settings → Input), full pinyin works alongside the double pinyin scheme, and both styles can be mixed within one input. It suits a computer shared by double pinyin and full pinyin typists: both `nihao` and `nihc` give 你好, and `kaifh` (full pinyin first, double pinyin second) gives 开发. When both readings cover the whole input, their sentence scores decide the order rather than always putting the double pinyin reading first; with the switch off, only the chosen scheme is read.

**Always allow abbreviated pinyin** (off by default): when turned on under 设置 → 输入 (Settings → Input), single-key initials can mix with complete double-pinyin syllables even when the keys already form valid full double-pinyin syllables. For example, in Xiaohe `jsji` yields 计算机 (`j + s + ji`), `womfjsji` yields 我们计算机, and 2-key codes like `zg` / `bj` / `wd` keep common full-syllable single characters first while placing high-frequency abbreviated words (中国 / 北京 / 我的) right behind them on the first page; common full double-pinyin words (`nihc`, `dajx`, `womf`) stay first.

How the schemes differ:

- **Zero initial**: Xiaohe / Ziranma write the `aa` `ai` `ah` family (a, ai, ang); Microsoft / Sogou write `o` + the final key (`oa` `ol` `oh`); Zhineng ABC also writes `o` + the final key, but using its own final table (ei is `oq`, not `oz`), and doesn't accept doubled vowels (`aa` is zha, `ee` is che); Ziguang likewise only writes `o` + the final key (`oa` `or` `oj`) and accepts neither doubled vowels nor doubled finals; Xiaolang writes `aa` `ai` `ah` `ao`, `uu` (e), `ui` (ei), `un` (en/eng), `ur` (er), `oo` (o), `ou` (ou).
- **The `;` key**: in Microsoft / Sogou / Ziguang, `;` is ing: when an initial is left on its own at the end of the pinyin, `;` acts as pinyin (`x;` → xing); otherwise it's still punctuation.
- **ü**: in Microsoft / Sogou the ü key is `y`: `ny` / `ly` give 女 / 绿, and `jy` / `qy` / `xy` / `yy` decode to ju / qu / xu / yu; the usual `ju` / `qu` / `xu` / `yu` still work. Other schemes also accept their ü key combined with j / q / x / y, but an existing reading of the same keys takes priority (Microsoft `jv` is still jue, Xiaolang `jv` is still jing).
- **Zhineng ABC**: the retroflex initials are `a` for zh, `e` for ch and `v` for sh (`ai` → zhi, `ei` → chi, `vi` → shi).
- **Xiaolang**: the retroflex initials are `e` for zh, `i` for ch and `v` for sh; `x` is ü (`lx` → lü, `nx` → nü, `jx` → ju); `v` doubles as the finals uai and ing; finals not in the key table are typed with their full-pinyin keys. Syllables that share a code, such as `en` / `eng` (`un`), `dia` / `dai`, `lia` / `lai` and `nen` / `niang`, are all offered and compete in candidates and sentences.
- **Shoudao**: the retroflex initials are `v` for zh, `i` for ch and `e` for sh; zero-initial syllables double the first letter or follow full pinyin (`aa` `ai` `an` `ao` `oo` `ou` `en` `er`), ang is `ay`, and e / ei / eng are led by `u` (`ue` `ui` `uf`); ue is on `l` (`jl` → jue) and üe has its own key `b` (`lb` → lüe). `den` / `dia` share a code (`dk`), and both are offered in candidates and sentences.
- **Pinyin Jiajia**: the retroflex initials are `v` for zh, `u` for ch and `i` for sh (ch / sh are the reverse of Xiaohe and Ziranma); frequent finals sit on the home row: ai→S, ao→D, an→F, ang→G, ei→W, en→R, eng→T, with ing on `q`; ü is on `v` (`nv` 女, `lv` 绿) and üe on `x` (`jx` → jue, `nx` → nüe); zero-initial syllables are mainly doubled (`aa` `as` `af`, `ee` `er` `eq`, `oo` `op`; note that en is `er` and er is `eq`), with the o prefix also accepted (`oa` `oe`); the `;` key isn't used.
- **Ziguang**: the retroflex initials are `u` for zh, `a` for ch and `i` for sh (`ui` → zhi, `ai` → chi, `ii` → shi; `a` and `i` double as finals); `;` is ing; ü is on `v` (`nv` 女, `lv` 绿), and üe shares `n` with ue and ui (`jn` → jue, `yn` → yue, `gn` → gui); zero-initial syllables are only `o` + the final key, with neither doubled vowels (`aa` is cha) nor doubled finals `ii` `uu` (those are shi and zhu).

If a layout doesn't suit your hands, or the scheme you want isn't listed, you can make your own; see [Custom schemes and code tables](../advanced/custom-schemes.md#Custom-double-pinyin-schemes) (macOS, Windows, Linux).

### Key hints

If you can't remember the layout, the candidate window can show a keyboard for the current scheme next to it: each key is labelled with its final, and retroflex initials (zh / ch / sh) that occupy a key are shown at its top right. After you type an initial, keys that complete a syllable turn green and show that syllable; keys that can't are dimmed.

Choose under 键位提示 (Key hints) in 设置 → 输入 (Settings → Input):

- **卡住时显示 (When stuck)**: appears only when you pause partway through or type a key that can't form a syllable, so you won't see it while typing smoothly. Once it appears it stays for the rest of that input and closes after you commit.
- **一直显示 (Always)**: shown the whole time you're typing.

键位提示大小 (Key hint size) and 键位提示不透明度 (Key hint opacity) set the keyboard's size and opacity. The keyboard is placed on the side of the candidate window facing away from the cursor so it doesn't cover the line you're typing; if it doesn't fit anywhere, it isn't shown that time.
Supported on macOS and Windows; on Windows, the candidate window must be drawn by Qingjian's renderer (the default). Wubi's radical chart uses the same settings; see [Wubi and mixed input](wubi.md#Radical-chart).

## Dachen Zhuyin

Supported on Windows, macOS and Linux (Android also has a Zhuyin keyboard). With 拼音 (Pinyin) set to 大千注音 (Dachen Zhuyin) under 设置 → 输入 (Settings → Input), you type Zhuyin symbols on the Dachen keyboard layout, and candidates share the same dictionary as full pinyin. While typing, the keys become:

| Action | Keys |
|---|---|
| Commit the highlighted candidate | `Enter` (on Windows and Linux you can change it in the shortcut settings) |
| Commit the Zhuyin symbols as typed | `Shift + Enter` |
| First tone / neutral tone | `Space` (press `Space` again after the tone to pick) |
| Tones and symbols (keep typing, don't pick) | Main-keyboard number keys, `-` `;` `,` `.` `/` |
| Common punctuation (avoiding the final keys) | `Ctrl + ,` (，), `Ctrl + .` (。), `Ctrl + ;` (；), `Ctrl + /` or `Ctrl + '` (、), `Ctrl + -` (——) |
| Type digits and operators directly | Numeric keypad digits and operators |

The Dachen keyboard assigns the main-keyboard number keys and `- ; , . /` to Zhuyin symbols and tones, so with Zhuyin the number keys don't pick words directly (after moving to a candidate with the arrow keys, numbers pick); use `Enter` to pick. `Space` adds the first tone when the tone is missing; after the tone, `Space` picks. For the punctuation those keys take over, use `Ctrl + , . ; / ' -`; digits can come from the numeric keypad.
For a syllable typed with a tone, words with that tone come first (ㄇㄚ with the first tone gives 妈 first, ㄇㄚˇ gives 马 first), and sentences are converted by tone too (ㄨㄛˇ ㄒㄧㄤˇ ㄇㄞˋ gives 我想卖); without a tone there's no restriction.
