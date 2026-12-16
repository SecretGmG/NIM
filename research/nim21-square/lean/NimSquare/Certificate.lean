import NimSquare.Small
import NimSquare.Relabel

/-!
# A strategy certificate for subsets of a 5×5 square

Each entry gives a board and one reply per legal attack. A reply identifies
a second deletion and a target entry up to relabelling. The table can refer
to itself in any order. Two strict deletions justify induction on cardinality.
-/

open Finset Function

namespace NimSquare.Five

/-- A row-major bit mask, interpreted using the original game definition. -/
def cells (b : ℕ) : Board := (rect 5 5).filter fun x => b.testBit (5 * x.1 + x.2)

@[simp] theorem mem_cells {b r c : ℕ} :
    (r, c) ∈ cells b ↔ (r < 5 ∧ c < 5) ∧ b.testBit (5 * r + c) = true := by
  simp [cells, rect]

def tr (b : ℕ) : ℕ :=
  ((b &&& 0x100000) >>> 16) ||| ((b &&& 0x208000) >>> 12) |||
  ((b &&& 0x410400) >>> 8) ||| ((b &&& 0x820820) >>> 4) ||| (b &&& 0x1041041) |||
  ((b &&& 0x82082) <<< 4) ||| ((b &&& 0x4104) <<< 8) |||
  ((b &&& 0x208) <<< 12) ||| ((b &&& 0x10) <<< 16)

def rows (b : ℕ) (p : ℕ → ℕ) : ℕ :=
  ((b >>> (5*p 0)) &&& 31) ||| (((b >>> (5*p 1)) &&& 31) <<< 5) |||
  (((b >>> (5*p 2)) &&& 31) <<< 10) ||| (((b >>> (5*p 3)) &&& 31) <<< 15) |||
  (((b >>> (5*p 4)) &&& 31) <<< 20)

def cols (b : ℕ) (p : ℕ → ℕ) : ℕ :=
  ((b >>> p 0) &&& 0x108421) ||| (((b >>> p 1) &&& 0x108421) <<< 1) |||
  (((b >>> p 2) &&& 0x108421) <<< 2) ||| (((b >>> p 3) &&& 0x108421) <<< 3) |||
  (((b >>> p 4) &&& 0x108421) <<< 4)

set_option maxHeartbeats 1600000 in
-- Normalize the bit operations at all 25 coordinates.
theorem tr_bit (b r c : ℕ) (hr : r < 5) (hc : c < 5) :
    (tr b).testBit (5*r+c) = b.testBit (5*c+r) := by
  interval_cases r <;> interval_cases c <;>
    simp only [tr, Nat.testBit_or, Nat.testBit_shiftLeft, Nat.testBit_shiftRight,
      Nat.testBit_and] <;> norm_num [Nat.testBit_eq_decide_div_mod_eq]

set_option maxHeartbeats 1600000 in
-- Normalize the bit operations at all 25 coordinates.
theorem rows_bit (b : ℕ) (p : ℕ → ℕ) (r c : ℕ) (hr : r < 5) (hc : c < 5) :
    (rows b p).testBit (5*r+c) = b.testBit (5*p r+c) := by
  interval_cases r <;> interval_cases c <;>
    simp only [rows, Nat.testBit_or, Nat.testBit_shiftLeft, Nat.testBit_shiftRight,
      Nat.testBit_and] <;> norm_num [Nat.testBit_eq_decide_div_mod_eq]

set_option maxHeartbeats 1600000 in
-- Normalize the bit operations at all 25 coordinates.
theorem cols_bit (b : ℕ) (p : ℕ → ℕ) (r c : ℕ) (hr : r < 5) (hc : c < 5) :
    (cols b p).testBit (5*r+c) = b.testBit (5*r+p c) := by
  interval_cases r <;> interval_cases c <;>
    simp only [cols, Nat.testBit_or, Nat.testBit_shiftLeft, Nat.testBit_shiftRight,
      Nat.testBit_and] <;> norm_num [Nat.testBit_eq_decide_div_mod_eq, add_comm]


/-- Factoradic digits give four successive swaps. Extra codes are harmless. -/
def digit (p i : ℕ) : ℕ := i + (p / (match i with | 0 => 1 | 1 => 5 | 2 => 20 | _ => 60)) % (5-i)

