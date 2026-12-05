/-
青简输入法 · 体积上限与解压读取上限的规范与证明

对应实现（都在延伸库下载链上）：
  crates/qingjian-download/src/install.rs   `unpack_limit` / `Capped`
  crates/qingjian-format/src/qjz/mod.rs     `unpack_limit`
  crates/qingjian-download/src/fetch.rs     `MAX_PART_BYTES` / `MAX_ARCHIVE_BYTES`

证的三件事：
  1. `unpackLimit` 的结果永远夹在 64 MiB 与 1 GiB 之间，且随压缩体积单调不减；
  2. `Capped` 无论底层流怎么喂，累计读出量都不会超过上限，耗尽后再读是报错而不是静默截断；
  3. 分块上限 64 MiB 与整包上限 512 MiB 自洽：块数 ≤ 8 时，逐块上限之和不超过整包上限。

与 Rust 的表示差：Rust 用 `u64` 且 `saturating_mul`，这里用 `Nat`（不会溢出）。`compressed × 64`
只有超过 `2^64` 才会截断，即 `compressed ≥ 2^58`（256 PiB），而压缩包本身受 512 MiB 的整包上限
约束，永远到不了那里，所以模型与实现在可达输入上一致。
-/

namespace Qingjian.Download.Limits

/-! ## 常量 -/

def MI : Nat := 1024 * 1024

/-- 解压上限的下限：64 MiB。 -/
def MIN_UNPACKED : Nat := 64 * MI

/-- 解压上限的上限：1 GiB。 -/
def MAX_UNPACKED : Nat := 1024 * MI

/-- 压缩比上限。 -/
def MAX_RATIO : Nat := 64

/-- 单个分块上限：64 MiB。 -/
def MAX_PART : Nat := 64 * MI

/-- 整包上限：512 MiB。 -/
def MAX_ARCHIVE : Nat := 512 * MI

theorem ratio_is_64 : MAX_RATIO = 64 := rfl

theorem min_le_max : MIN_UNPACKED ≤ MAX_UNPACKED := by decide

/-! ## 解压上限 -/

/-- `compressed.saturating_mul(MAX_RATIO).clamp(MIN_UNPACKED, MAX_UNPACKED)`。
    写成 `if` 链是为了和 `Ord::clamp` 的判定顺序逐条对上；乘法这里直接写 64，
    与 `MAX_RATIO` 相同（见 `ratio_is_64`），这样后面的算术推理才能落到数字上。 -/
def unpackLimit (compressed : Nat) : Nat :=
  if compressed * 64 < MIN_UNPACKED then MIN_UNPACKED
  else if MAX_UNPACKED < compressed * 64 then MAX_UNPACKED
  else compressed * 64

/-- 上限至少是 64 MiB：几 MB 的包也能解出足够空间。 -/
theorem unpackLimit_ge_min (compressed : Nat) : MIN_UNPACKED ≤ unpackLimit compressed := by
  have hMM := min_le_max
  unfold unpackLimit
  split <;> (try split) <;> omega

/-- 上限最多 1 GiB：小包炸不出几十 GB。 -/
theorem unpackLimit_le_max (compressed : Nat) : unpackLimit compressed ≤ MAX_UNPACKED := by
  have hMM := min_le_max
  unfold unpackLimit
  split <;> (try split) <;> omega

/-- 压缩体积不超过 1 GiB 时，解压上限不小于压缩体积本身。 -/
theorem unpackLimit_ge_self {compressed : Nat} (h : compressed ≤ MAX_UNPACKED) :
    compressed ≤ unpackLimit compressed := by
  have hMM := min_le_max
  unfold unpackLimit
  split <;> (try split) <;> omega

/-- 压缩体积越大，允许解出的上限不降。 -/
theorem unpackLimit_mono {a b : Nat} (h : a ≤ b) : unpackLimit a ≤ unpackLimit b := by
  have hMM := min_le_max
  have hm : a * 64 ≤ b * 64 := Nat.mul_le_mul_right _ h
  unfold unpackLimit
  by_cases ha1 : a * 64 < MIN_UNPACKED
  · rw [ite_eq_left ha1]
    by_cases hb1 : b * 64 < MIN_UNPACKED
    · rw [ite_eq_left hb1]
      omega
    · rw [ite_eq_right hb1]
      by_cases hb2 : MAX_UNPACKED < b * 64
      · rw [ite_eq_left hb2]
        omega
      · rw [ite_eq_right hb2]
        omega
  · rw [ite_eq_right ha1]
    by_cases ha2 : MAX_UNPACKED < a * 64
    · rw [ite_eq_left ha2]
      have hb2 : MAX_UNPACKED < b * 64 := by omega
      by_cases hb1 : b * 64 < MIN_UNPACKED
      · rw [ite_eq_left hb1]
        omega
      · rw [ite_eq_right hb1, ite_eq_left hb2]
        omega
    · rw [ite_eq_right ha2]
      by_cases hb1 : b * 64 < MIN_UNPACKED
      · rw [ite_eq_left hb1]
        omega
      · rw [ite_eq_right hb1]
        by_cases hb2 : MAX_UNPACKED < b * 64
        · rw [ite_eq_left hb2]
          omega
        · rw [ite_eq_right hb2]
          omega

