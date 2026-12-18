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
board. The background is *Newton basins* (the default: each point coloured
by the node Newton's method converges to, with the roots orbiting their
nodes, computed on the GPU and drawn as coarse dithered pixels at 12 frames
per second) or *None*, for weak hardware: the app then redraws only on input
and at least twice a second, so the hand-drawn outlines keep boiling.

## Look

Near-black ground, a small flat palette and wobbly outlines that cycle
through a few frames, after Baba Is You; film grain over the canvas and the
panel. Colour carries state: off-white nodes are live, grey ones cannot join
the move being chosen, yellow is the selection, cyan rings mark nodes that
can still join it, green is a hint or winning move, red an error. Palette,
fonts and motion timings live in `theme`. Titles use
[Silkscreen](https://github.com/googlefonts/silkscreen) Bold (SIL OFL 1.1,
`assets/fonts/OFL.txt`); body text keeps egui's default fonts.

To check the look without clicking around, `NIM_STUDIO_SHOT=out.png` saves a
screenshot two seconds after start and quits; `NIM_STUDIO_SCENE` sets up a
scene first (see `shot.rs`):

```sh
NIM_STUDIO_SCENE=play,take,pick,hint NIM_STUDIO_SHOT=play.png cargo run -p nim_studio --release
```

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
| `background` | the GPU field behind the board |
| `theme` | palette, fonts, motion constants and the egui style |
| `presets` | well-known boards from `taking_game::Builder` |
| `shot` | scripted screenshots for development |
