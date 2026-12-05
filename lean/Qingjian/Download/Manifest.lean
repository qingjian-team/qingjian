/-
青简输入法 · 清单尺寸上限的规范与证明

对应实现：`crates/qingjian-download/src/fetch.rs` 的 `check_sizes`（main 上 #1279 的修复）。

为什么它值得证：`manifest.json` 来自远端，`parts[].bytes` 与 `archive.bytes` 都是远端说了算的数字。
修复前它们直接进 `Vec::with_capacity` 与进度总量，一个「每块 10 TB」的清单能在任何校验之前把进程带走。
修复后是两个常数加一次求和，正好是「输入是数字、输出是接受/拒绝」的纯函数——形式化最省力的形状。

证的四件事：
  1. 判过 ⇒ 每块都在 1..=64 MiB：单块分配量的上界不是靠运气；
  2. 判过 ⇒ 各块之和等于整包声明值，且 ≤ 512 MiB：整包也有限；
  3. 判过 ⇒ 求和过程不会溢出 `u64`（`checked_add` 的 `None` 分支到不了）；
  4. 反过来，四条都成立就一定判过：判定既不漏也不多（`checkSizes_iff`）。

与 Rust 的表示差：Rust 用 `u64`，这里用 `Nat`，但溢出被显式建模成 `none`（见 `checkParts` 第二个分支），
所以第 3 条是证出来的，不是靠 `Nat` 天然无界糊过去的。求和顺序、判定顺序与实现逐行对应。
-/

namespace Qingjian.Download.Manifest

/-! ## 常量 -/

def MI : Nat := 1024 * 1024

/-- 单个分块上限：64 MiB。 -/
def MAX_PART : Nat := 64 * MI

/-- 整包上限：512 MiB。 -/
def MAX_ARCHIVE : Nat := 512 * MI

/-- `u64` 能表示的最大值加一。 -/
def TWO_POW_64 : Nat := 2 ^ 64

theorem max_archive_is_eight_parts : MAX_ARCHIVE = 8 * MAX_PART := by decide

/-! ## 判定 -/

/-- `check_sizes` 逐块那一段：`0` 与超过 64 MiB 直接拒，求和溢出也拒。
    返回的是跑完全部块之后的累计值（`Nat`，但只在与 `u64` 同范围内取值）。 -/
def checkParts : List Nat → Nat → Option Nat
  | [], sum => some sum
  | p :: ps, sum =>
      if p = 0 ∨ MAX_PART < p then
        none
      else if sum + p < TWO_POW_64 then
        checkParts ps (sum + p)
      else
        none

/-- `check_sizes`：先逐块卡上限并求和，再要求「和 = 整包声明值」且整包不超过 512 MiB。
    清单本身为空（`parts.is_empty`）是 `check_manifest` 的另一条闸门，不在这里。 -/
def checkSizes (parts : List Nat) (archive : Nat) : Bool :=
  match checkParts parts 0 with
  | none => false
  | some sum => sum == archive && decide (archive ≤ MAX_ARCHIVE)

/-! ## 逐块的账 -/