def order (p : ℕ) : ℕ → ℕ :=
  sw 0 (digit p 0) ∘ sw 1 (digit p 1) ∘ sw 2 (digit p 2) ∘ sw 3 (digit p 3)

theorem symmetry_order (p q : ℕ) : Symmetry 5 (Prod.map (order p) (order q)) := by
  have step (i : ℕ) (hi : i < 4) :
      Symmetry 5 (Prod.map (sw i (digit p i)) (sw i (digit q i))) := by
    have hinv (a : ℕ) : Involutive (sw i a) := by intro j; unfold sw; split_ifs <;> omega
    have hlt (s : ℕ) : digit s i < 5 := by
      unfold digit
      generalize s / _ = k
      have := Nat.mod_lt k (show 0 < 5-i by omega)
      omega
    apply symmetry_pair (hinv _) (hinv _)
    all_goals
      intro j hj
      have := hlt p
      have := hlt q
      unfold sw
      split_ifs <;> omega
  exact (step 0 (by decide)).comp ((step 1 (by decide)).comp
    ((step 2 (by decide)).comp (step 3 (by decide))))

theorem image_eq {a b : ℕ} {f : Cell → Cell} (hf : Symmetry 5 f)
    (h : ∀ r < 5, ∀ c < 5, a.testBit (5 * r + c) =
      b.testBit (5 * (f (r, c)).1 + (f (r, c)).2)) :
    (cells a).image f = cells b := by
  ext y
  constructor
  · intro hy
    obtain ⟨⟨r,c⟩, hx, rfl⟩ := mem_image.mp hy
    obtain ⟨hi, hb⟩ := mem_cells.mp hx
    refine mem_filter.mpr ⟨?_, (h _ hi.1 _ hi.2).symm.trans hb⟩
    rw [← hf.full]
    exact mem_image_of_mem _ (mem_filter.mp hx).1
  · intro hy
    obtain ⟨hi,hb⟩ := mem_filter.mp hy
    rw [← hf.full] at hi
    obtain ⟨⟨r,c⟩,hx,rfl⟩ := mem_image.mp hi
    simp only [rect, mem_product, mem_range] at hx
    exact mem_image.mpr ⟨(r,c), mem_cells.mpr ⟨hx, (h _ hx.1 _ hx.2).trans hb⟩, rfl⟩

def orient (b t : ℕ) : ℕ := if t = 0 then b else tr b

def rename (b t p q : ℕ) : ℕ := cols (rows (orient b t) (order p)) (order q)

theorem rename_spec (b t p q : ℕ) :
    let S := cells (rename b t p q)
    (Lose S ↔ Lose (cells b)) ∧ S.card = (cells b).card := by
  have hsym := symmetry_order p q
  have he : (cells (rename b t p q)).image (Prod.map (order p) (order q)) =
      cells (orient b t) := by
    apply image_eq hsym
    intro r hr c hc
    have ht : (order p r, order q c) ∈ rect 5 5 := by
      rw [← hsym.full]
      exact mem_image_of_mem (Prod.map (order p) (order q)) (a := (r,c))
        (by simp [rect, hr, hc])
    simp only [rect, mem_product, mem_range] at ht
    rw [rename, cols_bit _ _ _ _ hr hc, rows_bit _ _ _ _ hr ht.2]
    rfl
  have hs : (Lose (cells (orient b t)) ↔ Lose (cells b)) ∧
      (cells (orient b t)).card = (cells b).card := by
    unfold orient
    split
    · simp
    · have ht : (cells (tr b)).image Prod.swap = cells b :=
        image_eq symmetry_swap (fun r hr c hc => tr_bit _ _ _ hr hc)
      rw [← ht, lose_transpose, card_image_of_injective _ Prod.swap_injective]
      simp
  dsimp
  rw [← he, hsym.lose, card_image_of_injective _ hsym.inj] at hs
  exact hs


/-! ### Exhaustive list of attacks -/

/-- 31 nonempty subsets per line. Singletons occur twice. -/
def mask (i : ℕ) : ℕ :=
  let m := (i % 31 + 1) <<< (5 * (i / 31 % 5))
  if i < 155 then m else tr m

def line (i : ℕ) : Board :=
  if i < 5 then {i} ×ˢ range 5 else range 5 ×ˢ {i - 5}

