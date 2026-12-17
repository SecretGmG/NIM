# NIM Studio

A desktop app (Bevy + egui) to draw taking games, play them, and analyse them
with the `taking_game` solver.

```sh
cargo run -p nim_studio --release   # the solver is much faster in release builds
```

A taking game is a set of nodes and *lines* (any sets of nodes). A move takes
any nonempty set of remaining nodes that lie together on one line; whoever
takes the last node wins. A node on no line can always be taken on its own.

## Edit

| Input | Action |
| --- | --- |
| Click empty space | add a node (or, with a selection, clear it) |
| Shift-click empty space | add a node and select it |
| Click a node / a line | select or deselect it |
| Shift-drag from a node | draw a line through every node crossed |
| Drag a node | move it, or the whole selection it belongs to |
| Drag empty space | box-select (Shift: add to the selection) |
| Right-click a node / a line | delete it |
| L / Enter | make a line through the selected nodes |
| Del / Backspace / X | delete the selection |
| Ctrl+A, Esc | select all; cancel a drag or clear the selection |
| Ctrl+S / Ctrl+O | save / open the board file named in the panel |

The panel loads presets (Nim heap, zigzag Kayles row, rectangle, triangle,
complete graph, cuboid) and saves or opens boards as JSON.

## Play

Play against another person or the bot, which plays a winning move whenever
there is one. Click nodes, click a line (all its remaining nodes), or drag
across nodes to select them; rings mark the nodes that can still join the
move and everything else dims. Enter or Space takes the selection. Undo and
redo step back to your own turn against the bot. Switching to Edit and back
resumes the game unless the board changed.

## Analysis

Nothing is revealed unless asked for, in both modes:

- **Reveal** (G) shows the nimber of the current position only, and hides it
  again once the position changes.
- **Live analysis** (A) keeps the nimber up to date while you draw; in play it
  also evaluates the selection and lists the winning moves (hover one to see
  it on the board, click to select it).
- **Hint** (H) highlights a winning move, extending your selection if it can.

Solving runs on background threads sharing one cache. Stop pauses it (for
the bot: *Move now* plays at once with what is known). Boards with more than
128 nodes can be drawn and played, but not solved.

## View

Right or middle drag pans, the wheel zooms about the cursor, F frames the
board. The background is *Newton basins* (each point coloured by the node
Newton's method converges to, with the roots orbiting their nodes), animated
*potential contours*, or plain; both fields are computed on the GPU.

## Code

| Module | Role |
| --- | --- |
| `model` | boards, games and line shapes as plain data |
| `studio` | the whole app state and every command on it |
| `gesture` | pointer gestures as a state machine |
| `view` | pan, zoom and framing; the camera follows it |
| `canvas` | paints the board with egui |
| `panel`, `ui` | the side panel; the egui pass, shortcuts and overlays |
| `solver` | background queries with cancellation |
| `background` | the GPU fields behind the board |
| `presets` | well-known boards from `taking_game::Builder` |
