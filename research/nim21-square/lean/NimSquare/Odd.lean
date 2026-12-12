import NimSquare.Basic

/-!
# Odd squares: what is settled for every size

* Transposing a board, or relabelling it by any line-preserving involution,
  does not change who wins.
* An odd square with one full row and one full column removed is a
  second-player win, by a pairing.
* Hence an even-by-odd rectangle is a first-player win, and on an odd square
  every opening that takes at least `n - 1` cells of a line loses.
* So the full odd square loses for the player to move exactly when every
  opening of at most `n - 2` cells can be answered: the conjecture reduces
  to those openings.
-/

open Finset Function

namespace NimSquare

/-! ## Relabelling -/

/-- An involution that maps lines to lines does not change the outcome. -/
theorem lose_image_iff (f : Cell → Cell) (hf : Involutive f)
    (hline : ∀ A, InLine A → InLine (A.image f)) (S : Board) :
    Lose (S.image f) ↔ Lose S := by
  induction h : S.card using Nat.strong_induction_on generalizing S with
  | _ n ih =>
  have himg (T : Board) : (T.image f).image f = T := by
    rw [image_image, hf.comp_self, image_id]
  have hsd (T A : Board) : T.image f \ A.image f = (T \ A).image f :=
    (image_sdiff T A hf.injective).symm
  have hmv {T A : Board} (hA : IsMove T A) : IsMove (T.image f) (A.image f) :=
    ⟨image_subset_image hA.1, hA.2.1.image f, hline A hA.2.2⟩
  rw [lose_iff, lose_iff]
  constructor
  · intro H A hA hlose
    refine H _ (hmv hA) ?_
    rw [hsd, ih _ (h ▸ hA.card_lt) _ rfl]
    exact hlose
  · intro H A' hA' hlose
    have hA : IsMove S (A'.image f) := by
      have := hmv hA'
      rwa [himg] at this
    refine H _ hA ?_
    rw [← ih _ (h ▸ hA.card_lt) _ rfl, ← hsd, himg]
    exact hlose

theorem inLine_swap {A : Board} (h : InLine A) : InLine (A.image Prod.swap) := by
  rcases h with ⟨r, hr⟩ | ⟨c, hc⟩
  · refine Or.inr ⟨r, ?_⟩
    simp only [mem_image, forall_exists_index, and_imp]
    rintro _ y hy rfl; exact hr y hy
  · refine Or.inl ⟨c, ?_⟩
    simp only [mem_image, forall_exists_index, and_imp]
    rintro _ y hy rfl; exact hc y hy

/-- Transposing a board does not change the outcome. -/
theorem lose_transpose (S : Board) : Lose (S.image Prod.swap) ↔ Lose S :=
  lose_image_iff _ Prod.swap_swap (fun _ => inLine_swap) S

/-! ## Odd squares minus a cross -/

/-- Swap `a` and `b`. -/
def sw (a b i : ℕ) : ℕ := if i = a then b else if i = b then a else i

/-- The reflection of `0, …, 2m`, conjugated so that its fixed point is `r`. -/
def crossRefl (m r i : ℕ) : ℕ := sw r m (refl (2 * m + 1) (sw r m i))

theorem crossRefl_involutive (m r : ℕ) : Involutive (crossRefl m r) := by
  have hs : Involutive (sw r m) := by intro i; unfold sw; split_ifs <;> omega
  intro i; simp only [crossRefl, hs _, refl_involutive _ _]

theorem crossRefl_spec {m r i : ℕ} (hr : r < 2 * m + 1) (hi : i < 2 * m + 1) (hir : i ≠ r) :
    crossRefl m r i < 2 * m + 1 ∧ crossRefl m r i ≠ r ∧ crossRefl m r i ≠ i := by
  unfold crossRefl sw refl; split_ifs <;> omega

/-- The odd square of side `2m+1` without row `r` and column `c`. -/
def cross (m r c : ℕ) : Board :=
  (rect (2 * m + 1) (2 * m + 1)).filter (fun x => x.1 ≠ r ∧ x.2 ≠ c)

/-- **An odd square minus one row and one column is a second-player win.** -/
theorem lose_cross {m r c : ℕ} (hr : r < 2 * m + 1) (hc : c < 2 * m + 1) :
    Lose (cross m r c) := by
  refine lose_of_prod_pairing (crossRefl m r) (crossRefl m c) (crossRefl_involutive _ _)
    (crossRefl_involutive _ _) _ ?_ ?_
  all_goals
    rintro ⟨i, j⟩ hx
    simp only [cross, rect, mem_filter, mem_product, mem_range] at hx ⊢
    obtain ⟨⟨hi, hj⟩, hir, hjc⟩ := hx
    have h1 := crossRefl_spec hr hi hir
    have h2 := crossRefl_spec hc hj hjc
  · exact ⟨⟨h1.1, h2.1⟩, h1.2.1, h2.2.1⟩
  · exact ⟨h1.2.2, h2.2.2⟩

/-! ## Rectangles of mixed parity -/

/-- **A full even-by-odd rectangle is a first-player win**: take the middle
column, leaving a board paired by the half-turn. -/
theorem not_lose_rect_even_odd {a : ℕ} (ha : 0 < a) (b : ℕ) :
    ¬ Lose (rect (2 * a) (2 * b + 1)) := by
  set A : Board := range (2 * a) ×ˢ {b}
  have hA : IsMove (rect (2 * a) (2 * b + 1)) A := by
    refine ⟨?_, ⟨(0, b), by simp [A]; omega⟩, Or.inr ⟨b, by simp [A]⟩⟩
    intro x; simp only [A, rect, mem_product, mem_range, mem_singleton]; omega
  refine not_lose_of_move hA ?_
  refine lose_of_prod_pairing (refl (2 * a)) (crossRefl b b) (refl_involutive _)
    (crossRefl_involutive _ _) _ ?_ ?_
  all_goals
    rintro ⟨i, j⟩ hx
    simp only [A, rect, mem_sdiff, mem_product, mem_range, mem_singleton] at hx ⊢
    have hjb : j ≠ b := fun h => hx.2 ⟨hx.1.1, h⟩
    have h2 := crossRefl_spec (show b < 2 * b + 1 by omega) hx.1.2 hjb
  · exact ⟨⟨refl_lt hx.1.1, h2.1⟩, fun h => h2.2.1 h.2⟩
  · exact ⟨refl_ne_of_even hx.1.1, h2.2.2⟩

/-! ## Long openings on odd squares -/

/-- On an odd square of side at least three, removing at least `n - 1` cells of
one row loses: clear what is left of the column of the surviving cell (or
any column), leaving an odd square minus a cross. -/
theorem not_lose_square_row {m : ℕ} (hm : 0 < m) {A : Board} {r : ℕ}
    (hA : IsMove (rect (2 * m + 1) (2 * m + 1)) A) (hrow : ∀ x ∈ A, x.1 = r)
    (hcard : 2 * m ≤ A.card) : ¬ Lose (rect (2 * m + 1) (2 * m + 1) \ A) := by
  set n := 2 * m + 1
  set Q := rect n n
  obtain ⟨y, hy⟩ := hA.2.1
  have hr : r < n := by
    have := hA.1 hy; simp only [Q, rect, mem_product, mem_range] at this; exact hrow y hy ▸ this.1
  set R : Board := (range n).image (fun j => (r, j))
  have hAR : A ⊆ R := by
    intro x hx
    have hxQ := hA.1 hx
    simp only [Q, rect, mem_product, mem_range] at hxQ
    simp only [R, mem_image, mem_range]
    exact ⟨x.2, hxQ.2, by rw [← hrow x hx]⟩
  have hRcard : R.card = n := by
    rw [card_image_of_injective _ (fun a b h => by simpa using h), card_range]
  have hRA : (R \ A).card ≤ 1 := by
    rw [card_sdiff_of_subset hAR, hRcard]; omega
  -- The column of the survivor, if any.
  obtain ⟨c, hc, hcol⟩ : ∃ c, c < n ∧ ∀ x ∈ R \ A, x.2 = c := by
    by_cases hne : (R \ A).Nonempty
    · obtain ⟨z, hz⟩ := hne
      refine ⟨z.2, ?_, fun x hx => by rw [card_le_one.1 hRA x hx z hz]⟩
      have := (mem_sdiff.1 hz).1
      simp only [R, mem_image, mem_range] at this
      obtain ⟨j, hj, rfl⟩ := this; exact hj
    · exact ⟨0, by omega, fun x hx => absurd ⟨x, hx⟩ hne⟩
  set B : Board := (Q \ A).filter (fun x => x.2 = c)
  set r' := if r = 0 then 1 else 0
  have hr' : r' < n ∧ r' ≠ r := by simp only [r']; split_ifs <;> omega
  have hB : IsMove (Q \ A) B := by
    refine ⟨filter_subset _ _, ⟨(r', c), ?_⟩, Or.inr ⟨c, fun x hx => (mem_filter.1 hx).2⟩⟩
    simp only [B, Q, rect, mem_filter, mem_sdiff, mem_product, mem_range, and_true]
    exact ⟨⟨hr'.1, hc⟩, fun h => hr'.2 (hrow _ h)⟩
  refine not_lose_of_move hB ?_
  have hcross : (Q \ A) \ B = cross m r c := by
    ext ⟨i, j⟩
    simp only [B, Q, cross, rect, mem_sdiff, mem_filter, mem_product, mem_range]
    constructor
    · rintro ⟨⟨hij, hnA⟩, hnB⟩
      have hjc : j ≠ c := fun h => hnB ⟨⟨hij, hnA⟩, h⟩
      refine ⟨hij, fun hir => hjc ?_, hjc⟩
      subst hir
      exact hcol (i, j) (mem_sdiff.2 ⟨mem_image.2 ⟨j, mem_range.2 hij.2, rfl⟩, hnA⟩)
    · rintro ⟨hij, hir, hjc⟩
      exact ⟨⟨hij, fun h => hir (hrow _ h)⟩, fun h => hjc h.2⟩
  rw [hcross]
  exact lose_cross hr hc

theorem rect_transpose (n : ℕ) : (rect n n).image Prod.swap = rect n n := by
  ext ⟨i, j⟩; simp only [rect, mem_image, mem_product, mem_range, Prod.exists, Prod.swap_prod_mk,
    Prod.mk.injEq]
  constructor
  · rintro ⟨a, b, ⟨ha, hb⟩, rfl, rfl⟩; exact ⟨hb, ha⟩
  · rintro ⟨hi, hj⟩; exact ⟨j, i, ⟨hj, hi⟩, rfl, rfl⟩

/-- On an odd square of side at least three, every opening that removes at
least `n - 1` cells, in a row or in a column, loses. -/
theorem not_lose_square_long {m : ℕ} (hm : 0 < m) {A : Board}
    (hA : IsMove (rect (2 * m + 1) (2 * m + 1)) A) (hcard : 2 * m ≤ A.card) :
    ¬ Lose (rect (2 * m + 1) (2 * m + 1) \ A) := by
  rcases hA.2.2 with ⟨r, hr⟩ | ⟨c, hc⟩
  · exact not_lose_square_row hm hA hr hcard
  · -- Transpose: the column becomes a row.
    have hinj : Set.InjOn Prod.swap (A : Set Cell) := Prod.swap_injective.injOn
    have hA' : IsMove (rect (2 * m + 1) (2 * m + 1)) (A.image Prod.swap) :=
      ⟨by rw [← rect_transpose]; exact image_subset_image hA.1, hA.2.1.image _,
        inLine_swap hA.2.2⟩
    have hrow : ∀ x ∈ A.image Prod.swap, x.1 = c := by
      simp only [mem_image, forall_exists_index, and_imp]; rintro _ y hy rfl; exact hc y hy
    have h := not_lose_square_row hm hA' hrow (by rw [card_image_of_injOn hinj]; exact hcard)
    rwa [← rect_transpose, ← image_sdiff _ _ Prod.swap_injective, lose_transpose] at h

/-- **Reduction.** An odd square of side at least three is a second-player
win exactly when every opening of at most `n - 2` cells can be answered. -/
theorem lose_square_iff {m : ℕ} (hm : 0 < m) :
    Lose (rect (2 * m + 1) (2 * m + 1)) ↔
      ∀ A, IsMove (rect (2 * m + 1) (2 * m + 1)) A → A.card < 2 * m →
        ¬ Lose (rect (2 * m + 1) (2 * m + 1) \ A) := by
  rw [lose_iff]
  constructor
  · exact fun H A hA _ => H A hA
  · intro H A hA
    by_cases h : A.card < 2 * m
    · exact H A hA h
    · exact not_lose_square_long hm hA (by omega)

end NimSquare
