import NimSquare.Force
import NimSquare.Five

/-!
# A forced five-cell handover

A layer lists labelled boards, attacks and evidence about every reply.
Each reply either reaches the next layer or admits a refutation from
the previously checked strategy book. Even singleton moves are checked
in both orientations. The end boards are explicit renamings of one shape.
-/

open Finset

namespace NimSquare.Five

/-- Rows 3, 1, 2, 4 in low-bit-first notation. -/
def endShape : Board → Prop := fun S => ∃ t p q, S = cells (rename 0x20823 t p q)

theorem endShape.card {S} (h : endShape S) : S.card = 5 := by
  obtain ⟨t,p,q,rfl⟩ := h
  rw [(rename_spec ..).2]
  decide +kernel

private def terminal (v : ℕ) :=
  rename 0x20823 (v >>> 14) ((v >>> 7) &&& 127) (v &&& 127)

private def replies (next : List ℕ) (b : ℕ) : ℕ → ℕ → Bool
  | 0, w => w == 1
  | k+1, w =>
    let a := mask k
    if a &&& b == a then
      let x := b ^^^ a
      (next.contains x || replyOK book 200 x w) && replies next b k (w >>> 32)
    else replies next b k w

private theorem covered {next : List ℕ} {b k w : ℕ} (h : replies next b k w = true)
    (i : ℕ) (hi : i < k) (hs : mask i &&& b = mask i)
    (hl : Lose (cells (b ^^^ mask i))) : b ^^^ mask i ∈ next := by
  induction k generalizing w with
  | zero => omega
  | succ k ih =>
    rw [replies] at h
    by_cases he : i = k
    · subst k
      simp only [hs, beq_self_eq_true, ite_true, Bool.and_eq_true, Bool.or_eq_true,
        List.contains_iff_mem] at h
      rcases h.1 with hm | hr
      · exact hm
      · exact False.elim (reply_sound hr
          (fun j hj _ => batch_sound strategy (by decide +kernel) j hj) hl)
    · dsimp only at h
      split at h
      · rw [Bool.and_eq_true] at h
        exact ih h.2 (by omega)
      · exact ih h (by omega)

private abbrev Layer := List (ℕ × ℕ × ℕ)

private def valid (l : Layer) (next : List ℕ) : Bool :=
  l.all fun (b,i,w) => decide (i < 310) && (mask i &&& b == mask i) &&
    replies next (b ^^^ mask i) 310 w

private theorem step {l : Layer} {next : List ℕ} (h : valid l next = true)
    (ih : ∀ y ∈ next, Forces endShape (cells y)) :
    ∀ b ∈ l.map Prod.fst, Forces endShape (cells b) := by
  intro b hb
  obtain ⟨⟨x,i,w⟩, hm, rfl⟩ := List.mem_map.mp hb
  have hw := List.all_eq_true.mp h _ hm
  simp only [Bool.and_eq_true, decide_eq_true_eq, beq_iff_eq] at hw
  obtain ⟨hlt,hne,hline⟩ := masks_legal i (mem_range.mpr hw.1.1)
  have ha : IsMove (cells x) (cells (mask i)) :=
    ⟨(subset_bits hlt).mp hw.1.2, hne, (lineB_iff hne).mp hline⟩
  apply Forces.play ha
  rw [delete_eq ha.1]
  intro B hB hl
  obtain ⟨j,hj,rfl,hs⟩ := attack_index hB
  rw [delete_eq hB.1] at hl ⊢
  exact ih _ (covered hw.2 j hj hs hl)

set_option maxRecDepth 4000 in
set_option maxHeartbeats 4000000 in
-- Check four layers of labelled replies in the kernel.
/-- Every winning defence on 5×5 must allow a play reaching this shape. -/
theorem forces_endShape : Forces endShape (rect 5 5) := by
  have h4 : ∀ y ∈ ends.map terminal, Forces endShape (cells y) := by
    intro y hy
    obtain ⟨v,_,rfl⟩ := List.mem_map.mp hy
    exact .hit ⟨_,_,_,rfl⟩
  have h3 := step (l := layer3) (by decide +kernel) h4
  have h2 := step (l := layer2) (by decide +kernel) h3
  have h1 := step (l := layer1) (by decide +kernel) h2
  have h0 := step (l := layer0) (by decide +kernel) h1
  rw [show rect 5 5 = cells 0x1ffffff by decide +kernel]
  exact h0 _ (by decide +kernel)

theorem must_reach_five {R : Board → Prop} (hc : ClosedReplies R) (hs : R (rect 5 5)) :
    ∃ T ⊆ rect 5 5, R T ∧ T.card = 5 := by
  obtain ⟨T, ht, hr, hg⟩ := forces_endShape.meets hc hs
  exact ⟨T, ht, hr, hg.card⟩

end NimSquare.Five
