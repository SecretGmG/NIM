import Mathlib

/-!
# Nim21: the game

A board is a finite set of cells `(row, column)`. A move removes a nonempty
set of cells lying in one row or one column. Under normal play the player
who cannot move loses. `Lose S` says that the player to move from `S` loses.
-/

open Finset Function

namespace NimSquare

/-- A cell: `(row, column)`. -/
abbrev Cell := ℕ × ℕ

/-- A board: the set of live cells. -/
abbrev Board := Finset Cell

/-- All cells of `A` lie in one row or all lie in one column. -/
def InLine (A : Board) : Prop :=
  (∃ r, ∀ x ∈ A, x.1 = r) ∨ (∃ c, ∀ x ∈ A, x.2 = c)

/-- Removing `A` is a legal move from `S`. -/
def IsMove (S A : Board) : Prop :=
  A ⊆ S ∧ A.Nonempty ∧ InLine A

theorem IsMove.card_lt {S A : Board} (h : IsMove S A) : (S \ A).card < S.card :=
  card_lt_card (sdiff_ssubset h.1 h.2.1)

/-- The player to move loses: every move leads to a position the next
player does not lose. -/
def Lose (S : Board) : Prop :=
  ∀ A, (h : IsMove S A) → ¬ Lose (S \ A)
termination_by S.card
decreasing_by exact h.card_lt

theorem lose_iff (S : Board) : Lose S ↔ ∀ A, IsMove S A → ¬ Lose (S \ A) := by
  rw [Lose]

/-- A move to a losing position wins. -/
theorem not_lose_of_move {S A : Board} (h : IsMove S A) (hA : Lose (S \ A)) : ¬ Lose S :=
  fun hS => (lose_iff S).1 hS A h hA

theorem lose_empty : Lose ∅ := by
  rw [lose_iff]
  rintro A ⟨hA, ⟨x, hx⟩, -⟩
  simpa using hA hx

/-! ## Pairing strategies -/

theorem image_eq_of_involutive {σ : Cell → Cell} (hσ : Involutive σ) {S : Board}
    (h : ∀ x ∈ S, σ x ∈ S) : S.image σ = S := by
  ext x
  simp only [mem_image]
  exact ⟨fun ⟨y, hy, hyx⟩ => hyx ▸ h y hy, fun hx => ⟨σ x, h x hx, hσ x⟩⟩

/-- **Pairing principle.** Let `σ` be an involution preserving `S` such that the
image of every move is a move disjoint from it. Then the second player wins
by answering every move `A` with `σ '' A`. -/
theorem lose_of_pairing (σ : Cell → Cell) (hσ : Involutive σ) (S : Board)
    (hinv : S.image σ = S)
    (hmove : ∀ A, IsMove S A → InLine (A.image σ) ∧ Disjoint A (A.image σ)) :
    Lose S := by
  -- Induct over all σ-invariant subsets of `S`.
  suffices ∀ n, ∀ T ⊆ S, T.card = n → T.image σ = T → Lose T from
    this _ S subset_rfl rfl hinv
  intro n
  induction n using Nat.strong_induction_on with
  | _ n ih =>
  intro T hTS hn hT
  rw [lose_iff]
  intro A hA hlose
  have hAS : IsMove S A := ⟨hA.1.trans hTS, hA.2.1, hA.2.2⟩
  obtain ⟨hline, hdisj⟩ := hmove A hAS
  set B := A.image σ with hBdef
  have hBT : B ⊆ T := by
    rw [← hT]; exact image_subset_image hA.1
  have hB : IsMove (T \ A) B :=
    ⟨subset_sdiff.2 ⟨hBT, hdisj.symm⟩, hA.2.1.image σ, hline⟩
  have hBB : B.image σ = A := by
    rw [hBdef, image_image, hσ.comp_self, image_id]
  have hI : ((T \ A) \ B).image σ = (T \ A) \ B := by
    rw [image_sdiff_of_injOn hσ.injective.injOn, image_sdiff_of_injOn hσ.injective.injOn,
      hT, hBB, ← hBdef, sdiff_sdiff_comm]
    · exact hA.1
    · exact hB.1
  have hcard : ((T \ A) \ B).card < n :=
    hn ▸ (hB.card_lt.trans hA.card_lt)
  exact (lose_iff _).1 hlose B hB
    (ih _ hcard _ ((sdiff_subset.trans sdiff_subset).trans hTS) rfl hI)

