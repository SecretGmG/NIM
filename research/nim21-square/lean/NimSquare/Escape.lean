import NimSquare.Arms

/-!
# Testing a hypothetical winning opening by playing it twice

A test starts with holes that split into a size-k opening and a reply.
If k wins, this board is N and every move to P must destroy *all*
such decompositions. The test itself can be N even when k loses.
-/

open Finset

namespace NimSquare

variable {n k : ℕ} {H : Board}

/-- An escape destroys all ways of playing the original opening size. -/
def Escape (n k : ℕ) (H : Board) : Prop :=
  ∃ C, IsMove (rect n n \ H) C ∧ Lose (rect n n \ (H ∪ C)) ∧ ¬ Split (H ∪ C) k

theorem Wins.no_split (hw : Wins n k) (hs : H ⊆ rect n n) (hd : Split H k) :
    ¬ Lose (rect n n \ H) := by
  obtain ⟨A,B,rfl,hab,ha,hb,hla,hlb,rfl⟩ := hd
  have hA : IsMove (rect n n) A := ⟨subset_union_left.trans hs,ha,hla⟩
  have hB : IsMove (rect n n \ A) B :=
    ⟨subset_sdiff.mpr ⟨subset_union_right.trans hs,hab.symm⟩,hb,hlb⟩
  have h := (lose_iff _).mp ((opening_equiv hA).2.mpr hw.2.2) _ hB
  rwa [sdiff_sdiff_left] at h

theorem Wins.escape (hw : Wins n k) (hs : H ⊆ rect n n) (hd : Split H k) :
    Escape n k H := by
  have h := hw.no_split hs hd
  rw [lose_iff] at h
  push Not at h
  obtain ⟨C,hC,hl⟩ := h
  rw [sdiff_sdiff_left] at hl
  exact ⟨C,hC,hl,fun hsplit => hw.no_split
    (union_subset hs (hC.1.trans sdiff_subset)) hsplit hl⟩

/-- Every winning opening must pass every test, including tests in
which the two moves together still fit on one line. Conversely a losing
opening has a reply to P, which is itself a failed test. -/
theorem wins_iff_escapes (hk : 0 < k) (hn : k ≤ n) :
    Wins n k ↔ ∀ H ⊆ rect n n, Split H k → Escape n k H := by
  refine ⟨fun hw _ => hw.escape, ?_⟩
  intro tests
  refine ⟨hk,hn,?_⟩
  rw [lose_iff]
  intro B hB hl
  have ha := opening_move hk hn
  obtain ⟨hs,hd⟩ := subset_sdiff.mp hB.1
  obtain ⟨C,hC,hp,_⟩ := tests _ (union_subset ha.1 hs)
    ⟨_,_,rfl,hd.symm,ha.2.1,hB.2.1,ha.2.2,hB.2.2,opening_card k⟩
  rw [sdiff_sdiff_left] at hl
  exact (lose_iff _).mp hl C hC (by rwa [sdiff_sdiff_left])

/-- When the moves have equal size, a winning continuation has to
depart from both lines, even for two singletons. -/
theorem Wins.double (hw : Wins n k) {A B : Board} (ha : IsMove (rect n n) A)
    (hb : IsMove (rect n n) B) (hd : Disjoint A B) (hka : A.card = k)
    (hkb : B.card = k) :
    ∃ C, IsMove (rect n n \ (A ∪ B)) C ∧ Lose (rect n n \ ((A ∪ B) ∪ C)) ∧
      ¬ InLine (A ∪ C) ∧ ¬ InLine (B ∪ C) := by
  obtain ⟨C,hC,hp,hn⟩ := hw.escape (union_subset ha.1 hb.1)
    ⟨A,B,rfl,hd,ha.2.1,hb.2.1,ha.2.2,hb.2.2,hka⟩
  have hc := (subset_sdiff.mp hC.1).2.symm
  refine ⟨C,hC,hp,fun h => hn ?_,fun h => hn ?_⟩
  · exact ⟨B,A ∪ C,by rw [← union_assoc, union_comm B A],
      disjoint_union_right.mpr ⟨hd.symm,Disjoint.mono_left subset_union_right hc⟩,
      hb.2.1,ha.2.1.mono subset_union_left,hb.2.2,h,hkb⟩
  · exact ⟨A,B ∪ C,(union_assoc _ _ _).symm,
      disjoint_union_right.mpr ⟨hd,Disjoint.mono_left subset_union_left hc⟩,
      ha.2.1,hb.2.1.mono subset_union_left,ha.2.2,h,hka⟩

/-- The holes consist of the crossing, one more cell on the row and
b more on the column. They support openings of sizes 1, b and b+1. -/
theorem hook_splits {b : ℕ} (hb : 0 < b) (hbn : b < n) :
    holes 1 b ⊆ rect n n ∧ Split (holes 1 b) 1 ∧
      Split (holes 1 b) b ∧ Split (holes 1 b) (b + 1) := by
  let A : Board := {0} ×ˢ Icc 1 1
  let B : Board := Icc 1 b ×ˢ {0}
  let x : Cell := (0,0)
  have ha : A.Nonempty := ⟨(0,1), by simp [A]⟩
  have hb' : B.Nonempty := ⟨(1,0), by simp [B]; omega⟩
  have hd : Disjoint A B := by
    rw [disjoint_left]
    rintro ⟨i,j⟩
    simp [A, B]
    omega
  have he : x ∉ B := by simp [x, B]
  have hd₁ : Disjoint (insert x A) B := by simp [he, hd]
  have hd₂ : Disjoint A (insert x B) := by simp [x, A, B]
  have h₁ : insert x A ∪ B = holes 1 b := by change _ = insert x (A ∪ B); ext; simp
  have h₂ : A ∪ insert x B = holes 1 b := by change _ = insert x (A ∪ B); ext; simp
  have hr : InLine (insert x A) := Or.inl ⟨0, by simp [x, A]⟩
  have hc : InLine (insert x B) := Or.inr ⟨0, by simp [x, B]⟩
  have hra : InLine A := Or.inl ⟨0, by simp [A]⟩
  have hbc : InLine B := Or.inr ⟨0, by simp [B]⟩
  have hcard : B.card = b := by simp [B, Nat.card_Icc]
  refine ⟨?_, ⟨A,_,h₂,hd₂,ha,insert_nonempty _ _,hra,hc,by simp [A]⟩,
    ⟨B,_,(union_comm _ _).trans h₁,hd₁.symm,hb',insert_nonempty _ _,hbc,hr,hcard⟩,
    ⟨_,A,(union_comm _ _).trans h₂,hd₂.symm,insert_nonempty _ _,ha,hc,hra,?_⟩⟩
  · rintro ⟨i,j⟩
    simp only [holes, rect, mem_insert, mem_union, mem_product, mem_range,
      mem_Icc, mem_singleton, Prod.mk.injEq]
    omega
  · rw [card_insert_of_notMem he, hcard]

