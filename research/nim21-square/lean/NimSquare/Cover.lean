import NimSquare.Relabel

/-!
# Answering openings with two-line positions

A proper reply leaves holes that cannot all fit on one line. If some size
lacks a proper winning reply, the largest such size wins on the full square.
With the crossing missing, a single perpendicular pattern can account for
four sizes. Every two-line pattern accounts for at most four.
-/

open Finset

namespace NimSquare

variable {n k j : ℕ} {A B H : Board}

/-- Removing k cells of a line wins from the full square. -/
def Wins (n k : ℕ) : Prop := 0 < k ∧ k ≤ n ∧ Lose (rect n n \ opening k)

theorem wins_of_move (h : IsMove (rect n n) A) (hl : Lose (rect n n \ A)) :
    Wins n A.card := ⟨h.2.1.card_pos, (opening_equiv h).1, (opening_equiv h).2.mp hl⟩

private theorem no_larger_win (hk : Wins n k) (hj : Wins n j) (hlt : k < j) : False := by
  have hsub : opening k ⊆ opening j := product_subset_product (by exact subset_rfl)
    (range_mono hlt.le)
  have hm : IsMove (rect n n \ opening k) (opening j \ opening k) := by
    refine ⟨sdiff_subset_sdiff (opening_move hj.1 hj.2.1).1 subset_rfl, ?_, ?_⟩
    · rw [← card_pos, card_sdiff_of_subset hsub, opening_card, opening_card]
      omega
    · exact Or.inl ⟨0, fun x hx => mem_singleton.mp (mem_product.mp (mem_sdiff.mp hx).1).1⟩
  apply (lose_iff _).mp hk.2.2 _ hm
  have he : (rect n n \ opening k) \ (opening j \ opening k) = rect n n \ opening j := by
    ext x
    simp only [mem_sdiff]
    have := @hsub x
    tauto
  rw [he]
  exact hj.2.2

/-- At most one opening size wins, on a square of any size. -/
theorem Wins.unique (hk : Wins n k) (hj : Wins n j) : k = j := by
  rcases lt_trichotomy k j with h | h | h
  · exact (no_larger_win hk hj h).elim
  · exact h
  · exact (no_larger_win hj hk h).elim

/-- Partition the holes H into two moves. Neither move can be empty. -/
def Split (H : Board) (k : ℕ) : Prop :=
  ∃ A B : Board, A ∪ B = H ∧ Disjoint A B ∧ A.Nonempty ∧ B.Nonempty ∧
    InLine A ∧ InLine B ∧ A.card = k

/-- The reply must introduce a hole outside the opening line, even if the
opening was a singleton and can be interpreted in two ways. -/
def Covered (n k : ℕ) : Prop :=
  ∃ H ⊆ rect n n, ¬ InLine H ∧ Lose (rect n n \ H) ∧ Split H k

theorem Covered.not_wins (h : Covered n k) : ¬ Wins n k := by
  obtain ⟨H,hsub,_,hl,A,B,rfl,hd,ha,hb,hla,hlb,rfl⟩ := h
  have hA : IsMove (rect n n) A := ⟨subset_union_left.trans hsub,ha,hla⟩
  have hB : IsMove (rect n n \ A) B :=
    ⟨subset_sdiff.mpr ⟨subset_union_right.trans hsub,hd.symm⟩,hb,hlb⟩
  intro hw
  apply (lose_iff _).mp ((opening_equiv hA).2.mpr hw.2.2) _ hB
  rwa [sdiff_sdiff_left]

/-- If there is no proper answer, either k wins immediately or the only
way to answer it is to finish a larger winning opening on the same line. -/
theorem win_above_gap (hk : 0 < k) (hn : k ≤ n) (hgap : ¬ Covered n k) :
    ∃ j ≥ k, Wins n j := by
  let A := opening k
  have hA : IsMove (rect n n) A := opening_move hk hn
  by_cases hw : Lose (rect n n \ A)
  · exact ⟨k, le_rfl, hk, hn, hw⟩
  rw [lose_iff] at hw
  push Not at hw
  obtain ⟨B,hB,hl⟩ := hw
  rw [sdiff_sdiff_left] at hl
  obtain ⟨hs,hd⟩ := subset_sdiff.mp hB.1
  have hsub := union_subset hA.1 hs
  have hline : InLine (A ∪ B) := by
    by_contra h
    exact hgap ⟨_,hsub,h,hl,A,B,rfl,hd.symm,hA.2.1,hB.2.1,hA.2.2,hB.2.2,opening_card k⟩
  refine ⟨_,?_,wins_of_move ⟨hsub,hA.2.1.mono subset_union_left,hline⟩ hl⟩
  rw [card_union_of_disjoint hd.symm, show A.card = k from opening_card k]
  omega

