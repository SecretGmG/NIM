import NimSquare.Odd

/-!
# Opening sizes on a full square

Any two equal-sized openings are related by transposition and involutions
of the two axes. The proof includes singleton moves, which have both a row
description and a column description.
-/

open Finset Function

namespace NimSquare

/-- The three facts we need about relabelling cells. -/
structure Symmetry (n : ℕ) (f : Cell → Cell) : Prop where
  inj : Injective f
  full : (rect n n).image f = rect n n
  lose : ∀ S, Lose (S.image f) ↔ Lose S

variable {n : ℕ}

theorem Symmetry.comp {f g : Cell → Cell} (hf : Symmetry n f) (hg : Symmetry n g) :
    Symmetry n (f ∘ g) := by
  refine ⟨hf.inj.comp hg.inj, ?_, ?_⟩
  · rw [← image_image, hg.full, hf.full]
  · intro S; rw [← image_image, hf.lose, hg.lose]

theorem symmetry_swap : Symmetry n Prod.swap :=
  ⟨Prod.swap_injective, rect_transpose n, lose_transpose⟩

theorem symmetry_pair {p q : ℕ → ℕ} (hp : Involutive p) (hq : Involutive q)
    (hr : ∀ i < n, p i < n) (hc : ∀ i < n, q i < n) :
    Symmetry n (Prod.map p q) := by
  have h : Involutive (Prod.map p q) := fun x => Prod.ext (hp _) (hq _)
  refine ⟨h.injective, image_eq_of_involutive h ?_, lose_image_iff _ h ?_⟩
  · rintro ⟨r,c⟩ hx
    simp only [rect, mem_product, mem_range, Prod.map] at hx ⊢
    exact ⟨hr _ hx.1, hc _ hx.2⟩
  · rintro A (⟨r, hr'⟩ | ⟨c, hc'⟩)
    · refine Or.inl ⟨p r, ?_⟩
      simp only [mem_image, forall_exists_index, and_imp]
      rintro _ x hx rfl; simp [hr' x hx]
    · refine Or.inr ⟨q c, ?_⟩
      simp only [mem_image, forall_exists_index, and_imp]
      rintro _ x hx rfl; simp [hc' x hx]

/-- Pair the points of the two differences, leaving the intersection fixed. -/
private theorem align {S T : Finset ℕ} (hS : S ⊆ range n) (hT : T ⊆ range n)
    (he : S.card = T.card) :
    ∃ p : ℕ → ℕ, Involutive p ∧ (∀ i < n, p i < n) ∧ ∀ i ∈ S, p i ∈ T := by
  let e := equivOfCardEq (card_sdiff_comm he)
  let p := fun i =>
    if h : i ∈ S \ T then (e ⟨i,h⟩).val
    else if g : i ∈ T \ S then (e.symm ⟨i,g⟩).val else i
  have hl (x : ↥(S \ T)) : p x = e x := by simp only [p, dite_eq_left x.property]
  have hr (y : ↥(T \ S)) : p y = e.symm y := by
    have hy : y.val ∉ S \ T := fun h => (mem_sdiff.mp h).2 (mem_sdiff.mp y.property).1
    simp only [p, dite_eq_right hy, dite_eq_left y.property]
  refine ⟨p, ?_, ?_, ?_⟩
  · intro i
    by_cases h : i ∈ S \ T
    · change p (p (⟨i,h⟩ : ↥(S \ T))) = i
      rw [hl, hr, e.symm_apply_apply]
    by_cases g : i ∈ T \ S
    · change p (p (⟨i,g⟩ : ↥(T \ S))) = i
      rw [hr, hl, e.apply_symm_apply]
    simp only [p, dite_eq_right h, dite_eq_right g]
  · intro i hi
    unfold p
    split
    · exact mem_range.mp (hT (mem_sdiff.mp (e _).property).1)
    split
    · exact mem_range.mp (hS (mem_sdiff.mp (e.symm _).property).1)
    exact hi
  · intro i hi
    by_cases h : i ∈ T
    · simp [p, mem_sdiff, hi, h]
    · rw [show p i = _ from hl ⟨i, mem_sdiff.mpr ⟨hi,h⟩⟩]
      exact (mem_sdiff.mp (e _).property).1

/-- A representative of the opening of size k. -/
def opening (k : ℕ) : Board := {0} ×ˢ range k

theorem opening_move {k : ℕ} (hk : 0 < k) (hkn : k ≤ n) :
    IsMove (rect n n) (opening k) := by
  refine ⟨?_, ⟨(0,0), by simp [opening, hk]⟩, Or.inl ⟨0, by simp [opening]⟩⟩
  rintro ⟨r,c⟩
  simp only [opening, rect, mem_product, mem_range, mem_singleton]
  omega

@[simp] theorem opening_card (k : ℕ) : (opening k).card = k := by simp [opening]

private theorem row_case {A : Board} (h : IsMove (rect n n) A) {r : ℕ}
    (hr : ∀ x ∈ A, x.1 = r) :
    A.card ≤ n ∧ (Lose (rect n n \ A) ↔ Lose (rect n n \ opening A.card)) := by
  let S := A.image Prod.snd
  have hS : S ⊆ range n := by
    intro j hj
    obtain ⟨x, hx, rfl⟩ := mem_image.mp hj
    exact (mem_product.mp (h.1 hx)).2
  have hcard : S.card = A.card := by
    apply card_image_of_injOn
    intro x hx y hy he
    exact Prod.ext ((hr _ hx).trans (hr _ hy).symm) he
  have hn : A.card ≤ n := by simpa only [hcard, card_range] using card_le_card hS
  refine ⟨hn, ?_⟩
  obtain ⟨p, hp, hpn, hmap⟩ :=
    align hS (range_mono hn) (hcard.trans (card_range A.card).symm)
  have hrn : r < n := by
    obtain ⟨x,hx⟩ := h.2.1
    rw [← hr _ hx]
    exact mem_range.mp (mem_product.mp (h.1 hx)).1
  have hs : Symmetry n (Prod.map (sw r 0) p) :=
    symmetry_pair (by intro i; unfold sw; split_ifs <;> omega) hp
      (by intro i hi; unfold sw; split_ifs <;> omega) hpn
  have him : A.image (Prod.map (sw r 0) p) = opening A.card := by
    apply eq_of_subset_of_card_le
    · intro y hy
      obtain ⟨x,hx,rfl⟩ := mem_image.mp hy
      exact mem_product.mpr ⟨mem_singleton.mpr (by simp [Prod.map, hr x hx, sw]),
        hmap _ (mem_image_of_mem Prod.snd hx)⟩
    · rw [opening_card, card_image_of_injective _ hs.inj]
  rw [← hs.lose (rect n n \ A), image_sdiff _ _ hs.inj, hs.full, him]

theorem opening_equiv {A : Board} (h : IsMove (rect n n) A) :
    A.card ≤ n ∧ (Lose (rect n n \ A) ↔ Lose (rect n n \ opening A.card)) := by
  rcases h.2.2 with ⟨r,hr⟩ | ⟨c,hc⟩
  · exact row_case h hr
  · have ht : IsMove (rect n n) (A.image Prod.swap) :=
      ⟨by rw [← rect_transpose n]; exact image_subset_image h.1,
        h.2.1.image _, inLine_swap h.2.2⟩
    have hrow : ∀ x ∈ A.image Prod.swap, x.1 = c := by
      intro x hx
      obtain ⟨y, hy, rfl⟩ := mem_image.mp hx
      exact hc _ hy
    have he := row_case ht hrow
    rw [card_image_of_injective _ Prod.swap_injective, ← rect_transpose n,
      ← image_sdiff _ _ Prod.swap_injective, lose_transpose, rect_transpose] at he
    exact he

end NimSquare
