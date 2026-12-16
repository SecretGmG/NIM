import NimSquare.FiveData

/-!
# Two kernel-checked 5×5 results

The first two records in the strategy table are the full board and the
board with two holes on each of two perpendicular lines.
-/

open Finset

namespace NimSquare

open Five

set_option maxRecDepth 4000 in
set_option maxHeartbeats 10000000 in
-- Evaluate every entry of the generated certificate.
theorem strategy : batch book 200 0 witnesses = true := by decide +kernel

/-- Every opening on the full 5×5 square loses. -/
theorem lose_rect5 : Lose (rect 5 5) := by
  have he : cells (atIndex book 0) = rect 5 5 := by decide +kernel
  rw [← he]
  exact batch_sound strategy (by decide +kernel) 0 (by decide)

/-- Two holes in a row and two in a column, with the crossing still live. -/
theorem lose_four_holes5 :
    Lose (rect 5 5 \ {(0,1), (0,2), (1,0), (2,0)}) := by
  have he : cells (atIndex book 1) = rect 5 5 \ {(0,1), (0,2), (1,0), (2,0)} := by
    decide +kernel
  rw [← he]
  exact batch_sound strategy (by decide +kernel) 1 (by decide)

end NimSquare