/-- No winning move destroys either designated opening size. The
first test also protects the singleton. No outcome of the hook is assumed. -/
def HookTest (n b : ℕ) : Prop :=
  ¬ Escape n b (holes 1 b) ∧ ¬ Escape n (b + 1) (holes 1 b) ∧
    (b = 2 → ¬ Escape n 1 (holes 1 b))

theorem HookTest.excludes {b : ℕ} (test : HookTest n b) (hb : 0 < b) (hbn : b < n)
    (hk : k = b ∨ k = b + 1 ∨ (k = 1 ∧ b = 2)) : ¬ Wins n k := by
  obtain ⟨hs,h1,h2,h3⟩ := hook_splits hb hbn
  intro hw
  rcases hk with rfl | rfl | ⟨rfl,hb2⟩
  · exact test.1 (hw.escape hs h2)
  · exact test.2.1 (hw.escape hs h3)
  · exact test.2.2 hb2 (hw.escape hs h1)

/-- A sufficient condition for all odd sides from 5 onward. It fails
on 5 and passes on 7. No uniform validity is asserted. -/
theorem lose_of_hook_tests {m : ℕ} (hm : 2 ≤ m)
    (tests : ∀ i, 0 < i → i < m → HookTest (2 * m + 1) (2 * i)) :
    Lose (rect (2 * m + 1) (2 * m + 1)) := by
  apply (lose_square_iff (m := m) (by omega)).mpr
  intro A hA hlt hl
  have hw := wins_of_move hA hl
  by_cases h : A.card = 1
  · exact (tests 1 (by omega) (by omega)).excludes (by omega) (by omega) (by omega) hw
  · have := hw.1
    exact (tests (A.card / 2) (by omega) (by omega)).excludes
      (by omega) (by omega) (by omega) hw

theorem lose_rect9_of_hook_tests (h₂ : HookTest 9 2) (h₄ : HookTest 9 4)
    (h₆ : HookTest 9 6) : Lose (rect 9 9) := by
  apply lose_of_hook_tests (m := 4) (by decide)
  intro i hi hj
  interval_cases i <;> assumption

/-- Weighted lower bound on the number of distinct P profiles needed
after a winning opening. Each test is a set of holes. The profile can
be any function of the final holes. The candidate sets may overestimate
the options, and no optimality of the weights is needed. -/
theorem Wins.profile_bound {α : Type} [DecidableEq α] (hw : Wins n k)
    (tests : Finset Board) (wt : Board → ℕ) (profile : Board → α)
    (candidates : Board → Finset α) (cap : ℕ)
    (valid : ∀ H ∈ tests, H ⊆ rect n n ∧ Split H k)
    (includeAll : ∀ H ∈ tests, ∀ C, IsMove (rect n n \ H) C →
      ¬ Split (H ∪ C) k → profile (H ∪ C) ∈ candidates H)
    (capacity : ∀ t, (∑ H ∈ tests, if t ∈ candidates H then wt H else 0) ≤ cap) :
    ∃ reply : Board → Board,
      (∀ H ∈ tests, IsMove (rect n n \ H) (reply H) ∧ Lose (rect n n \ (H ∪ reply H))) ∧
      (∑ H ∈ tests, wt H) ≤ (tests.image fun H => profile (H ∪ reply H)).card * cap := by
  classical
  have aux : ∀ H ∈ tests, ∃ C, IsMove (rect n n \ H) C ∧
      Lose (rect n n \ (H ∪ C)) ∧ ¬ Split (H ∪ C) k :=
    fun H h => hw.escape (valid H h).1 (valid H h).2
  choose! reply hr using aux
  refine ⟨reply, fun H h => ⟨(hr H h).1, (hr H h).2.1⟩, ?_⟩
  let f := fun H => profile (H ∪ reply H)
  let used := tests.image f
  let weight := fun H t => if t ∈ candidates H then wt H else 0
  calc
    _ ≤ ∑ H ∈ tests, ∑ t ∈ used, weight H t := by
      apply sum_le_sum
      intro H h
      have hm : f H ∈ candidates H := includeAll H h _ (hr H h).1 (hr H h).2.2
      have he : wt H = weight H (f H) := by simp [weight, hm]
      rw [he]
      exact single_le_sum (f := weight H) (fun _ _ => Nat.zero_le _)
        (mem_image_of_mem f h)
    _ = ∑ t ∈ used, ∑ H ∈ tests, weight H t := sum_comm
    _ ≤ ∑ _t ∈ used, cap := sum_le_sum fun t _ => capacity t
    _ = used.card * cap := by simp

end NimSquare
