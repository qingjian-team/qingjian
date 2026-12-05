/-
线上帧格式的规范：4 字节小端长度前缀 + 消息体。

对应 `crates/qingjian-platform/src/protocol/codec.rs` 的 `write_message` / `read_message`。
这里只建模「切帧」这一层——长度前缀怎么读、上限怎么卡、帧体不够长怎么判——不涉及
JSON 语义（那是 `serde_json` 的事，浮点/转义/Vec 扩容都不在证明范围内）。

三条要证的事，正好对应三条会被滥用的路径：

1. 前缀声明的长度不可能让分配超过 `MAX_FRAME`；
2. 声明了却没收够字节，一定是错误，不会静默返回半截帧；
3. 发出去的帧能原样解回来，且解一帧不会多吃后面的字节（流式拼帧的前提）。
-/
import Std

namespace Qingjian.Platform.Codec

/-- 单帧上限 16 MiB，与 `codec.rs` 的 `MAX_FRAME` 一致。 -/
def MAX_FRAME : Nat := 16 * 1024 * 1024

theorem maxFrame_eq : MAX_FRAME = 16777216 := rfl

/-- 4 字节小端长度前缀。 -/
def leBytes (n : Nat) : List UInt8 :=
  UInt8.ofNat (n % 256) :: UInt8.ofNat (n / 256 % 256) :: UInt8.ofNat (n / 65536 % 256) ::
    UInt8.ofNat (n / 16777216 % 256) :: []

/-- `read_message` 的出口分类。 -/
inductive Step where
  /-- 帧边界上干净关闭：一个字节都没读到。 -/
  | eof
  /-- 长度前缀不足 4 字节就断了（`UnexpectedEof`）。 -/
  | shortPrefix
  /-- 前缀声明的长度超过 `MAX_FRAME`。 -/
  | tooLarge (len : Nat)
  /-- 帧体没收够。 -/
  | truncated (len : Nat)
  /-- 完整一帧，`rest` 是后面的字节。 -/
  | frame (len : Nat) (rest : List UInt8)
deriving DecidableEq, Repr

/-- 拿到长度前缀之后怎么切。`read_message` 里 `len > MAX_FRAME` 与 `read_exact` 的关系。 -/
def step (len : Nat) (rest : List UInt8) : Step :=
  if len > MAX_FRAME then .tooLarge len
  else if len ≤ rest.length then .frame len (rest.drop len)
  else .truncated len

/-- 在已有字节上解一帧：先看前缀够不够 4 字节，再交给 `step`。 -/
def decode (input : List UInt8) : Step :=
  match input with
  | [] => .eof
  | b0 :: b1 :: b2 :: b3 :: rest =>
      step (b0.toNat + b1.toNat * 256 + b2.toNat * 65536 + b3.toNat * 16777216) rest
  | _ => .shortPrefix

/-! ### `step` 的三条出口 -/

theorem step_tooLarge {len : Nat} {rest : List UInt8} (h : len > MAX_FRAME) :
    step len rest = .tooLarge len := by
  unfold step
  rw [ite_eq_left h]

theorem step_truncated {len : Nat} {rest : List UInt8} (h1 : ¬ len > MAX_FRAME)
    (h2 : len > rest.length) : step len rest = .truncated len := by
  unfold step
  rw [ite_eq_right h1]
  rw [ite_eq_right (show ¬ len ≤ rest.length by omega)]

theorem step_frame_eq {len : Nat} {rest : List UInt8} (h1 : ¬ len > MAX_FRAME)
    (h2 : len ≤ rest.length) : step len rest = .frame len (rest.drop len) := by
  unfold step
  rw [ite_eq_right h1, ite_eq_left h2]

theorem step_ne_eof (len : Nat) (rest : List UInt8) : step len rest ≠ .eof := by
  unfold step
  split <;> (try split) <;> simp

theorem step_ne_shortPrefix (len : Nat) (rest : List UInt8) : step len rest ≠ .shortPrefix := by
  unfold step
  split <;> (try split) <;> simp

/-- 一帧通过检查，则它的长度、放置位置都成立：不超上限、整帧确实在输入里。 -/
theorem step_frame_inv {len len' : Nat} {rest rest' : List UInt8}
    (h : step len rest = .frame len' rest') :
    len' = len ∧ len ≤ MAX_FRAME ∧ len ≤ rest.length ∧ rest' = rest.drop len := by
  unfold step at h
  by_cases h1 : len > MAX_FRAME
  · simp [h1] at h
  · by_cases h2 : len ≤ rest.length
    · simp [h1, h2] at h
      exact ⟨h.1.symm, by omega, h2, h.2.symm⟩
    · simp [h1, h2] at h

