---
title: Reign table
order: 8
---

# Reign table

A date after `v` also gets **lunar-calendar** and **reign-title** forms, at the precision
you typed:

| Input | Reign form | Lunar form |
|---|---|---|
| `v1632` (year) | 崇祯五年 | 农历一六三二年 |
| `v1632.6` (month) | 崇祯五年五月 | 农历一六三二年五月 |
| `v1632.6.24` (day) | 崇祯五年五月初六 | 农历一六三二年五月初六 |

- A Gregorian month can span two or three lunar months; all of them are listed (`v1949.2` → 正月 and 二月, `v2000.7` → 五月, 六月 and 七月)
- Lunar forms need no table; reign forms need one (see below)
- The year a dynasty changes is split by month: before March 1644 it is still Chongzhen,
  from April it is Shunzhi

## Why you supply the table

Ready-made reign tables (Shanghai Library open data, DDBC and others) are published under
**CC BY-NC-SA**, which conflicts with this program's GPL-3.0-or-later licence: the
non-commercial clause alone rules it out. So the table never ships with the installer —
you prepare it, you import it.

## Format

Tab-separated TSV, seven columns; a header row is skipped:

```
dynasty	reign	monarch	start_year	start_month	end_year	end_month
明	崇祯	思宗	1628	1	1644	3
清	顺治	世祖	1644	4	1661	1
```

- `start_month` / `end_month` are the Gregorian months in which the reign began and ended
- write `1` and `12` when the ruler held the throne all year; write `0` if unsure
- no spaces inside the reign name

## Importing

Settings → Reign → “导入年号表…”. The file is copied to
`%APPDATA%\Qingjian\custom\reigns.tsv`; it is validated on import and a bad row
reports its line number and reason. “移除” deletes that copy.

“查看数据来源” opens the Shanghai Library open-data page for reign titles:
<https://data.library.sh.cn/dynasty/>.
