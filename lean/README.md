# lean/ —— 青简四处「信任边界」的机器验证规范

这个目录里是输入法里四处「外部字节直接决定内部行为」的 Lean 4 规范与证明：

| 位置 | 闸门 | 对应 Rust |
| --- | --- | --- |
| 下载落点 | 远端 `index.json` 里的相对路径能不能顶出工作目录 | `qingjian-download/src/path.rs` |
| 体积与解压上限 | 远端压缩包最多能占多少磁盘 | `install.rs`、`qjz/mod.rs`、`fetch.rs` |
| `.qj` 分节表 | 文件里的 offset/length 能不能越出映射区 | `qingjian-format/src/file/container.rs` |
| 线上帧格式 | 4 字节长度前缀能不能骗出巨量分配、能不能静默截断 | `qingjian-platform/src/protocol/codec.rs` |

共同点：输入是字节或字符串，输出是「接受/拒绝」或定长的切分结果，没有 IO、没有锁、没有平台 API。
**不是**「整个输入法形式化」——那件事的边界与成本见仓库根目录的评估文档。

## 跑起来

```bash
# 需要 elan；首次会下 ~600 MB 的 Lean 工具链
curl -sSfL https://raw.githubusercontent.com/leanprover/elan/master/elan-init.sh | sh -s -- -y
cd lean && lake build      # 干净构建约 12 秒（无 mathlib 依赖）
```

```bash
lake env lean Qingjian/Diff.lean           # 落点校验：1464 行判定值
lake env lean Qingjian/DiffContainer.lean  # 分节表：35937 行判定值
lake env lean Qingjian/DiffCodec.lean      # 切帧：96 行判定值
```

Rust 侧对应的三份差分分别跑：