set_option maxHeartbeats 8000000 in
-- Check all subsets of the ten lines in the kernel.
theorem masks_cover : ∀ i ∈ range 10,
    ((line i).powerset.erase ∅) ⊆ (range 31).image (fun j => cells (mask (31*i+j))) := by
  decide +kernel

set_option maxHeartbeats 2000000 in
-- Check all 310 masks in the kernel.
theorem masks_legal : ∀ i ∈ range 310, mask i < 2^25 ∧
    (cells (mask i)).Nonempty ∧ lineB (cells (mask i)) = true := by
  decide +kernel

theorem subset_bits {a b : ℕ} (ha : a < 2 ^ 25) :
    a &&& b = a ↔ cells a ⊆ cells b := by
  constructor
  · intro he
    rintro ⟨r,c⟩ hx
    obtain ⟨hi, hb⟩ := mem_cells.mp hx
    have h := congrArg (fun n : ℕ => n.testBit (5*r+c)) he
    simp only [Nat.testBit_and, hb, Bool.true_and] at h
    exact mem_cells.mpr ⟨hi,h⟩
  · intro h
    apply Nat.eq_of_testBit_eq
    intro k
    rw [Nat.testBit_and]
    by_cases hk : k < 25
    · have he : 5 * (k/5) + k%5 = k := by omega
      have hm := @h (k/5,k%5)
      simp only [mem_cells, he] at hm
      have hi : k/5 < 5 ∧ k%5 < 5 := by omega
      cases ht : a.testBit k with
      | false => simp
      | true => simp [(hm ⟨hi,ht⟩).2]
    · have hh : a < 2^k := ha.trans_le (Nat.pow_le_pow_right (by decide) (by omega))
      simp [Nat.testBit_lt_two_pow hh]

theorem delete_eq {a b : ℕ} (h : cells a ⊆ cells b) :
    cells b \ cells a = cells (b ^^^ a) := by
  ext ⟨r,c⟩
  have hs := @h (r,c)
  simp only [mem_sdiff, mem_cells, Nat.testBit_xor] at *
  cases ha : a.testBit (5*r+c) <;> cases hb : b.testBit (5*r+c) <;>
    simp [ha,hb] at *
  tauto

theorem attack_index {b : ℕ} {A : Board} (h : IsMove (cells b) A) :
    ∃ i < 310, A = cells (mask i) ∧ mask i &&& b = mask i := by
  obtain ⟨hsub,hne,hline⟩ := h
  obtain ⟨⟨r,c⟩, hx⟩ := hne
  have hi := (mem_cells.mp (hsub hx)).1
  obtain ⟨l, hl, hlA⟩ : ∃ l < 10, A ⊆ line l := by
    rcases hline with ⟨i, hrow⟩ | ⟨j, hcol⟩
    · have he : r = i := hrow _ hx
      subst i
      refine ⟨r, by omega, ?_⟩
      rintro ⟨u,v⟩ huv
      have hu : u = r := hrow _ huv
      simp [line, hi.1, hu, (mem_cells.mp (hsub huv)).1.2]
    · have he : c = j := hcol _ hx
      subst j
      refine ⟨5+c, by omega, ?_⟩
      rintro ⟨u,v⟩ huv
      have hv : v = c := hcol _ huv
      simp [line, hv, (mem_cells.mp (hsub huv)).1.1]
  have ha : A ∈ (line l).powerset.erase ∅ :=
    mem_erase.mpr ⟨Nonempty.ne_empty ⟨_,hx⟩, mem_powerset.mpr hlA⟩
  obtain ⟨j,hj,he⟩ := mem_image.mp (masks_cover l (mem_range.mpr hl) ha)
  have hi' : 31*l+j < 310 := by simp only [mem_range] at hj; omega
  refine ⟨_,hi',he.symm,(subset_bits (masks_legal _ (mem_range.mpr hi')).1).mpr ?_⟩
  rwa [he]


/-! ### Checking the table

The book packs 25-bit boards into seven hex digits each. A witness uses
32 bits per legal attack, in order of increasing significance starting at
attack 309. Each word contains the reply index (9 bits), column and row
permutations (7 each), transpose flag (1) and target board index (8).
The leading 1 marks the end of a sequence.
-/

