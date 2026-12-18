# NIM Studio

Draw taking games, play them, and analyse them with the `taking_game`
solver. This crate is the studio's logic as a plain Rust library, without
any user interface, window or clock of its own. The browser page
`blog/play.html` runs it as WebAssembly through `crates/nim_web`
(`src/studio.rs`).

## Run it

From the repository root (the one-time setup is in
[`blog/README.md`](../../blog/README.md)):

```sh
sh blog/build.sh                 # the engine as WebAssembly, and the pages, into blog/dist
cd blog && npm run dev           # serve them on http://localhost:8000
```

Then open <http://localhost:8000/play.html>. The published Studio is at
<https://secretgmg.github.io/NIM/play.html>.

A taking game is a set of dots and *lines* (any sets of dots). A move takes
any nonempty set of remaining dots that lie together on one line; whoever
takes the last dot wins. A dot on no line can always be taken on its own.

## Edit

| Input | Action |
| --- | --- |
| Click empty space | add a dot (or, with a selection, clear it) |
| Shift-click empty space | add a dot and select it |
| Click a dot / a line | select or deselect it |
| Shift-drag from a dot | draw a line through every dot crossed |
| Drag a dot | move it, or the whole selection it belongs to |
| Drag empty space | box-select (Shift: add to the selection) |
| Right-click a dot / a line | delete it |
| L / Enter | make a line through the selected dots |
| Del / Backspace / X | delete the selection |
| N | add a dot near the keyboard cursor |
| Ctrl+A, Esc | select all; cancel a drag or clear the selection |
| Ctrl+S / Ctrl+O | save the board as a file / open one |

For screens without Shift or a right button, the tools change what a tap
or a drag does: **Dot** is the table above, **Line** draws a line from a
dot (like Shift), **Move** drags dots and moves the view elsewhere, and
**Erase** deletes what is tapped (like a right click). Presets load Nim
heaps, a Kayles row, rectangles, triangles, complete graphs and boxes in
sizes up to 16.

## Play

Play against another person or the bot, which plays a winning move
whenever there is one. Click dots, click a line (all its remaining dots),
or drag across dots to select them; rings mark the dots that can still
join the move and everything else dims. A tap on a dot that cannot join
is ignored. Enter or Space takes the selection. Undo and redo step back to
your own turn against the bot. Switching to Edit and back resumes the game
unless the board changed.

## Analysis

Nothing is revealed unless asked for, in both modes:

- **Reveal** (G) shows the nimber of the current position only, and hides it
  again once the position changes.
- **Live analysis** (A) keeps the nimber and the pieces up to date while you
  draw; in play it also evaluates the selection and lists the winning moves.
- **Hint** (H) highlights a winning move, extending your selection if it can.

The studio never runs the solver itself. It lists what it wants to know
as plain data (`App::queries`, each a `Query` with an id), and accepts the
answers (`App::answer`) in any order, late or never: an answer to a
question nobody asks any more is ignored. `query::solve` answers one
question; the page runs it in a Web Worker, which it ends when the reader
presses Stop. Boards with more than 128 dots can be drawn and played, but
not solved.

## View

Right or middle drag pans, the wheel or two fingers zoom, F frames the
board. Time is passed in by the caller (`App::set_clock`), and
`App::wake` says when the picture next changes on its own.

The background behind the board (Newton basins whose roots are the dots in
play, or none) is drawn by the page alone, in `blog/js/play/background.js`;
this crate knows nothing about it.

## Code

| Module | Role |
| --- | --- |
| `geom` | `Vec2` and `Rect` |
| `model` | boards, games and line shapes as plain data |
| `studio` | the board, the game and every command on them |
| `gesture` | pointer gestures as a state machine, with the touch tools |
| `view` | pan, zoom and framing |
| `presets` | well-known boards from `taking_game::Builder` |
| `codec` | the board as a short link code (`1.…`) |
| `query` | questions for the solver, their answers, and `solve` |
| `app` | the studio as a page drives it: pointer, keys, settings, links, files and questions |
| `display` | everything to draw, with every sentence the page shows |
