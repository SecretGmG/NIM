import NimSquare.Odd

/-!
# A verified decision procedure for small boards, and the 3×3 square

`loseB` searches the game tree directly. It is proved to agree with `Lose`,
so a kernel evaluation of `loseB` is a proof.
-/

open Finset Function

namespace NimSquare

/-- Decidable form of `InLine`. -/
def lineB (A : Board) : Bool :=
  decide (∀ x ∈ A, ∀ y ∈ A, x.1 = y.1) || decide (∀ x ∈ A, ∀ y ∈ A, x.2 = y.2)

theorem lineB_iff {A : Board} (hA : A.Nonempty) : lineB A = true ↔ InLine A := by
  obtain ⟨z, hz⟩ := hA
  simp only [lineB, Bool.or_eq_true, decide_eq_true_eq, InLine]
  constructor
  · rintro (h | h)
    · exact Or.inl ⟨z.1, fun x hx => h x hx z hz⟩
    · exact Or.inr ⟨z.2, fun x hx => h x hx z hz⟩
  · rintro (⟨r, h⟩ | ⟨c, h⟩)
    · exact Or.inl fun x hx y hy => (h x hx).trans (h y hy).symm
    · exact Or.inr fun x hx y hy => (h x hx).trans (h y hy).symm

/-- Search with a bound on the depth. -/
def loseB : ℕ → Board → Bool
  | 0, S => decide (S = ∅)
  | k + 1, S => decide (∀ A ∈ S.powerset, A.Nonempty → lineB A = true → loseB k (S \ A) = false)

theorem loseB_iff : ∀ (k : ℕ) (S : Board), S.card ≤ k → (loseB k S = true ↔ Lose S)
  | 0, S, h => by
    have : S = ∅ := card_eq_zero.1 (Nat.le_zero.1 h)
    subst this; simp [loseB, lose_empty]
  | k + 1, S, h => by
    simp only [loseB, decide_eq_true_eq, mem_powerset]
    rw [lose_iff]
    constructor
    · intro H A hA
      have hk : (S \ A).card ≤ k := by have := hA.card_lt; omega
      rw [← loseB_iff k _ hk]
      have := H A hA.1 hA.2.1 ((lineB_iff hA.2.1).2 hA.2.2)
      simp [this]
    · intro H A hAS hne hl
      have hA : IsMove S A := ⟨hAS, hne, (lineB_iff hne).1 hl⟩
      have hk : (S \ A).card ≤ k := by have := hA.card_lt; omega
      have := H A hA
      rw [← loseB_iff k _ hk] at this
      simpa using this

/-! ## 3×3 -/

/-- The full 3×3 minus an L of three cells. -/
def L3 : Board := {(0, 1), (0, 2), (1, 2), (2, 0), (2, 1), (2, 2)}

theorem lose_L3 : Lose L3 := (loseB_iff 6 L3 (by decide)).1 (by decide +kernel)

/-- A move checked by the decision procedure. -/
theorem not_lose_of_moveB {S A : Board} (h1 : A ⊆ S) (h2 : A.Nonempty) (h3 : lineB A = true)
    (h4 : loseB (S \ A).card (S \ A) = true) : ¬ Lose S :=
  not_lose_of_move ⟨h1, h2, (lineB_iff h2).1 h3⟩ ((loseB_iff _ _ le_rfl).1 h4)

-- Nine kernel evaluations of the decision procedure.
set_option maxHeartbeats 4000000 in
/-- **The 3×3 square is a second-player win.** The openings of two or three
cells are covered for every odd size by `lose_square_iff`. After a single cell
`(r, c)`, take two cells of the next row, under it and to its right (indices
modulo three); the decision procedure checks the resulting nine boards. -/
theorem lose_rect3 : Lose (rect 3 3) := by
  refine (lose_square_iff (m := 1) one_pos).2 ?_
  intro A hA hcard
  obtain ⟨z, rfl⟩ : ∃ z, A = {z} := card_eq_one.1 (by have := hA.2.1.card_pos; omega)
  have hz : z ∈ rect 3 3 := hA.1 (mem_singleton_self z)
  obtain ⟨r, c⟩ := z
  simp only [rect, mem_product, mem_range] at hz
  obtain ⟨hr, hc⟩ := hz
  refine not_lose_of_moveB (A := {((r + 1) % 3, c), ((r + 1) % 3, (c + 1) % 3)}) ?_ ?_ ?_ ?_
  all_goals interval_cases r <;> interval_cases c <;> decide +kernel

end NimSquare