def atIndex (book i : ℕ) : ℕ := (book >>> (28*i)) &&& 0x1ffffff

def replyOK (book n x w : ℕ) : Bool :=
  let j := w &&& 511
  let i := (w >>> 24) &&& 255
  let a := mask j
  decide (j < 310) && decide (i < n) && (a &&& x == a) &&
    (x ^^^ a == rename (atIndex book i) ((w >>> 23) &&& 1)
      ((w >>> 16) &&& 127) ((w >>> 9) &&& 127))

def check (book n b : ℕ) : ℕ → ℕ → Bool
  | 0, w => w == 1
  | k+1, w =>
    let a := mask k
    if a &&& b == a then
      replyOK book n (b ^^^ a) w && check book n b k (w >>> 32)
    else check book n b k w

def batch (book n start : ℕ) : List ℕ → Bool
  | [] => true
  | w :: ws => check book n (atIndex book start) 310 w && batch book n (start+1) ws


theorem reply_sound {book n x w : ℕ} (h : replyOK book n x w = true)
    (ih : ∀ i < n, (cells (atIndex book i)).card < (cells x).card →
      Lose (cells (atIndex book i))) : ¬ Lose (cells x) := by
  simp only [replyOK, Bool.and_eq_true, decide_eq_true_eq, beq_iff_eq] at h
  obtain ⟨⟨⟨hj,hi⟩,hsub⟩,he⟩ := h
  obtain ⟨hlt,hne,hline⟩ := masks_legal _ (mem_range.mpr hj)
  have hmove : IsMove (cells x) (cells (mask (w &&& 511))) :=
    ⟨(subset_bits hlt).mp hsub, hne, (lineB_iff hne).mp hline⟩
  have hc := hmove.card_lt
  apply not_lose_of_move hmove
  rw [delete_eq hmove.1, he] at hc ⊢
  rw [(rename_spec ..).2] at hc
  exact (rename_spec ..).1.mpr (ih _ hi hc)

theorem check_covers {book n b k w : ℕ} (h : check book n b k w = true)
    (i : ℕ) (hi : i < k) (hs : mask i &&& b = mask i) :
    ∃ u, replyOK book n (b ^^^ mask i) u = true := by
  induction k generalizing w with
  | zero => omega
  | succ k ih =>
    rw [check] at h
    by_cases he : i = k
    · subst k
      simp only [hs, beq_self_eq_true, ite_true, Bool.and_eq_true] at h
      exact ⟨_,h.1⟩
    · dsimp only at h
      split at h
      · rw [Bool.and_eq_true] at h
        exact ih h.2 (by omega)
      · exact ih h (by omega)

theorem batch_entry {book n start : ℕ} {ws : List ℕ} (h : batch book n start ws = true)
    (i : ℕ) (hl : start ≤ i) (hu : i < start + ws.length) :
    ∃ w, check book n (atIndex book i) 310 w = true := by
  induction ws generalizing start with
  | nil => simp at hu; omega
  | cons w ws ih =>
    rw [batch, Bool.and_eq_true] at h
    by_cases he : i = start
    · subst i; exact ⟨_,h.1⟩
    · simp only [List.length_cons] at hu
      exact ih h.2 (by omega) (by omega)

/-- No assumptions about the search, the ordering of the entries or the
absence of cycles in the supplied indices. Each verified reply strictly
decreases the number of live cells. -/
theorem batch_sound {book n : ℕ} {ws : List ℕ} (h : batch book n 0 ws = true)
    (hlen : n = ws.length) (i : ℕ) (hi : i < n) : Lose (cells (atIndex book i)) := by
  induction hn : (cells (atIndex book i)).card using Nat.strong_induction_on generalizing i with
  | _ d ih =>
    obtain ⟨w, hw⟩ := batch_entry h i (by omega) (by omega)
    rw [lose_iff]
    intro A hA
    obtain ⟨j, hj, rfl, hs⟩ := attack_index hA
    obtain ⟨u, hu⟩ := check_covers hw j hj hs
    have hlt := hA.card_lt
    rw [delete_eq hA.1] at hlt ⊢
    exact reply_sound hu fun l hl hc => ih _ (hn ▸ hc.trans hlt) l hl rfl

end NimSquare.Five
