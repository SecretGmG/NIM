# Play the 3×3 square by hand

You play second. If the opening empties a row, clear a column. If it leaves just one cell in the row, clear the column through it. What remains is a 2×2 square. Pair opposite corners and take the mates of whatever your opponent takes.

That leaves the one-cell opening. The board is symmetric under row and column permutations, so call the cell taken (1,2). Take (1,1) and (2,1) together from the first column. Label the six survivors as follows.

```text
       col 1   col 2   col 3
row 1    ·       ·       a
row 2    ·       b       c
row 3    d       e       f
```

Your opponent's next move selects cells of a row or a column. For a row move, use the table. Two letters together mean two cells taken in one move. A pair such as a–d means that if the opponent later takes a, you take d, and vice versa.

| Opponent takes | You take | Pair the survivors |
|---|---|---|
| a | d | b–f, c–e |
| b | f | a–d, c–e |
| c | def | a–b |
| d | a | b–f, c–e |
| e | acf | b–d |
| f | b | a–d, c–e |
| bc | df | a–e |
| de | ac | b–f |
| df | bc | a–e |
| ef | ac | b–d |
| def | c | a–b |

For a column move, transpose the diagram, use the table, and transpose the answer back. Transposition exchanges a with d and c with e, and fixes b and f. For example, a move taking a and c becomes d and e. The table answers de with ac, so on the actual board you take d and e.

To verify the table, the three rows have respectively one, three and seven possible nonempty subsets. Every one appears. In every row the listed reply lies on one line and all its cells survive the opponent's move. When one pair remains its cells are in different rows and columns. When two pairs remain, taking two collinear cells sends their mates to a common line too. This verifies every possible continuation and proves the second-player win.