/-- 跑完一串块之后，累计值就是「初始值 + 各块之和」。 -/
theorem checkParts_sum (ps : List Nat) (s : Nat) {s' : Nat}
    (h : checkParts ps s = some s') : s' = s + ps.sum := by
  induction ps generalizing s with
  | nil =>
      simp only [checkParts, Option.some.injEq, List.sum_nil, Nat.add_zero] at h ⊢
      omega
  | cons p ps ih =>
      have hbad : ¬ (p = 0 ∨ MAX_PART < p) := by
        intro hc
        simp only [checkParts] at h
        rw [ite_eq_left hc] at h
        cases h
      simp only [checkParts] at h
      rw [ite_eq_right hbad] at h
      by_cases hlt : s + p < TWO_POW_64
      · rw [ite_eq_left hlt] at h
        have h1 : s' = (s + p) + ps.sum := ih (s + p) h
        simp only [List.sum_cons]
        omega
      · rw [ite_eq_right hlt] at h
        cases h

/-- 逐块这段判过，累计值就一定装得进 `u64`（每一步都先问了 `sum + p < 2^64`）。 -/
theorem checkParts_lt (ps : List Nat) (s : Nat) {s' : Nat}
    (hs : s < TWO_POW_64) (h : checkParts ps s = some s') : s' < TWO_POW_64 := by
  induction ps generalizing s with
  | nil =>
      simp only [checkParts, Option.some.injEq] at h
      omega
  | cons p ps ih =>
      have hbad : ¬ (p = 0 ∨ MAX_PART < p) := by
        intro hc
        simp only [checkParts] at h
        rw [ite_eq_left hc] at h
        cases h
      simp only [checkParts] at h
      rw [ite_eq_right hbad] at h
      by_cases hlt : s + p < TWO_POW_64
      · rw [ite_eq_left hlt] at h
        exact ih (s + p) hlt h
      · rw [ite_eq_right hlt] at h
        cases h

/-- 判过的每一块都落在 `1..=MAX_PART`。 -/
theorem checkParts_bounds (ps : List Nat) (s : Nat) {s' : Nat}
    (h : checkParts ps s = some s') : ∀ p ∈ ps, 1 ≤ p ∧ p ≤ MAX_PART := by
  induction ps generalizing s with
  | nil => intro p hp; simp at hp
  | cons q qs ih =>
      intro p hp
      have hbad : ¬ (q = 0 ∨ MAX_PART < q) := by
        intro hc
        simp only [checkParts] at h
        rw [ite_eq_left hc] at h
        cases h
      simp only [checkParts] at h
      rw [ite_eq_right hbad] at h
      have hq' : 1 ≤ q ∧ q ≤ MAX_PART := by
        simp only [not_or] at hbad
        constructor <;> omega
      rcases List.mem_cons.mp hp with rfl | hp'
      · exact hq'
      · by_cases hlt : s + q < TWO_POW_64
        · rw [ite_eq_left hlt] at h
          exact ih (s + q) h p hp'
        · rw [ite_eq_right hlt] at h
          cases h

/-- 反过来：只要每块都在范围内、且「初始值 + 总和」装得进 `u64`，逐块这段一定判过。 -/
theorem checkParts_ok (ps : List Nat) (s : Nat)
    (hb : ∀ p ∈ ps, 1 ≤ p ∧ p ≤ MAX_PART) (hle : s + ps.sum < TWO_POW_64) :
    checkParts ps s = some (s + ps.sum) := by
  induction ps generalizing s with
  | nil => simp only [checkParts, List.sum_nil, Nat.add_zero]
  | cons q qs ih =>
      have hq : 1 ≤ q ∧ q ≤ MAX_PART := hb q (by simp)
      have hqs : ∀ p ∈ qs, 1 ≤ p ∧ p ≤ MAX_PART := fun p hp => hb p (by simp [hp])
      have hbad : ¬ (q = 0 ∨ MAX_PART < q) := by
        simp only [not_or]
        exact ⟨by omega, by omega⟩
      have hlt : s + q < TWO_POW_64 := by
        simp only [List.sum_cons, TWO_POW_64] at hle ⊢
        omega
      have hle' : (s + q) + qs.sum < TWO_POW_64 := by
        simp only [List.sum_cons, TWO_POW_64] at hle ⊢
        omega
      simp only [checkParts]
      rw [ite_eq_right hbad, ite_eq_left hlt, ih (s + q) hqs hle']
      simp only [List.sum_cons, Nat.add_assoc]

/-- 每块至少 1 字节时，块数不超过总和。 -/
theorem length_le_sum {parts : List Nat} (h : ∀ p ∈ parts, 1 ≤ p) :
    parts.length ≤ parts.sum := by
  induction parts with
  | nil => simp
  | cons q qs ih =>
      have hq : 1 ≤ q := h q (by simp)
      have hqs : ∀ p ∈ qs, 1 ≤ p := fun p hp => h p (by simp [hp])
      have := ih hqs
      simp only [List.length_cons, List.sum_cons]
      omega

/-! ## 主结论 -/

/-- **完整刻画**：判过 ⟺ 每块在 `1..=MAX_PART`、和等于整包、整包 ≤ 512 MiB、和装得进 `u64`。
    左边是代码，右边是「一份清单能有多大」的全部约束。 -/
theorem checkSizes_iff (parts : List Nat) (archive : Nat) :
    checkSizes parts archive = true ↔
      (∀ p ∈ parts, 1 ≤ p ∧ p ≤ MAX_PART) ∧ parts.sum = archive ∧
        archive ≤ MAX_ARCHIVE ∧ parts.sum < TWO_POW_64 := by
  constructor
  · intro h
    unfold checkSizes at h
    split at h
    · simp at h
    · rename_i sum hsum
      simp only [Bool.and_eq_true, beq_iff_eq, decide_eq_true_eq] at h
      obtain ⟨heq, harch⟩ := h
      have hsum' := checkParts_sum parts 0 hsum
      have hb := checkParts_bounds parts 0 hsum
      have hlt := checkParts_lt parts 0 (by simp [TWO_POW_64]) hsum
      refine ⟨hb, by omega, by omega, by omega⟩
  · rintro ⟨hb, hsum, harch, hlt⟩
    unfold checkSizes
    have hok := checkParts_ok parts 0 hb (by omega)
    simp only [hok, hsum, harch, decide_true, Bool.and_true, Nat.zero_add, beq_self_eq_true]

/-- 判过 ⇒ 单块分配量的上界：每块不超过 64 MiB。 -/
theorem checkSizes_part_bounded {parts : List Nat} {archive : Nat}
    (h : checkSizes parts archive = true) : ∀ p ∈ parts, p ≤ MAX_PART := by
  have hk := (checkSizes_iff parts archive).mp h
  exact fun p hp => (hk.1 p hp).2

/-- 判过 ⇒ 整包（也就是各块之和）不超过 512 MiB。 -/
theorem checkSizes_total_bounded {parts : List Nat} {archive : Nat}
    (h : checkSizes parts archive = true) : parts.sum ≤ MAX_ARCHIVE := by
  have hk := (checkSizes_iff parts archive).mp h
  omega

/-- 判过 ⇒ 求和过程绝不会溢出 `u64`：`checked_add` 的 `None` 分支到不了。 -/
theorem checkSizes_no_overflow {parts : List Nat} {archive : Nat}
    (h : checkSizes parts archive = true) : parts.sum < TWO_POW_64 :=
  ((checkSizes_iff parts archive).mp h).2.2.2

/-- 判过 ⇒ 块数有界：每块至少 1 字节，所以块数不超过 512 MiB。
    （清单本身另有 512 KiB 的下载上限，这条只是「不必担心块数为无穷」。） -/
theorem checkSizes_count_bounded {parts : List Nat} {archive : Nat}
    (h : checkSizes parts archive = true) : parts.length ≤ MAX_ARCHIVE := by
  have hk := (checkSizes_iff parts archive).mp h
  have h1 : ∀ p ∈ parts, 1 ≤ p := fun p hp => (hk.1 p hp).1
  have := length_le_sum h1
  omega

/-- 0 字节的块一定拒。 -/
theorem checkSizes_zero_part_rejected (ps : List Nat) (archive : Nat) :
    checkSizes (0 :: ps) archive = false := by
  cases h : checkSizes (0 :: ps) archive with
  | false => rfl
  | true =>
      have hk := (checkSizes_iff (0 :: ps) archive).mp h
      exact absurd (hk.1 0 (by simp)).1 (by omega)

/-- 超过 64 MiB 的块一定拒。 -/
theorem checkSizes_over_part_rejected (p : Nat) (ps : List Nat) (archive : Nat)
    (h : MAX_PART < p) : checkSizes (p :: ps) archive = false := by
  cases hv : checkSizes (p :: ps) archive with
  | false => rfl
  | true =>
      have hb := checkSizes_part_bounded hv p (by simp)
      exact absurd hb (by omega)

/-- 和与整包对不上一定拒。 -/
theorem checkSizes_mismatch_rejected (parts : List Nat) (archive : Nat)
    (h : parts.sum ≠ archive) : checkSizes parts archive = false := by
  cases hv : checkSizes parts archive with
  | false => rfl
  | true =>
      have hk := (checkSizes_iff parts archive).mp hv
      exact absurd hk.2.1 h

/-- 整包超过 512 MiB 一定拒。 -/
theorem checkSizes_over_archive_rejected (parts : List Nat) (archive : Nat)
    (h : MAX_ARCHIVE < archive) : checkSizes parts archive = false := by
  cases hv : checkSizes parts archive with
  | false => rfl
  | true =>
      have hk := (checkSizes_iff parts archive).mp hv
      exact absurd hk.2.2.1 (by omega)

/-! ## 与 Rust 单测同口径的常数样例 -/

/-- 9 块满 64 MiB 加起来 576 MiB，超过整包上限：拒（`fetch::tests` 里那条 9 × `MAX_PART_BYTES`）。 -/
theorem checkSizes_nine_full_parts_rejected :
    checkSizes (List.replicate 9 MAX_PART) (9 * MAX_PART) = false := by decide

/-- 8 块满 64 MiB 正好 512 MiB：收（两个常数自洽）。 -/
theorem checkSizes_eight_full_parts_accepted :
    checkSizes (List.replicate 8 MAX_PART) MAX_ARCHIVE = true := by decide

/-- 2 × 1024 字节、整包 2048：收（`fetch::tests` 里那条放行样例）。 -/
theorem checkSizes_two_1k_accepted : checkSizes [1024, 1024] 2048 = true := by decide

/-- 差一字节就对不上：拒。 -/
theorem checkSizes_two_1k_off_by_one : checkSizes [1024, 1024] 2049 = false := by decide

/-- 空清单、整包 0：判定这一层是收的；空清单由 `check_manifest` 的 `parts.is_empty()` 另外拒。 -/
theorem checkSizes_empty_zero : checkSizes [] 0 = true := by decide

end Qingjian.Download.Manifest