```bash
cargo test -p qingjian-download --test diff_table
cargo test -p qingjian-format  fits_matches        # 设 QINGJIAN_LEAN_DIFF_OUT=… 写出判定
cargo test -p qingjian-platform codec_matches    # 同上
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

`safeRel_stays_under` 是第一块的主结论：它把「这个函数挡住 `../..`」从「测试里没出事」变成「按规则不可能出事」。

第二块（`Qingjian/Download/Limits.lean`，对应 `install.rs` / `qjz/mod.rs` / `fetch.rs`）：

| 定理 | 说的是什么 |
| --- | --- |
| `unpackLimit_ge_min` / `unpackLimit_le_max` | 解压上限永远夹在 64 MiB 与 1 GiB 之间 |
| `unpackLimit_mono` | 压缩体积越大，允许解出的上限不降 |
| `unpackLimit_ge_self` | 压缩体积不超过 1 GiB 时，上限不小于压缩体积本身 |
| `unpackLimit_{1000,1mb,2mb,3mb,40mb}` | 与 `qjz::tests` 同口径的常数对照 |
| `run_total_le` | **`Capped` 无论底层流怎么喂，累计读出量都不会超过初始上限** |
| `read_exhausted_no_data` / `read_exhausted_eof` | 耗尽后是报错而不是静默截断；真空了才是正常 EOF |
| `eight_parts_fit` | 8 块以内，逐块 64 MiB 之和不超过整包 512 MiB（两个常数自洽） |

第三块（`Qingjian/Format/Container.lean`，对应 `qingjian-format` 的 `.qj` 分节表）：

| 定理 | 说的是什么 |
| --- | --- |
| `entryFits_inside` | 表项判过，切片 `[offset, offset+length)` 一定在文件内 |
| `entryFits_rejects_overrun` / `_unaligned` | 越界、未对齐的表项一定判不过 |
| `table_window` | 表区间 `[32, 32+count*24)` 通过检查后，任意一条表项的窗口都在文件内 |
| `count_bounded` / `table_bytes_bounded` | `count` 被文件长度卡住，`HashMap::with_capacity(count)` 的预留量脱离不了文件大小 |

第四块（`Qingjian/Platform/Codec.lean`，对应 `qingjian-platform` 的 `protocol/codec.rs`：4 字节小端前缀 + JSON 体）：

| 定理 | 说的是什么 |
| --- | --- |
| `decode_alloc_bounded` | **解出一帧，声明长度一定 ≤ 16 MiB**——`vec![0u8; len]` 的分配被前缀卡死 |
| `decode_never_short_body` | **声明了却没收够字节，一定走错误**，不会把没填满的缓冲当成消息体交出去 |
| `decode_short_prefix` | 前缀不足 4 字节：要么干净 EOF，要么明确报错，不会被当成一帧 |
| `decode_ge4_not_eof` / `_not_short` | 有 4 字节以上就绝不会走「干净关闭」「前缀不足」两条出口 |
| `decode_tooLarge` / `decode_truncated` | 越界前缀直接拒（不分配）；帧体不齐归类为截断 |
| `decode_encode` | **往返**：`write_message` 写出去的帧，`read_message` 原样解回来 |
| `decode_leaves_rest` / `decode_two` | **不多吃**：解一帧只消耗 `4 + len`，后面的字节原样留给下一帧 |
| `write_len_fits` | 允许写出的长度一定装得进 `u32` 前缀，`u32::try_from` 不会悄悄截断 |

## 和 Rust 实现的距离

规范是照抄 Rust 判定顺序写的模型，不是从 Rust 代码翻译出来的，所以两者之间还有一层没被证明：

- **表示差异**：Rust 的 `str::len()` 数的是字节，模型数的是字符。字节数 ≥ 字符数，所以
  「实现放行」蕴含「模型放行」——模型上证出的安全性对实现同样成立。
- **对齐手段**：`Qingjian/Diff.lean` 与 `crates/qingjian-download/tests/diff_table.rs`（该测试随 #1278 落地，本 PR 不含它）用同一张
  字母表枚举长度 0–3 的全部 1464 个串，两侧打印同样的 `rel name` 判定值。实测两份输出
  SHA-256 相同（`da158442bc471e09b4139c2af256d56db1565015c15f39af891fd31531ef2dd7`）。
  这是「差分测试」，不是「refinement 证明」：它覆盖有限输入，不覆盖全部输入。
- **`Container.lean` 只覆盖表项的数值判定**：把它从 `from_map` 里抽成 `fits()` 之后，判定本身与 Lean 逐条对得上
  （35937 条输入，两侧输出 SHA-256 相同：`b14dc12c…0836`）；但「表项读出来是什么」「重复标签怎么覆盖」「`META`
  必须是第一条」这些语义没被证明。
- **`Codec.lean` 覆盖的是切帧，不是 JSON**：`read_message` 在 `len` 判过之后还有 `serde_json::from_slice`，
  那边是 `serde` 的语义（转义、数字溢出、深度限制），没有被建模。差分是用 `&[u8]` 当 `Read` 直接调真函数，
  96 条输入（16 种声明长度 × 0–5 字节实际帧体），两侧输出 SHA-256 相同（`e6242bac…924f`）。
- **`Limits.lean` 与实现的对应关系是「常数与公式级」的**：`unpack_limit` 是 20 行的纯算术函数，
  常数照抄；`Capped` 是按 `Read` 语义抽出来的状态机，真实代码里还涉及 `std::io` 的错误传播，
  这一层没有被证明，只证了「额度账」与「耗尽行为」。
- 要真正闭掉这层，需要 Aeneas/Charon 把 Rust 翻成 Lean 再证实现满足规范。这条路对
  `path.rs` 这种纯字符串函数可行，代价是把函数改写成 Aeneas 支持的子集；本轮没做。

## 目录

```
lakefile.toml                    包定义（无外部依赖）
lean-toolchain                    固定 leanprover/lean4:v4.36.0
Qingjian/Download/Path.lean       落点校验：规范 + 定理
Qingjian/Download/Limits.lean     体积与解压上限：规范 + 定理
Qingjian/Format/Container.lean    `.qj` 分节表边界：规范 + 定理
Qingjian/Platform/Codec.lean      帧格式（前缀/上限/往返）：规范 + 定理
Qingjian/DiffContainer.lean       分节表差分的 Lean 侧输出
Qingjian/DiffCodec.lean           切帧差分的 Lean 侧输出
Qingjian/Diff.lean                差分枚举的 Lean 侧输出
Qingjian/Check.lean               #print axioms 清单
```

`.lake/` 不要提交。