/-- 与常数对照：40 MB 的模型包按比例值 2.5 GiB，被 1 GiB 夹住。 -/
theorem unpackLimit_40mb : unpackLimit (40 * MI) = MAX_UNPACKED := by decide

/-- 3 MB 的包按比例只值 192 MiB，落在区间内。 -/
theorem unpackLimit_3mb : unpackLimit (3 * MI) = 3 * MI * 64 := by decide

/-- 1 MB 的包按比例只值 64 MiB，正好压在下限上。 -/
theorem unpackLimit_1mb : unpackLimit MI = MIN_UNPACKED := by decide

/-- 与 `qingjian_format::qjz` 单元测试同口径：1000 字节压不出 64 MiB 以上，取下限。 -/
theorem unpackLimit_1000 : unpackLimit 1000 = MIN_UNPACKED := by decide

/-- 与 `qingjian_format::qjz` 单元测试同口径：2 MiB 按 64 倍算。 -/
theorem unpackLimit_2mb : unpackLimit (2 * MI) = 2 * MI * 64 := by decide

/-! ## 分块上限与整包上限的自洽 -/

/-- 每块不超过 `MAX_PART` 时，`n` 块之和不超过 `n * MAX_PART`。 -/
theorem sum_le_length_mul {parts : List Nat} (h : ∀ p ∈ parts, p ≤ MAX_PART) :
    parts.sum ≤ parts.length * MAX_PART := by
  induction parts with
  | nil => simp
  | cons p ps ih =>
      have hp : p ≤ MAX_PART := h p (by simp)
      have hps : ∀ q ∈ ps, q ≤ MAX_PART := fun q hq => h q (by simp [hq])
      have hsum := ih hps
      simp only [List.sum_cons, List.length_cons]
      have hexp : (ps.length + 1) * MAX_PART = ps.length * MAX_PART + MAX_PART := by
        rw [Nat.add_mul, Nat.one_mul]
      omega

/-- 8 块以内，逐块上限之和就落在整包上限里：两个常数不是各写各的。 -/
theorem eight_parts_fit {parts : List Nat} (h : ∀ p ∈ parts, p ≤ MAX_PART)
    (hn : parts.length ≤ 8) : parts.sum ≤ MAX_ARCHIVE := by
  have hsum := sum_le_length_mul h
  have hmul : parts.length * MAX_PART ≤ 8 * MAX_PART := Nat.mul_le_mul_right _ hn
  have h8 : 8 * MAX_PART = MAX_ARCHIVE := by decide
  omega

/-! ## `Capped`：解压读取上限 -/

/-- `Capped` 的状态就是「还能解出多少字节」。 -/
structure Capped where
  /-- 还剩多少字节可读。 -/
  left : Nat
  deriving Repr, DecidableEq

/-- 一次读取。`want` 是上层要的字节数，`avail` 是内层这次实际给出多少。

    - `want = 0`：空读，直接返回 0（Rust 侧对空 buf 直接 `Ok(0)`）；
    - `left = 0` 且内层还有内容：返回 `none`，即报错（Rust 侧读一个探针字节后报错）；
    - `left = 0` 且内层也空了：返回 0，正常 EOF；
    - 其余：最多读 `left` 个字节。 -/
def Capped.read (s : Capped) (want avail : Nat) : Option (Capped × Nat) :=
  if want = 0 then some (s, 0)
  else if s.left = 0 then
    if avail = 0 then some (s, 0) else none
  else
    let n := min want (min s.left avail)
    some ({ left := s.left - n }, n)