/-- **Largest gap criterion.** A gap anywhere forces a first-player win.
The unique winning size is precisely the largest gap. -/
theorem wins_iff_largest_gap (hk : 0 < k) (hn : k ≤ n) :
    Wins n k ↔ ¬ Covered n k ∧ ∀ j, k < j → j ≤ n → Covered n j := by
  constructor
  · intro hw
    refine ⟨fun hc => hc.not_wins hw, ?_⟩
    intro j hj hjn
    by_contra hgap
    obtain ⟨l,hl,hw'⟩ := win_above_gap (hk.trans hj) hjn hgap
    have := hw.unique hw'
    omega
  · rintro ⟨hg,hu⟩
    obtain ⟨l,hl,hw⟩ := win_above_gap hk hn hg
    rcases hl.eq_or_lt with rfl | h
    · exact hw
    · exact ((hu _ h hw.2.1).not_wins hw).elim

theorem lose_iff_covered :
    Lose (rect n n) ↔ ∀ k, 0 < k → k ≤ n → Covered n k := by
  constructor
  · intro h k hk hn
    by_contra hg
    obtain ⟨j,_,hw⟩ := win_above_gap hk hn hg
    exact (lose_iff _).mp h _ (opening_move hw.1 hw.2.1) hw.2.2
  · intro h
    rw [lose_iff]
    intro A hA hl
    exact (h _ hA.2.1.card_pos (opening_equiv hA).1).not_wins (wins_of_move hA hl)

theorem lose_odd_iff_covered {m : ℕ} (hm : 0 < m) :
    Lose (rect (2 * m + 1) (2 * m + 1)) ↔
      ∀ k, 0 < k → k < 2 * m → Covered (2 * m + 1) k := by
  refine ⟨fun h k hk hlt => lose_iff_covered.mp h k hk (by omega), ?_⟩
  intro h
  apply (lose_square_iff hm).mpr
  intro A hA hs hl
  exact (h _ hA.2.1.card_pos hs).not_wins (wins_of_move hA hl)

/-- Either player can remove the crossing. The order of the two axes
is also free, so this one witness answers up to four opening sizes. -/
theorem covers_four {x : Cell} (ha : A.Nonempty) (hb : B.Nonempty)
    (hd : Disjoint A B) (hxa : x ∉ A) (hxb : x ∉ B)
    (hla : InLine A) (hlb : InLine B)
    (hlax : InLine (insert x A)) (hlbx : InLine (insert x B))
    (hsub : insert x (A ∪ B) ⊆ rect n n) (hp : ¬ InLine (insert x (A ∪ B)))
    (hl : Lose (rect n n \ insert x (A ∪ B))) :
    Covered n A.card ∧ Covered n (A.card + 1) ∧ Covered n B.card ∧ Covered n (B.card + 1) := by
  have hd₁ : Disjoint (insert x A) B := by simp [hxb, hd]
  have hd₂ : Disjoint A (insert x B) := by simp [hxa, hd]
  have h₁ : insert x A ∪ B = insert x (A ∪ B) := by ext; simp
  have h₂ : A ∪ insert x B = insert x (A ∪ B) := by ext; simp
  exact ⟨⟨_,hsub,hp,hl,A,_,h₂,hd₂,ha,insert_nonempty _ _,hla,hlbx,rfl⟩,
    ⟨_,hsub,hp,hl,_,B,h₁,hd₁,insert_nonempty _ _,hb,hlax,hlb,card_insert_of_notMem hxa⟩,
    ⟨_,hsub,hp,hl,B,_,(union_comm _ _).trans h₁,hd₁.symm,hb,insert_nonempty _ _,hlb,hlax,rfl⟩,
    ⟨_,hsub,hp,hl,_,A,(union_comm _ _).trans h₂,hd₂.symm,insert_nonempty _ _,ha,
      hlbx,hla,card_insert_of_notMem hxb⟩⟩


/-! ### Why four is the most a single shape can cover -/

open scoped Classical in
/-- The largest number of holes on any one line. -/
noncomputable def longest (H : Board) : ℕ :=
  (H.powerset.filter InLine).sup card

theorem le_longest (h : A ⊆ H) (hl : InLine A) : A.card ≤ longest H := by
  classical
  exact le_sup (f := card) (mem_filter.mpr ⟨mem_powerset.mpr h,hl⟩)

