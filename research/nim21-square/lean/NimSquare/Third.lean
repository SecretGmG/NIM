import NimSquare.Escape

/-!
# A third line is necessary

After equal perpendicular moves that spare the crossing, a winning
continuation must leave three holes in distinct rows and columns.
-/

open Finset
namespace NimSquare

private theorem separate {U : Board} (h : InLine U) {x y : Cell}
    (hx : x ∈ U) (hy : y ∈ U) (hr : x.1 ≠ y.1) (hc : x.2 ≠ y.2) : False := by
  rcases h with ⟨_,h⟩ | ⟨_,h⟩
  · exact hr ((h x hx).trans (h y hy).symm)
  · exact hc ((h x hx).trans (h y hy).symm)

private theorem outside {A B C : Board}
    (ha : ∀ x ∈ A, x.1 = 0) (hb : ∀ x ∈ B, x.2 = 0)
    (hc : InLine C) (hra : ¬ InLine (A ∪ C)) (hcb : ¬ InLine (B ∪ C)) :
    ∃ z ∈ C, z.1 ≠ 0 ∧ z.2 ≠ 0 := by
  have nr : ¬ ∀ x ∈ C, x.1 = 0 := by
    intro h
    exact hra (.inl ⟨0, fun x hx => (mem_union.mp hx).elim (ha x) (h x)⟩)
  have nc : ¬ ∀ x ∈ C, x.2 = 0 := by
    intro h
    exact hcb (.inr ⟨0, fun x hx => (mem_union.mp hx).elim (hb x) (h x)⟩)
  push Not at nr nc
  obtain ⟨x,hx,hxr⟩ := nr
  obtain ⟨y,hy,hyc⟩ := nc
  rcases hc with ⟨_,h⟩ | ⟨_,h⟩
  · exact ⟨y,hy,fun e => hxr ((h x hx).trans ((h y hy).symm.trans e)),hyc⟩
  · exact ⟨x,hx,hxr,fun e => hyc ((h y hy).trans ((h x hx).symm.trans e))⟩

/-- The holes of some losing position require exactly three lines. -/
theorem Wins.third_line {n k : ℕ} (hw : Wins n k) (hk : 2 ≤ k) (hn : k < n) :
    ∃ A B C : Board, InLine A ∧ InLine B ∧ InLine C ∧ (A ∪ B) ∪ C ⊆ rect n n ∧
      Lose (rect n n \ ((A ∪ B) ∪ C)) ∧
      ¬ ∃ U V : Board, InLine U ∧ InLine V ∧ (A ∪ B) ∪ C ⊆ U ∪ V := by
  let A : Board := {0} ×ˢ Icc 1 k
  let B : Board := Icc 1 k ×ˢ {0}
  have ha : IsMove (rect n n) A := by
    refine ⟨?_, ⟨(0,1), by simp [A]; omega⟩, .inl ⟨0, by simp [A]⟩⟩
    rintro ⟨i,j⟩
    simp [A, rect]
    omega
  have hb : IsMove (rect n n) B := by
    refine ⟨?_, ⟨(1,0), by simp [B]; omega⟩, .inr ⟨0, by simp [B]⟩⟩
    rintro ⟨i,j⟩
    simp [B, rect]
    omega
  have hd : Disjoint A B := by
    rw [disjoint_left]
    rintro ⟨i,j⟩
    simp [A, B]
    omega
  obtain ⟨C,hC,hp,hr,hc⟩ := hw.double ha hb hd (by simp [A, Nat.card_Icc])
    (by simp [B, Nat.card_Icc])
  refine ⟨A,B,C,ha.2.2,hb.2.2,hC.2.2,
    union_subset (union_subset ha.1 hb.1) (hC.1.trans sdiff_subset),hp,?_⟩
  obtain ⟨z,hz,hzr,hzc⟩ := outside (by simp [A]) (by simp [B]) hC.2.2 hr hc
  rintro ⟨U,V,hU,hV,hs⟩
  let a := if z.2 = 1 then 2 else 1
  let b := if z.1 = 1 then 2 else 1
  have hx : (0,a) ∈ A := by simp [A, a]; split <;> omega
  have hy : (b,0) ∈ B := by simp [B, b]; split <;> omega
  have ha' : a ≠ z.2 ∧ a ≠ 0 := by unfold a; split <;> omega
  have hb' : b ≠ z.1 ∧ 0 ≠ b := by unfold b; split <;> omega
  have mx := mem_union.mp (hs (mem_union_left _ (mem_union_left _ hx)))
  have my := mem_union.mp (hs (mem_union_left _ (mem_union_right _ hy)))
  have mz := mem_union.mp (hs (mem_union_right _ hz))
  rcases mx with x | x <;> rcases my with y | y
  · exact separate hU x y hb'.2 ha'.2
  · exact mz.elim (fun h => separate hU x h hzr.symm ha'.1)
      (fun h => separate hV y h hb'.1 hzc.symm)
  · exact mz.elim (fun h => separate hU y h hb'.1 hzc.symm)
      (fun h => separate hV x h hzr.symm ha'.1)
  · exact separate hV x y hb'.2 ha'.2

end NimSquare
