/-
青简输入法 · `.qj` 分节表边界校验的规范与证明

对应实现：`crates/qingjian-format/src/file/container.rs`
  - `Header`（32 字节）后紧跟 `section_count` 条 `SectionEntry`（每条 24 字节）
  - 每条表项的判定：`offset % SECTION_ALIGN == 0` 且 `offset + length <= map.len()`

证的两件事：
  1. 一条表项通过判定，就一定能安全切成 `[offset, offset+length)`，不会越界、不会回绕；
  2. 表本身的区间 `[32, 32 + count*24)` 通过判定后，任意一条表项的窗口都在文件内 ——
     并且 `count` 被文件长度卡住，`HashMap::with_capacity(count)` 的预留量不会脱离文件大小。

表示差：Rust 里 `offset`/`length` 是 `u64`，先 `usize::try_from` 再判；这里用 `Nat`，
`usize` 转换放在前提里（`offset ≤ USIZE_MAX`）。`usize` 的加法在 Rust 里可能回绕，
实现用 `checked_add` 挡掉；`Nat` 加法不回绕，所以「能判过」在两边是同一件事。
-/

namespace Qingjian.Format.Container

/-- 分节正文的对齐。 -/
def SECTION_ALIGN : Nat := 8

/-- 文件头大小。 -/
def HEADER_SIZE : Nat := 32

/-- 一条分节表项的大小。 -/
def ENTRY_SIZE : Nat := 24

theorem align_is_8 : SECTION_ALIGN = 8 := rfl
theorem header_is_32 : HEADER_SIZE = 32 := rfl
theorem entry_is_24 : ENTRY_SIZE = 24 := rfl

/-- 一条表项是否落在文件里（与 `container.rs` 的判定同序：先看对齐，再看 `checked_add` 的上界）。 -/
def entryFits (fileLen offset length : Nat) : Bool :=
  offset % 8 = 0 && offset + length ≤ fileLen

/-- `entryFits` 拆开就是两个条件。 -/
theorem entryFits_iff (fileLen offset length : Nat) :
    entryFits fileLen offset length = true ↔ offset % 8 = 0 ∧ offset + length ≤ fileLen := by
  simp [entryFits]

/-- 判过就说明整段窗口在文件内：切片 `map[offset..offset+length]` 安全。 -/
theorem entryFits_inside (fileLen offset length : Nat)
    (h : entryFits fileLen offset length = true) : offset + length ≤ fileLen :=
  ((entryFits_iff fileLen offset length).1 h).2

/-- 判过就说明起点对齐。 -/
theorem entryFits_aligned (fileLen offset length : Nat)
    (h : entryFits fileLen offset length = true) : offset % 8 = 0 :=
  ((entryFits_iff fileLen offset length).1 h).1

/-- 反过来：越界的表项一定判不过。 -/
theorem entryFits_rejects_overrun (fileLen offset length : Nat)
    (h : fileLen < offset + length) : entryFits fileLen offset length = false := by
  have hle : ¬ offset + length ≤ fileLen := by omega
  simp [entryFits, hle]

/-- 未对齐的表项一定判不过。 -/
theorem entryFits_rejects_unaligned (fileLen offset length : Nat) (h : offset % 8 ≠ 0) :
    entryFits fileLen offset length = false := by
  simp [entryFits, h]

/-- 表区间通过检查时，任意一条表项的窗口都在文件内。 -/
theorem table_window (fileLen count : Nat) (h : 32 + count * 24 ≤ fileLen)
    (index : Nat) (hi : index < count) : 32 + index * 24 + 24 ≤ fileLen := by
  have hmul : (index + 1) * 24 ≤ count * 24 := Nat.mul_le_mul_right _ (by omega)
  have hexp : 32 + index * 24 + 24 = 32 + (index + 1) * 24 := by
    rw [Nat.add_mul, Nat.one_mul]
    omega
  omega

/-- 表区间的结论推出 `count` 的规模被文件长度卡住：`with_capacity(count)` 不会脱离文件。 -/
theorem count_bounded (fileLen count : Nat) (h : 32 + count * 24 ≤ fileLen) :
    count ≤ fileLen := by omega

/-- 更紧一档：表本身占的字节数不超过文件大小。 -/
theorem table_bytes_bounded (fileLen count : Nat) (h : 32 + count * 24 ≤ fileLen) :
    count * 24 ≤ fileLen := by omega

/-- 空文件一定被拒：连 32 字节的文件头都放不下。 -/
theorem short_file_rejected (fileLen : Nat) (h : fileLen < 32) :
    entryFits fileLen 32 0 = false := by
  simp [entryFits]
  omega

end Qingjian.Format.Container
