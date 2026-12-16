import NimSquare.Cover

/-!
# Missing crossings

After deleting the crossing and positive numbers a and b of other cells
from its row and column, the same board answers a, a+1, b and b+1.
The losing pairs form a partial matching, with loops allowed.
-/

open Finset

namespace NimSquare

/-- The parameters count holes outside the crossing, which is also gone. -/
def holes (a b : ℕ) : Board :=
  insert (0, 0) (({0} ×ˢ Icc 1 a) ∪ (Icc 1 b ×ˢ {0}))

def ArmPair (n a b : ℕ) : Prop :=
  0 < a ∧ a < n ∧ 0 < b ∧ b < n ∧ Lose (rect n n \ holes a b)

variable {n a b c : ℕ}

theorem ArmPair.symm (h : ArmPair n a b) : ArmPair n b a := by
  obtain ⟨ha,han,hb,hbn,hl⟩ := h
  refine ⟨hb,hbn,ha,han,?_⟩
  rw [← lose_transpose, image_sdiff _ _ Prod.swap_injective, rect_transpose,
    holes, image_insert, image_union, image_swap_product, image_swap_product, union_comm]
  exact hl

private theorem no_second_partner (h : ArmPair n a b) (g : ArmPair n a c) (hlt : b < c) :
    False := by
  let D : Board := Icc (b + 1) c ×ˢ {0}
  have hm : IsMove (rect n n \ holes a b) D := by
    refine ⟨?_, ⟨(c,0),by simp [D]; omega⟩, Or.inr ⟨0,by simp [D]⟩⟩
    have hn := g.2.2.2.1
    rintro ⟨i,j⟩
    simp only [D, holes, rect, mem_product, mem_Icc, mem_singleton, mem_sdiff,
      mem_range, mem_insert, Prod.mk.injEq, mem_union]
    omega
  apply (lose_iff _).mp h.2.2.2.2 D hm
  have he : holes a b ∪ D = holes a c := by
    ext ⟨i,j⟩
    simp only [D, holes, mem_union, mem_insert, Prod.mk.injEq, mem_product,
      mem_Icc, mem_singleton]
    omega
  rw [sdiff_sdiff_left]
  change Lose (rect n n \ (holes a b ∪ D))
  rw [he]
  exact g.2.2.2.2

/-- There is at most one losing partner for any arm length. -/
theorem ArmPair.unique (h : ArmPair n a b) (g : ArmPair n a c) : b = c := by
  rcases lt_trichotomy b c with hlt | he | hgt
  · exact (no_second_partner h g hlt).elim
  · exact he
  · exact (no_second_partner g h hgt).elim

theorem ArmPair.covers (h : ArmPair n a b) :
    Covered n a ∧ Covered n (a + 1) ∧ Covered n b ∧ Covered n (b + 1) := by
  obtain ⟨ha,han,hb,hbn,hl⟩ := h
  let A : Board := {0} ×ˢ Icc 1 a
  let B : Board := Icc 1 b ×ˢ {0}
  have hA : (0,1) ∈ A := by simp [A]; omega
  have hB : (1,0) ∈ B := by simp [B]; omega
  have hd : Disjoint A B := by
    rw [disjoint_left]
    rintro ⟨i,j⟩
    simp [A, B]
    omega
  have hsub : holes a b ⊆ rect n n := by
    rintro ⟨i,j⟩
    simp only [holes, rect, mem_insert, mem_union, mem_product, mem_range,
      mem_Icc, mem_singleton, Prod.mk.injEq]
    omega
  have hp : ¬ InLine (holes a b) := by
    have hu : (0,1) ∈ holes a b := mem_insert_of_mem (mem_union_left _ hA)
    have hv : (1,0) ∈ holes a b := mem_insert_of_mem (mem_union_right _ hB)
    rintro (⟨r,hr⟩ | ⟨c,hc⟩)
    · exact Nat.zero_ne_one ((hr _ hu).trans (hr _ hv).symm)
    · exact Nat.zero_ne_one ((hc _ hv).trans (hc _ hu).symm)
  have he := covers_four (x := (0,0)) ⟨_,hA⟩ ⟨_,hB⟩ hd
    (by simp [A]) (by simp [B]) (Or.inl ⟨0,by simp [A]⟩) (Or.inr ⟨0,by simp [B]⟩)
    (Or.inl ⟨0,by simp [A]⟩) (Or.inr ⟨0,by simp [B]⟩) hsub hp hl
  simpa only [A, B, card_product, card_singleton, Nat.card_Icc, Nat.add_sub_cancel,
    one_mul, mul_one] using he

/-- Consecutive arm lengths must both lack partners at any winning opening.
For k = 1 length zero is excluded by definition. -/
theorem Wins.gap {k : ℕ} (h : Wins n k) :
    (∀ b, ¬ ArmPair n k b) ∧ (∀ b, ¬ ArmPair n (k - 1) b) := by
  refine ⟨fun _ p => p.covers.1.not_wins h, fun _ p => ?_⟩
  have he := p.covers.2.1
  rw [Nat.sub_add_cancel h.1] at he
  exact he.not_wins h

/-- A sufficient condition only. A parallel reply can fill a gap in this family. -/
theorem lose_of_partners {m : ℕ} (hm : 0 < m)
    (h : ∀ k, 0 < k → k < 2 * m →
      ∃ b, ArmPair (2 * m + 1) k b ∨ ArmPair (2 * m + 1) (k - 1) b) :
    Lose (rect (2 * m + 1) (2 * m + 1)) := by
  apply (lose_square_iff hm).mpr
  intro A hA hs hl
  obtain ⟨p,q⟩ := (wins_of_move hA hl).gap
  obtain ⟨b,hb⟩ := h _ hA.2.1.card_pos hs
  exact hb.elim (p b) (q b)

/-- Conditional reduction only. Neither premise is assumed elsewhere. -/
theorem lose_rect9_of_two (h₁ : Lose (rect 9 9 \ holes 1 3))
    (h₂ : Lose (rect 9 9 \ holes 5 7)) : Lose (rect 9 9) := by
  obtain ⟨h1,h2,h3,h4⟩ :=
    (show ArmPair 9 1 3 from ⟨by decide,by decide,by decide,by decide,h₁⟩).covers
  obtain ⟨h5,h6,h7,_⟩ :=
    (show ArmPair 9 5 7 from ⟨by decide,by decide,by decide,by decide,h₂⟩).covers
  apply (lose_odd_iff_covered (m := 4) (by decide)).mpr
  intro k hk hlt
  interval_cases k <;> assumption

end NimSquare
