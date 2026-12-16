import NimSquare.Basic

/-!
# What the attacker can force against winning replies

A handover is a position just before the attacker plays. At a losing
handover every attack admits a reply to a losing position. The attacker
may choose the next move after seeing which such reply was used.
-/

open Finset

namespace NimSquare

inductive Forces (goal : Board → Prop) : Board → Prop
  | hit {S} (h : goal S) : Forces goal S
  | play {S A} (move : IsMove S A)
      (next : ∀ B, IsMove (S \ A) B → Lose ((S \ A) \ B) → Forces goal ((S \ A) \ B)) :
      Forces goal S

/-- A family of handovers closed under some reply to every attack. -/
def ClosedReplies (R : Board → Prop) : Prop :=
  ∀ S, R S → ∀ A, IsMove S A → ∃ B, IsMove (S \ A) B ∧ R ((S \ A) \ B)

variable {R goal : Board → Prop} {S F : Board}

theorem ClosedReplies.lose (h : ClosedReplies R) (hs : R S) : Lose S := by
  induction hn : S.card using Nat.strong_induction_on generalizing S with
  | _ n ih =>
    rw [lose_iff]
    intro A ha
    obtain ⟨B,hb,ht⟩ := h S hs A ha
    exact not_lose_of_move hb (ih _ (hn ▸ hb.card_lt.trans ha.card_lt) ht rfl)

theorem Forces.meets (h : Forces goal S) (hc : ClosedReplies R) (hs : R S) :
    ∃ T ⊆ S, R T ∧ goal T := by
  induction h with
  | hit ht => exact ⟨_, subset_rfl, hs, ht⟩
  | play ha _ ih =>
    obtain ⟨B,hb,ht⟩ := hc _ hs _ ha
    obtain ⟨T, hsub, hr, hg⟩ := ih B hb (hc.lose ht) ht
    exact ⟨T, hsub.trans (sdiff_subset.trans sdiff_subset), hr, hg⟩

/-- Conversely, avoiding the goal wherever possible is itself sustainable. -/
theorem forces_iff (hs : Lose S) : Forces goal S ↔
    ∀ R, ClosedReplies R → R S → ∃ T ⊆ S, R T ∧ goal T := by
  refine ⟨fun h _ => h.meets, ?_⟩
  intro h
  by_contra hn
  let safe := fun T => Lose T ∧ ¬ Forces goal T
  have hc : ClosedReplies safe := by
    intro T ht A ha
    by_contra! hbad
    apply ht.2
    refine .play ha ?_
    intro B hb hl
    by_contra hno
    exact hbad B hb ⟨hl, hno⟩
  obtain ⟨T, _, ht, hg⟩ := h safe hc ⟨hs, hn⟩
  exact ht.2 (.hit hg)

/-- The defender wins on the enlarged board and stays inside whenever
the attack leaves any inner cells. Once the attacker touches the frame,
the defender may switch to any winning continuation. -/
def KeepsFrame (F : Board) (R : Board → Prop) : Prop :=
  ∀ S, R S → Disjoint S F ∧ Lose (S ∪ F) ∧
    ∀ A, IsMove S A → (S \ A).Nonempty →
      ∃ B, IsMove (S \ A) B ∧ R ((S \ A) \ B)

/-- If the bare frame loses, a winning defender cannot let the attacker
clear the last inner cells. This recovers an inner winning strategy even
when the defender was free to ignore the inner game's outcome. -/
theorem KeepsFrame.closed (h : KeepsFrame F R) (hf : Lose F) : ClosedReplies R := by
  intro T ht A ha
  obtain ⟨hd,hl,hr⟩ := h T ht
  apply hr A ha
  by_contra hne
  have he : T = A := Subset.antisymm (sdiff_eq_empty_iff_subset.mp
    (not_nonempty_iff_eq_empty.mp hne)) ha.1
  subst A
  have hm : IsMove (T ∪ F) T := ⟨subset_union_left, ha.2⟩
  apply (lose_iff _).mp hl T hm
  simpa [union_sdiff_left, sdiff_eq_self_of_disjoint hd.symm] using hf

theorem Forces.breaks_frame (h : Forces goal S) (hf : Lose F)
    (bad : ∀ T ⊆ S, goal T → ¬ Lose (T ∪ F)) :
    ¬ ∃ R, KeepsFrame F R ∧ R S := by
  rintro ⟨R, hr, hs⟩
  obtain ⟨T, hsub, ht, hg⟩ := h.meets (hr.closed hf) hs
  exact bad T hsub hg (hr T ht).2.1

/-- Exact criterion when both the interior and the bare frame lose.
The obstruction may be a family of shapes, even when no single member
of the family is forced on its own. -/
theorem keepsFrame_iff (hs : Lose S) (hf : Lose F) (hd : Disjoint S F) :
    (∃ R, KeepsFrame F R ∧ R S) ↔ ¬ Forces (fun T => ¬ Lose (T ∪ F)) S := by
  refine ⟨fun h bad => bad.breaks_frame hf (fun _ _ hT => hT) h, ?_⟩
  intro hn
  rw [forces_iff hs] at hn
  push Not at hn
  obtain ⟨R, hc, hr, good⟩ := hn
  refine ⟨fun T => T ⊆ S ∧ R T, ?_, subset_rfl, hr⟩
  rintro T ⟨ht, hrt⟩
  refine ⟨Disjoint.mono_left ht hd, good T ht hrt, ?_⟩
  intro A ha _
  obtain ⟨B,hb,hu⟩ := hc T hrt A ha
  exact ⟨B, hb, sdiff_subset.trans (sdiff_subset.trans ht), hu⟩

end NimSquare