/-- 连续读一串 `(want, avail)`，返回最终状态与累计读出的字节数。 -/
def Capped.run : Capped → List (Nat × Nat) → Option (Capped × Nat)
  | s, [] => some (s, 0)
  | s, (w, a) :: rest =>
      match s.read w a with
      | none => none
      | some (s', n) =>
          match s'.run rest with
          | none => none
          | some (s'', m) => some (s'', n + m)

/-- 单次读取：额度按读出量精确扣减。 -/
theorem read_left_sub (s : Capped) (want avail : Nat) {s' : Capped} {n : Nat}
    (h : s.read want avail = some (s', n)) : s'.left = s.left - n := by
  unfold Capped.read at h
  split at h
  · simp only [Option.some.injEq, Prod.mk.injEq] at h
    obtain ⟨rfl, rfl⟩ := h
    simp
  · split at h
    · split at h
      · simp only [Option.some.injEq, Prod.mk.injEq] at h
        obtain ⟨rfl, rfl⟩ := h
        simp
      · exact absurd h (by simp)
    · simp only [Option.some.injEq, Prod.mk.injEq] at h
      obtain ⟨rfl, rfl⟩ := h
      rfl

/-- 单次读取：读出的量不会超过剩余额度。 -/
theorem read_le_left (s : Capped) (want avail : Nat) {s' : Capped} {n : Nat}
    (h : s.read want avail = some (s', n)) : n ≤ s.left := by
  unfold Capped.read at h
  split at h
  · simp only [Option.some.injEq, Prod.mk.injEq] at h
    obtain ⟨rfl, rfl⟩ := h
    omega
  · split at h
    · split at h
      · simp only [Option.some.injEq, Prod.mk.injEq] at h
        obtain ⟨rfl, rfl⟩ := h
        omega
      · exact absurd h (by simp)
    · simp only [Option.some.injEq, Prod.mk.injEq] at h
      obtain ⟨rfl, rfl⟩ := h
      exact Nat.le_trans (Nat.min_le_right _ _) (Nat.min_le_left _ _)

/-- 累计账：跑完一串读取后，剩余额度加上累计读出量正好等于初始额度。 -/
theorem run_accounts (s : Capped) (steps : List (Nat × Nat)) :
    ∀ {s' : Capped} {total : Nat}, s.run steps = some (s', total) → s'.left + total = s.left := by
  induction steps generalizing s with
  | nil =>
      intro s' total h
      simp only [Capped.run, Option.some.injEq, Prod.mk.injEq] at h
      obtain ⟨rfl, rfl⟩ := h
      simp
  | cons step rest ih =>
      intro s' total h
      obtain ⟨w, a⟩ := step
      unfold Capped.run at h
      split at h
      · exact absurd h (by simp)
      · rename_i s1 n hread
        split at h
        · exact absurd h (by simp)
        · rename_i s2 m hrun
          simp only [Option.some.injEq, Prod.mk.injEq] at h
          obtain ⟨rfl, rfl⟩ := h
          have h1 := read_left_sub s w a hread
          have hn := read_le_left s w a hread
          have h2 := ih s1 hrun
          omega

/-- **主结论**：不论底层流怎么喂、上层要多少，累计读出量都不会超过初始上限。 -/
theorem run_total_le (s : Capped) (steps : List (Nat × Nat)) {s' : Capped} {total : Nat}
    (h : s.run steps = some (s', total)) : total ≤ s.left := by
  have := run_accounts s steps h
  omega

/-- **不静默截断**：额度用尽后，只要内层还有内容，读就失败而不是返回 0 装作读完。 -/
theorem read_exhausted_no_data (want avail : Nat) (hwant : want ≠ 0) (havail : avail ≠ 0) :
    Capped.read { left := 0 } want avail = none := by
  simp [Capped.read, hwant, havail]

/-- **不误报**：额度用尽但内层也空了，正常 EOF。 -/
theorem read_exhausted_eof (want : Nat) :
    Capped.read { left := 0 } want 0 = some ({ left := 0 }, 0) := by
  unfold Capped.read
  by_cases h : want = 0
  · simp [h]
  · simp [h]

/-- 额度够时不会报错：读到的量就是 `min want avail`。 -/
theorem read_within_limit (left want avail : Nat) (havail : avail ≤ left) (hwant : want ≠ 0) :
    Capped.read { left := left } want avail =
      some ({ left := left - min want avail }, min want avail) := by
  unfold Capped.read
  by_cases hleft : left = 0
  · subst hleft
    have havail0 : avail = 0 := by omega
    subst havail0
    simp [hwant]
  · have hm : min left avail = avail := Nat.min_eq_right havail
    simp [hwant, hleft, hm]

end Qingjian.Download.Limits
