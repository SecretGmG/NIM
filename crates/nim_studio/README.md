# NIM Studio

A desktop app (Bevy + egui) to draw taking games, play them, and analyse them
with the `taking_game` solver.

```sh
cargo run -p nim_studio --release   # the solver is much faster in release builds
```

A taking game is a set of nodes and *lines* (any sets of nodes). A move takes
any nonempty set of remaining nodes that lie together on one line; whoever
takes the last node wins. A node on no line can always be taken on its own.

## Edit mode

| Input | Action |
| --- | --- |
| Click empty space | add a node (Shift: and select it) |
| Click a node | select / deselect it |
| Drag a node | move it (or the whole selection) |
| Click a line | select it |
| L / Enter | make a line through the selected nodes |
| Del / Backspace / X | delete the selected nodes and line |
| Esc, Ctrl+A | clear the selection, select all |
| Ctrl+Z, Ctrl+Y | undo, redo |
| Right or middle drag, wheel, F | pan, zoom, fit to view |

The side panel loads presets (Nim heap, Kayles, rectangle, triangle,
complete graph, cuboid) and saves or loads boards as JSON.

## Play mode

Play against another person or the bot, which plays a winning move whenever
there is one. Click nodes (or a line, to select all its remaining nodes) and
press Enter or Space to take them; illegal selections are refused and flash
red. Ctrl+Z / Ctrl+Y undo and redo (against the bot, back to your last turn).

Analysis (A) shows the nimber of the position, who wins, the nimber the
selection would leave, and the winning moves; H highlights one winning move.
All solving runs on background threads sharing one cache, and can be
cancelled from the panel. Boards with more than 128 nodes can be drawn and
played, but not solved.
