# lean/ —— 下载路径校验的机器验证规范

这个目录里是 `crates/qingjian-download/src/path.rs` 的 Lean 4 规范，以及它的证明。

目的很具体：`is_safe_name` / `is_safe_rel_path` 是远端 `index.json` 里拿到的字符串进入本地文件系统之前的
唯一一道闸门，闸门本身对不对，值得用比单元测试更强的办法固定下来。

## 跑起来

```bash
# 需要 elan；首次会下 ~600 MB 的 Lean 工具链
curl -sSfL https://raw.githubusercontent.com/leanprover/elan/master/elan-init.sh | sh -s -- -y
cd lean && lake build      # 干净构建约 12 秒（无 mathlib 依赖）
```

`lake env lean Qingjian/Check.lean` 会打印每条定理依赖的公理；结果只有 `propext`、
`Classical.choice`、`Quot.sound` 这三条 Lean 标准公理，没有 `sorryAx`。

## 证了什么

| 定理 | 说的是什么 |
| --- | --- |
| `safeName_ne_dotdot` | 安全名字不可能是 `..`（首字符被「不以 `.` 开头」挡掉） |
| `safeName_no_slash` | 安全名字里没有 `/` |
| `resolve_safe` | 每一段都不是 `..` 时，路径展开只压栈、不弹栈 |
| `safeRel_stays_under` | **通过 `is_safe_rel_path` 的远端字符串，展开后绝不会离开工作目录** |
| `relTable_ok` / `nameTable_ok` | 与 Rust 侧 `path::tests` 共用的样例表在模型上全部成立 |

`safeRel_stays_under` 是主结论：它把「这个函数挡住 `../..`」从「测试里没出事」变成「按规则不可能出事」。

## 和 Rust 实现的距离

规范是照抄 Rust 判定顺序写的模型，不是从 Rust 代码翻译出来的，所以两者之间还有一层没被证明：

- **表示差异**：Rust 的 `str::len()` 数的是字节，模型数的是字符。字节数 ≥ 字符数，所以
  「实现放行」蕴含「模型放行」——模型上证出的安全性对实现同样成立。
- **对齐手段**：`Qingjian/Diff.lean` 与 `crates/qingjian-download/tests/diff_table.rs` 用同一张
  字母表枚举长度 0–3 的全部 1464 个串，两侧打印同样的 `rel name` 判定值。实测两份输出
  SHA-256 相同（`da158442bc471e09b4139c2af256d56db1565015c15f39af891fd31531ef2dd7`）。
  这是「差分测试」，不是「refinement 证明」：它覆盖有限输入，不覆盖全部输入。
- 要真正闭掉这层，需要 Aeneas/Charon 把 Rust 翻成 Lean 再证实现满足规范。这条路对
  `path.rs` 这种纯字符串函数可行，代价是把函数改写成 Aeneas 支持的子集；本轮没做。

## 目录

```
lakefile.toml            包定义（无外部依赖）
lean-toolchain            固定 leanprover/lean4:v4.36.0
Qingjian/Download/Path.lean   规范 + 全部定理
Qingjian/Diff.lean           差分枚举的 Lean 侧输出
Qingjian/Check.lean          #print axioms 清单
```

`.lake/` 不要提交。