/-! ### 主结论 -/

/-- **解出一帧，帧就不再可能超上限，也不会短于声明长度。**
`read_message` 里 `vec![0u8; len]` 的分配量因此被 `MAX_FRAME` 卡死（前提是它先用 `step` 判过）。 -/
theorem decode_frame_inv {input : List UInt8} {len : Nat} {rest : List UInt8}
    (h : decode input = .frame len rest) : len ≤ MAX_FRAME ∧ 4 + len ≤ input.length := by
  match input with
  | [] => simp [decode] at h
  | [_] => simp [decode] at h
  | [_, _] => simp [decode] at h
  | [_, _, _] => simp [decode] at h
  | b0 :: b1 :: b2 :: b3 :: r =>
      have hs : step (b0.toNat + b1.toNat * 256 + b2.toNat * 65536 + b3.toNat * 16777216) r
          = .frame len rest := by simpa [decode] using h
      obtain ⟨hlen, hmax, hle, _⟩ := step_frame_inv hs
      subst hlen
      refine ⟨hmax, ?_⟩
      simp
      omega

/-- 分配上限，单独摘出来：任何被接受的帧，声明的长度都不超过 16 MiB。 -/
theorem decode_alloc_bounded {input : List UInt8} {len : Nat} {rest : List UInt8}
    (h : decode input = .frame len rest) : len ≤ MAX_FRAME := (decode_frame_inv h).1

/-- **声明了却没收到够：一定是错误，不会是半截帧。**
换句话说，`0 < len` 且 `len > rest.length` 时 `read_message` 走 `UnexpectedEof`，不会把
`vec![0u8; len]` 里没填的部分当成消息体交出去。 -/
theorem decode_never_short_body {input : List UInt8} {len : Nat} {rest : List UInt8}
    (h : decode input = .frame len rest) : 4 + len ≤ input.length := (decode_frame_inv h).2

theorem decode_nil : decode ([] : List UInt8) = .eof := rfl

/-- 前缀不足 4 字节：要么干净 EOF，要么明确报错，不会当成一帧。 -/
theorem decode_short_prefix {input : List UInt8} (h : input.length < 4) :
    decode input = .eof ∨ decode input = .shortPrefix := by
  match input with
  | [] => exact Or.inl rfl
  | [_] => exact Or.inr rfl
  | [_, _] => exact Or.inr rfl
  | [_, _, _] => exact Or.inr rfl
  | b0 :: b1 :: b2 :: b3 :: r =>
      exfalso
      have h' : r.length + 4 < 4 := by simpa using h
      omega

/-- 有 4 个字节以上，就绝不会走到「干净关闭」和「前缀不足」这两条出口。 -/
theorem decode_ge4_not_eof {input : List UInt8} (h : 4 ≤ input.length) : decode input ≠ .eof := by
  match input with
  | [] => simp at h
  | [_] => simp at h
  | [_, _] => simp at h
  | [_, _, _] => simp at h
  | b0 :: b1 :: b2 :: b3 :: r => simp [decode, step_ne_eof]

theorem decode_ge4_not_short {input : List UInt8} (h : 4 ≤ input.length) :
    decode input ≠ .shortPrefix := by
  match input with
  | [] => simp at h
  | [_] => simp at h
  | [_, _] => simp at h
  | [_, _, _] => simp at h
  | b0 :: b1 :: b2 :: b3 :: r => simp [decode, step_ne_shortPrefix]

/-- 越界的长度前缀：直接拒，不做分配。 -/
theorem decode_tooLarge {b0 b1 b2 b3 : UInt8} {rest : List UInt8}
    (h : b0.toNat + b1.toNat * 256 + b2.toNat * 65536 + b3.toNat * 16777216 > MAX_FRAME) :
    decode (b0 :: b1 :: b2 :: b3 :: rest) = .tooLarge
      (b0.toNat + b1.toNat * 256 + b2.toNat * 65536 + b3.toNat * 16777216) := by
  show step (b0.toNat + b1.toNat * 256 + b2.toNat * 65536 + b3.toNat * 16777216) rest = _
  exact step_tooLarge h