/-- If more than one cell of a line lies on a particular row, the whole line
lies on that row. Likewise for a column. -/
private theorem overlap {D : Board} (ha : InLine A)
    (he : 1 < (D ∩ A).card) :
    (∀ r, (∀ x ∈ D, x.1 = r) → ∀ x ∈ A, x.1 = r) ∧
    (∀ c, (∀ x ∈ D, x.2 = c) → ∀ x ∈ A, x.2 = c) := by
  obtain ⟨x,hx,y,hy,hne⟩ := one_lt_card.mp he
  obtain ⟨hxd,hxa⟩ := mem_inter.mp hx
  obtain ⟨hyd,hya⟩ := mem_inter.mp hy
  constructor
  · intro r hr
    rcases ha with ⟨s,hs⟩ | ⟨c,hc⟩
    · exact fun z hz => (hs z hz).trans ((hs x hxa).symm.trans (hr x hxd))
    · exact (hne (Prod.ext ((hr _ hxd).trans (hr _ hyd).symm)
        ((hc _ hxa).trans (hc _ hya).symm))).elim
  · intro c hc
    rcases ha with ⟨r,hr⟩ | ⟨s,hs⟩
    · exact (hne (Prod.ext ((hr _ hxa).trans (hr _ hya).symm)
        ((hc _ hxd).trans (hc _ hyd).symm))).elim
    · exact fun z hz => (hs z hz).trans ((hs x hxa).symm.trans (hc x hxd))

theorem longest_le (ha : InLine A) (hb : InLine B) (hp : ¬ InLine (A ∪ B)) :
    longest (A ∪ B) ≤ max A.card B.card + 1 := by
  classical
  apply Finset.sup_le
  intro D hD
  obtain ⟨hs,hd⟩ := mem_filter.mp hD
  have he : D = (D ∩ A) ∪ (D ∩ B) := by
    rw [← inter_union_distrib_left, inter_eq_left.mpr (mem_powerset.mp hs)]
  have hsum : D.card ≤ (D ∩ A).card + (D ∩ B).card :=
    (congrArg card he).le.trans (card_union_le _ _)
  by_cases h₁ : 1 < (D ∩ A).card
  · by_cases h₂ : 1 < (D ∩ B).card
    · exfalso
      apply hp
      have hA := overlap ha h₁
      have hB := overlap hb h₂
      rcases hd with ⟨r,hr⟩ | ⟨c,hc⟩
      · exact Or.inl ⟨r, fun x hx => (mem_union.mp hx).elim (hA.1 r hr x) (hB.1 r hr x)⟩
      · exact Or.inr ⟨c, fun x hx => (mem_union.mp hx).elim (hA.2 c hc x) (hB.2 c hc x)⟩
    · have : (D ∩ A).card ≤ A.card := card_le_card inter_subset_right
      omega
  · have : (D ∩ B).card ≤ B.card := card_le_card inter_subset_right
    omega

/-- With h holes and a longest line of d holes, the only possible sizes
are d, d−1, h−d, h−d+1. This bound is unchanged by relabelling. -/
noncomputable def candidates (H : Board) : Finset ℕ :=
  let d := longest H
  {d, d - 1, H.card - d, H.card - d + 1}

theorem Split.mem_candidates (h : Split H k) (hp : ¬ InLine H) : k ∈ candidates H := by
  obtain ⟨A,B,rfl,hd,_,_,ha,hb,rfl⟩ := h
  have h₁ := le_longest (H := A ∪ B) subset_union_left ha
  have h₂ := le_longest (H := A ∪ B) subset_union_right hb
  have h₃ := longest_le ha hb hp
  simp only [candidates, mem_insert, mem_singleton, card_union_of_disjoint hd]
  omega

/-- Every collection of proper reply patterns covering a set of k opening
sizes must contain at least ⌈k/4⌉ patterns. -/
theorem cover_bound (W : Finset Board) (K : Finset ℕ)
    (h : ∀ i ∈ K, ∃ T ∈ W, ¬ InLine T ∧ Split T i) : K.card ≤ W.card * 4 := by
  have hs : K ⊆ W.biUnion candidates := by
    intro i hi
    obtain ⟨T,hT,hp,hsp⟩ := h i hi
    exact mem_biUnion.mpr ⟨T,hT,hsp.mem_candidates hp⟩
  exact (card_le_card hs).trans
    (card_biUnion_le_card_mul W candidates 4 fun _ _ => card_le_four)

end NimSquare
