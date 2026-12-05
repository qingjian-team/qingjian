/-
青简输入法 · 下载路径校验的规范与证明（Lean 4，无 mathlib 依赖）

对应实现：`crates/qingjian-download/src/path.rs`
  - `is_safe_name`     → `safeName`
  - `is_safe_rel_path` → `safeRel`

做法是「Lean 写规范并证明规范的性质」，与 Rust 实现之间靠一份共享样例表
（`relTable` / `nameTable`）加 Rust 侧差分测试对齐。`safeName` / `safeRel` 逐条照抄
Rust 的判定顺序，所以规范与实现的差距只剩「字符串怎么表示」这一层：

  * Rust 的 `str::len()` 是字节数，本文件用 `List Char` 的字符数。字节数 ≥ 字符数，
    因此「实现放行」蕴含「模型放行」：模型上证出的安全性对实现同样成立。
  * Rust 的 `chars().all(..)` 对应 `List.all`；`split('/')` 对应 `splitSlash`。
-/

namespace Qingjian.Download.Path

/-! ## 字符集 -/

/-- ASCII 字母或数字。 -/
def isAlnum (c : Char) : Bool :=
  let n := c.toNat
  (97 ≤ n && n ≤ 122) || (65 ≤ n && n ≤ 90) || (48 ≤ n && n ≤ 57)

/-- 单段名字允许的字符：ASCII 字母数字与 `-` `_` `.`。 -/
def isNameChar (c : Char) : Bool :=
  isAlnum c || c = '-' || c = '_' || c = '.'

/-- Windows 保留设备名（全用 `List Char` 表示，好处是全部可被内核直接算出）。 -/
def reservedStems : List (List Char) :=
  ["CON", "PRN", "AUX", "NUL",
   "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8", "COM9",
   "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9"].map String.toList

/-- 第一个 `.` 之前的主干。 -/
def stem : List Char → List Char
  | [] => []
  | c :: cs => if c = '.' then [] else c :: stem cs

/-- ASCII 小写转大写，其它字符原样。 -/
def upper (c : Char) : Char :=
  let n := c.toNat
  if 97 ≤ n && n ≤ 122 then Char.ofNat (n - 32) else c

/-- 是否撞 Windows 设备名：只看主干，忽略 ASCII 大小写。 -/
def reserved (cs : List Char) : Bool :=
  reservedStems.contains ((stem cs).map upper)

/-! ## 判定函数（照抄 Rust） -/

/-- 单段名字：非空、≤ 64、首尾不是 `.`、不是设备名、字符集受限。 -/
def safeName (cs : List Char) : Bool :=
  !cs.isEmpty && cs.length ≤ 64 && cs.head? ≠ some '.' && cs.getLast? ≠ some '.' &&
    !reserved cs && cs.all isNameChar

/-- 按 `/` 切段，语义同 Rust 的 `str::split('/')`：`""` 切出 `[""]`，`"a/"` 切出 `["a",""]`。 -/
def splitSlash : List Char → List (List Char)
  | [] => [[]]
  | c :: cs =>
      if c = '/' then [] :: splitSlash cs
      else
        match splitSlash cs with
        | [] => [[c]]
        | w :: ws => (c :: w) :: ws

/-- 相对路径：非空、≤ 200、最多三段、每段都是安全名字。 -/
def safeRel (cs : List Char) : Bool :=
  !cs.isEmpty && cs.length ≤ 200 && (splitSlash cs).length ≤ 3 &&
    (splitSlash cs).all safeName

/-! ## 命题形式与桥接 -/

/-- `safeName` 的命题形式，逐条对应，便于证明。 -/
def SafeName (cs : List Char) : Prop :=
  cs.isEmpty = false ∧ cs.length ≤ 64 ∧ cs.head? ≠ some '.' ∧ cs.getLast? ≠ some '.' ∧
    reserved cs = false ∧ ∀ c ∈ cs, isNameChar c = true

/-- `safeRel` 的命题形式。 -/
def SafeRel (cs : List Char) : Prop :=
  cs.isEmpty = false ∧ cs.length ≤ 200 ∧ (splitSlash cs).length ≤ 3 ∧
    ∀ c ∈ splitSlash cs, safeName c = true

theorem safeName_iff (cs : List Char) : safeName cs = true ↔ SafeName cs := by
  simp [safeName, SafeName, Bool.and_eq_true, List.all_eq_true, and_assoc]

theorem safeRel_iff (cs : List Char) : safeRel cs = true ↔ SafeRel cs := by
  simp [safeRel, SafeRel, Bool.and_eq_true, List.all_eq_true, and_assoc]

/-! ## 单段名字的性质 -/

theorem isNameChar_slash : isNameChar '/' = false := by decide

theorem safeName_ne_nil {cs : List Char} (h : safeName cs = true) : cs ≠ [] := by
  have h' := (safeName_iff cs).1 h
  intro hc
  subst hc
  simpa using h'.1