theorem decode_truncated {b0 b1 b2 b3 : UInt8} {rest : List UInt8}
    (h1 : ¬ (b0.toNat + b1.toNat * 256 + b2.toNat * 65536 + b3.toNat * 16777216) > MAX_FRAME)
    (h2 : b0.toNat + b1.toNat * 256 + b2.toNat * 65536 + b3.toNat * 16777216 > rest.length) :
    decode (b0 :: b1 :: b2 :: b3 :: rest) = .truncated
      (b0.toNat + b1.toNat * 256 + b2.toNat * 65536 + b3.toNat * 16777216) := by
  show step (b0.toNat + b1.toNat * 256 + b2.toNat * 65536 + b3.toNat * 16777216) rest = _
  exact step_truncated h1 h2

/-! ### 编码与往返 -/

/-- 组一帧：超上限直接拒（对应 `write_message` 的 `TooLarge`）。 -/
def encode (body : List UInt8) : Option (List UInt8) :=
  if body.length ≤ MAX_FRAME then some (leBytes body.length ++ body) else none

theorem encode_ok {body : List UInt8} (h : body.length ≤ MAX_FRAME) :
    encode body = some (leBytes body.length ++ body) := by
  simp [encode, h]

theorem encode_none {body : List UInt8} (h : ¬ body.length ≤ MAX_FRAME) : encode body = none := by
  simp [encode, h]

/-- 小端前缀的四字节拼回去等于 `n % 2^32`。 -/
theorem prefix_sum (n : Nat) :
    (UInt8.ofNat (n % 256)).toNat
        + (UInt8.ofNat (n / 256 % 256)).toNat * 256
        + (UInt8.ofNat (n / 65536 % 256)).toNat * 65536
        + (UInt8.ofNat (n / 16777216 % 256)).toNat * 16777216
      = n % 4294967296 := by
  simp
  omega

/-- 长度 ≤ 16 MiB 的帧，前缀能精确表示它的长度（`u32::try_from` 不会溢出）。 -/
theorem prefix_sum_of_le {n : Nat} (h : n ≤ MAX_FRAME) :
    (UInt8.ofNat (n % 256)).toNat
        + (UInt8.ofNat (n / 256 % 256)).toNat * 256
        + (UInt8.ofNat (n / 65536 % 256)).toNat * 65536
        + (UInt8.ofNat (n / 16777216 % 256)).toNat * 16777216
      = n := by
  rw [maxFrame_eq] at h
  rw [prefix_sum, Nat.mod_eq_of_lt (by omega)]

/-- **往返**：`write_message` 写出去的帧，`read_message` 原样解回来。 -/
theorem decode_encode {body : List UInt8} (h : body.length ≤ MAX_FRAME) :
    decode (leBytes body.length ++ body) = .frame body.length [] := by
  have hsum := prefix_sum_of_le h
  simp only [leBytes, List.cons_append, List.nil_append]
  show step ((UInt8.ofNat (body.length % 256)).toNat
      + (UInt8.ofNat (body.length / 256 % 256)).toNat * 256
      + (UInt8.ofNat (body.length / 65536 % 256)).toNat * 65536
      + (UInt8.ofNat (body.length / 16777216 % 256)).toNat * 16777216) body
    = .frame body.length []
  rw [hsum]
  rw [step_frame_eq (by omega) (by simp)]
  simp

/-- **不多吃**：解一帧只消耗 `4 + len` 字节，后面的字节原样留给下一帧。 -/
theorem decode_leaves_rest {body tail : List UInt8} (h : body.length ≤ MAX_FRAME) :
    decode (leBytes body.length ++ (body ++ tail)) = .frame body.length tail := by
  have hsum := prefix_sum_of_le h
  simp only [leBytes, List.cons_append, List.nil_append]
  show step ((UInt8.ofNat (body.length % 256)).toNat
      + (UInt8.ofNat (body.length / 256 % 256)).toNat * 256
      + (UInt8.ofNat (body.length / 65536 % 256)).toNat * 65536
      + (UInt8.ofNat (body.length / 16777216 % 256)).toNat * 16777216) (body ++ tail)
    = .frame body.length tail
  rw [hsum]
  rw [step_frame_eq (by omega) (by simp)]
  simp

/-- 两帧拼在一起：先解出第一帧，剩下的正好是第二帧整段。 -/
theorem decode_two {a b : List UInt8} (ha : a.length ≤ MAX_FRAME) :
    decode (leBytes a.length ++ (a ++ (leBytes b.length ++ b))) = .frame a.length (leBytes b.length ++ b) :=
  decode_leaves_rest (tail := leBytes b.length ++ b) ha

/-- 允许写出去的长度一定装得进 `u32` 前缀。 -/
theorem write_len_fits {body : List UInt8} (h : body.length ≤ MAX_FRAME) :
    body.length < 4294967296 := by
  rw [maxFrame_eq] at h
  omega

end Qingjian.Platform.Codec
