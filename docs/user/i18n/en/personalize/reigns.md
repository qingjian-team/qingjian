---
title: Reign table
order: 8
---

# Reign table

A date after `v` also gets **lunar-calendar** and **reign-title** forms, at the precision
you typed:

| Input | Reign form | Lunar form |
|---|---|---|
| `v1632` (year) | 天聪六年、崇祯五年 | 农历一六三二年 |
| `v1632.6` (month) | one group for each of April and May: 天聪六年…, 崇祯五年… | 农历一六三二年四月、农历一六三二年五月 |
| `v1632.6.24` (day) | 天聪六年五月初七、崇祯五年五月初七 | 农历一六三二年五月初七 |

- A Gregorian month can span two or three lunar months; all of them are listed (`v1949.2` → 正月 and 二月, `v2000.7` → 五月, 六月 and 七月)
- Lunar forms need no table; the reign table **ships with the app** — there is nothing to import
- Reign changes follow the **lunar month**: 1 May 1644 is still lunar March and belongs to Chongzhen 17; Shunzhi 1 starts on 6 May 1644 (lunar April 1). Thus `v1644.5` spans lunar March and April and lists both reigns, while `v1644.6` lists Shunzhi only
- When several regimes coexist in one Gregorian year (Sixteen Kingdoms, Northern and Southern Dynasties, Five Dynasties and Ten Kingdoms, Song/Liao/Jin, etc.), their reigns are listed for the lunar months they cover; a reign name shared by different regimes is printed once

Examples:

```
v1949        →  农历一九四九年 / 民国三十八年
v1949.2      →  农历一九四九年正月、农历一九四九年二月
                民国三十八年、民国三十八年正月、民国三十八年二月
v1949.2.8    →  农历一九四九年正月十一 / 民国三十八年正月十一
```

## Source and licence

The table is `official/reigns/reigns` in [qingjian-dicts](https://github.com/qingjian-team/qingjian-dicts), bundled with the input method. It is compiled from the Chinese Wikipedia [List of Chinese era names](https://zh.wikipedia.org/wiki/中国年号列表) (retrieved 2026-12-17), published under **CC BY-SA 4.0**, attribution: Chinese Wikipedia contributors. It does not use the CC BY-NC-SA Shanghai Library open data, DDBC, or similar non-commercial reign tables.

The table covers the Western Han (140 BCE) through the Republic of China (1949), including regimes that coexisted in the same year. Wikipedia rows whose dates are unknown (“?”), whose title is missing, or whose start and end contradict each other were not included; the short-lived self-proclaimed monarchies of the Republican era (Hongxian, Datong, Kangde, etc.) were not included either, and one Republic of China row was added. Where Wikipedia gives only years, the reign is treated as covering the whole year; the change months for Chongzhen, Shunzhi, Kangxi and Qianlong were filled in from the historical record.

Field definitions, compilation notes and the licence text are in [`official/reigns/reigns/README.md`](https://github.com/qingjian-team/qingjian-dicts/tree/main/official/reigns/reigns) in the dictionary repository.