theorem safeName_head {cs : List Char} (h : safeName cs = true) : cs.head? ≠ some '.' :=
  ((safeName_iff cs).1 h).2.2.1

theorem safeName_chars {cs : List Char} (h : safeName cs = true) :
    ∀ c ∈ cs, isNameChar c = true :=
  ((safeName_iff cs).1 h).2.2.2.2.2

/-- 安全名字不可能是 `..`：它首字符就是 `.`，被「不以 `.` 开头」挡掉。 -/
theorem safeName_ne_dotdot {cs : List Char} (h : safeName cs = true) : cs ≠ ['.', '.'] := by
  intro hc
  subst hc
  exact safeName_head h rfl

/-- 安全名字里没有 `/`。 -/
theorem safeName_no_slash {cs : List Char} (h : safeName cs = true) : '/' ∉ cs := by
  intro hmem
  have hs := safeName_chars h '/' hmem
  rw [isNameChar_slash] at hs
  exact Bool.noConfusion hs

/-! ## 路径展开模型 -/

/-- 把相对路径逐段贴到当前目录（用倒序栈表示）；遇到 `..` 上跳一级，跳到顶就失败。 -/
def resolve : List (List Char) → List (List Char) → Option (List (List Char))
  | st, [] => some st
  | st, c :: cs =>
      if c = ['.', '.'] then
        match st with
        | [] => none
        | _ :: st' => resolve st' cs
      else resolve (c :: st) cs

/-- 只要每一段都不是 `..`，展开就是单纯的下降：栈里只在前面压段，从不弹。 -/
theorem resolve_safe (cwd cs : List (List Char))
    (h : ∀ c ∈ cs, c ≠ ['.', '.']) : resolve cwd cs = some (cs.reverse ++ cwd) := by
  induction cs generalizing cwd with
  | nil => rfl
  | cons c cs ih =>
      have hc : c ≠ ['.', '.'] := h c (by simp)
      have hrest : ∀ d ∈ cs, d ≠ ['.', '.'] := fun d hd => h d (by simp [hd])
      have step : resolve cwd (c :: cs) = resolve (c :: cwd) cs := by
        simp [resolve, hc]
      rw [step, ih (c :: cwd) hrest]
      simp

/-- 展开结果以 `cwd` 为后缀，即仍在其下。 -/
theorem resolve_under (cwd cs : List (List Char)) (h : ∀ c ∈ cs, c ≠ ['.', '.']) :
    ∃ rest, resolve cwd cs = some (rest ++ cwd) :=
  ⟨cs.reverse, resolve_safe cwd cs h⟩

/-! ## 主页定理 -/

theorem safeRel_components {cs : List Char} (h : safeRel cs = true) :
    ∀ c ∈ splitSlash cs, safeName c = true :=
  ((safeRel_iff cs).1 h).2.2.2

/-- 通过 `is_safe_rel_path` 的远端字符串，展开后绝不会离开工作目录。 -/
theorem safeRel_stays_under (cwd : List (List Char)) {s : List Char} (h : safeRel s = true) :
    ∃ rest, resolve cwd (splitSlash s) = some (rest ++ cwd) := by
  apply resolve_under
  intro c hc
  exact safeName_ne_dotdot (safeRel_components h c hc)

theorem safeRel_no_dotdot {s : List Char} (h : safeRel s = true) :
    ∀ c ∈ splitSlash s, c ≠ ['.', '.'] :=
  fun c hc => safeName_ne_dotdot (safeRel_components h c hc)

/-! ## 样例表：与 Rust 侧 `path::tests` 共用同一批输入 -/

/-- `(输入, 期望的 is_safe_rel_path)`。改这张表要同步改 `path.rs` 的差分测试。 -/
def relTable : List (String × Bool) :=
  [ ("dicts/domain-medicine.qj", true)
  , ("models/zhiyi-onnx", true)
  , ("glossaries/glossary-ja.qj", true)
  , ("dicts/../../evil.qj", false)
  , ("/etc/passwd", false)
  , ("models/../..", false)
  , ("dicts//x.qj", false)
  , ("CON", false)
  , ("", false)
  , ("a/b/c/d", false)
  ]

def nameTable : List (String × Bool) :=
  [ ("domain-medicine", true)
  , ("zhiyi-onnx-v1.0.0", true)
  , ("glossary-ja", true)
  , ("..", false)
  , (".", false)
  , ("", false)
  , ("a/b", false)
  , (".hidden", false)
  , ("trailing.", false)
  , ("NUL", false)
  ]

/-- 样例表在模型上全部成立；`native_decide` 让它编译期算完，不需要额外公理。 -/
theorem relTable_ok : relTable.all (fun p => safeRel p.1.toList == p.2) := by decide

theorem nameTable_ok : nameTable.all (fun p => safeName p.1.toList == p.2) := by decide

end Qingjian.Download.Path