/-- Pairing by an involution of the rows and an involution of the columns,
neither of which fixes a row or column of `S`. -/
theorem lose_of_prod_pairing (ρ γ : ℕ → ℕ) (hρ : Involutive ρ) (hγ : Involutive γ)
    (S : Board) (hmaps : ∀ x ∈ S, (ρ x.1, γ x.2) ∈ S)
    (hfix : ∀ x ∈ S, ρ x.1 ≠ x.1 ∧ γ x.2 ≠ x.2) : Lose S := by
  have hσ : Involutive (Prod.map ρ γ) := fun x => Prod.ext (hρ x.1) (hγ x.2)
  refine lose_of_pairing (Prod.map ρ γ) hσ S (image_eq_of_involutive hσ hmaps) ?_
  rintro A ⟨hAS, -, hline⟩
  rcases hline with ⟨r, hr⟩ | ⟨c, hc⟩
  · refine ⟨Or.inl ⟨ρ r, ?_⟩, ?_⟩
    · simp only [mem_image, Prod.map, forall_exists_index, and_imp]
      rintro _ y hy rfl; simp [hr y hy]
    · rw [disjoint_left]
      rintro x hx hx'
      obtain ⟨y, hy, rfl⟩ := mem_image.1 hx'
      have h1 := hr _ hx
      have h2 := hr _ hy
      exact (hfix y (hAS hy)).1 (by simp [Prod.map] at h1; rw [h2] at h1 ⊢; exact h1)
  · refine ⟨Or.inr ⟨γ c, ?_⟩, ?_⟩
    · simp only [mem_image, Prod.map, forall_exists_index, and_imp]
      rintro _ y hy rfl; simp [hc y hy]
    · rw [disjoint_left]
      rintro x hx hx'
      obtain ⟨y, hy, rfl⟩ := mem_image.1 hx'
      have h1 := hc _ hx
      have h2 := hc _ hy
      exact (hfix y (hAS hy)).2 (by simp [Prod.map] at h1; rw [h2] at h1 ⊢; exact h1)

/-! ## Rectangles -/

/-- The full `m × n` board. -/
def rect (m n : ℕ) : Board := range m ×ˢ range n

/-- Reflection of `0, …, m-1`, the identity elsewhere. -/
def refl (m i : ℕ) : ℕ := if i < m then m - 1 - i else i

theorem refl_involutive (m : ℕ) : Involutive (refl m) := by
  intro i; unfold refl; split_ifs <;> omega

theorem refl_lt {m i : ℕ} (h : i < m) : refl m i < m := by
  unfold refl; split_ifs; omega

theorem refl_ne_of_even {a i : ℕ} (h : i < 2 * a) : refl (2 * a) i ≠ i := by
  unfold refl; split_ifs; omega

/-- **Every full even-by-even rectangle is a second-player win.** -/
theorem lose_rect_even (a b : ℕ) : Lose (rect (2 * a) (2 * b)) := by
  refine lose_of_prod_pairing (refl (2 * a)) (refl (2 * b)) (refl_involutive _)
    (refl_involutive _) _ ?_ ?_
  all_goals
    rintro ⟨r, c⟩ hx
    simp only [rect, mem_product, mem_range] at hx ⊢
    first
      | exact ⟨refl_lt hx.1, refl_lt hx.2⟩
      | exact ⟨refl_ne_of_even hx.1, refl_ne_of_even hx.2⟩

end NimSquare
