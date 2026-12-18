# The blog

One long page, built from one file per section. Every figure runs the real
engine, compiled to WebAssembly (`crates/nim_web`), and is drawn with plain
JavaScript and SVG. No framework, no bundler.

## Build and preview

Once:

```sh
rustup target add wasm32-unknown-unknown
cargo install wasm-bindgen-cli --version 0.2.130 --locked   # must match Cargo.lock
cd blog && npm ci
```

Then, from the repository root:

```sh
sh blog/build.sh                 # engine + page into blog/dist (about 30 s)
cd blog && npm run dev           # rebuild the page on save, serve http://localhost:8000
npm test                         # check the engine under node (in blog/)
```

`npm run dev` only reassembles the page (sections, css, js). After changing
Rust, run `sh blog/build.sh` again. Wasm builds use `target/web`, so they do
not fight with native builds in `target/`. Pushing to `main` deploys the
page (`.github/workflows/pages.yml`).

To build into another folder (so two people can build at once without
overwriting each other's page), set `BLOG_DIST`, and `PORT` for the preview:

```sh
BLOG_DIST=/tmp/my-dist sh blog/build.sh
cd blog && BLOG_DIST=/tmp/my-dist PORT=8002 npm run dev
```

## Layout

| Path | What |
| --- | --- |
| `sections/<n>-<name>.html` | Your section's text. The build concatenates them in file order. |
| `js/<n>-<name>.js` | Your section's figures, loaded by a `<script type="module">` at the end of your section. |
| `js/lib/` | Shared: `engine.js` (loads the wasm once), `board-view.js` (draws and picks boards), `ui.js` (figure mounting, buttons, nimbers). Import everything from `./lib/index.js`. |
| `css/theme.css` | Every colour, font and size, as CSS variables. Use these; do not write colours anywhere else. |
| `css/style.css` | Layout and shared components. |
| `css/<n>-<name>.css` | Your section's own styles; start every selector with `#<your-section-id>`. Linked automatically. |
| `template.html` | The page shell and the wobble filters. |
| `../crates/nim_web/src/<name>.rs` | Your section's Rust bindings. |
| `../crates/taking_game/src/explain/` | Step-by-step views of the engine's own algorithms, for figures that show how they work. |

Only edit your own section, script and binding module. If you need something
in `js/lib`, `css` or the shared bindings, keep it small and general, and say
so in your change.

## The play page: NIM Studio

`play.html` is NIM Studio, a second page where the reader draws any board,
plays it against another person or the bot, and analyses it. The build
copies it into `dist` as it is; it is not assembled from sections. Open
<http://localhost:8000/play.html> after `npm run dev`.

Everything the studio does is decided in Rust, in `crates/nim_studio`: the
board and its edits, gestures, keys, turns, undo, the bot, links and files,
which questions to ask the solver, and every sentence the page shows. The
page reaches it through the `Studio` class of `crates/nim_web/src/studio.rs`,
and `Studio.view()` returns everything to draw as JSON. The page's own code
in `js/play/` only carries events in and pictures out, one job per file:

| File | What |
| --- | --- |
| `main.js` | Starts the pieces and runs the frame loop: tick, ask the solver, draw. |
| `input.js` | Mouse, touch (two fingers zoom and pan), wheel and keys, passed to the studio. |
| `view.js` | Draws the board as the studio describes it, in SVG. Tells `background.js` where the dots in play are. |
| `panel.js` | The panel and the lines over the board; buttons become studio commands. |
| `solver.js`, `worker.js` | The studio's questions, one at a time, in a Web Worker with its own engine. A question nobody wants any more is stopped by ending the worker. |
| `store.js` | The board in the address (`play.html#1.…`) and, with the settings, in localStorage. |
| `files.js` | Saving and opening board files (the studio's JSON format), copying the link. |
| `background.js` | The Newton basins behind the board, on `<canvas id="background">`, in WebGL 2. The studio knows nothing about them: `main.js` passes the dots in play as roots, keeps the reader's choice (Newton basins or None) in localStorage, and falls back to None where the browser cannot draw them or draws them too slowly. `play.html?software` allows software WebGL, for tests in a headless browser. |

The solver is asked nothing unless the reader asks for analysis, a hint or
a bot. Questions are plain JSON (`Studio.queries()`); the worker answers
them with `solveQuery` and the page hands the answers back with
`Studio.answer()`, in any order: answers to questions nobody asks any more
are ignored. `test/play.test.mjs` checks the binding under node, and the
studio's rules are tested in `cargo test -p nim_studio`.
`window.nimPlay` and `window.playTimings` show the state and how long each
answer took.

## Add a figure

In `sections/3-search.html`:

```html
<figure class="fig" id="fig-search-tree">
  <div data-figure="tree"></div>
  <figcaption>One sentence on what to notice.</figcaption>
</figure>
```

In `js/3-search.js`:

```js
import { BoardView, button, figure, nimberBadge } from './lib/index.js';

figure('#fig-search-tree [data-figure="tree"]', (el, nim) => {
  let board = nim.Board.rect(3, 3);
  const view = new BoardView(el, { board, interactive: true });
  view.onSelect = (picked) => { /* … */ };
  el.append(button('Take', () => view.setBoard(board = board.play(view.selection))));
  el.append(nimberBadge(nim.nimber(board)));
});
```

`figure` waits until the figure is near the screen and the engine is loaded,
and shows the error in place if your code throws. Keep figures small: solving
runs on the page's only thread, so stick to boards that solve in well under
100 ms (3×4, triangle 4, a few heaps are instant; 4×7 takes about 0.3 s).
`nim.clearCache()` empties the shared cache if you want to time a cold solve.

`BoardView` draws any board from its layout and handles mouse, touch, drag
and keyboard picking. Colour nodes with `view.mark(labels, 'hint' | 'bot' |
'selected' | your own class)`; style your own classes in your section's
stylesheet. Draw anything else (trees, tables, canvases) yourself; read
colours with `color('--red')`.

## The engine from JavaScript

`const nim = await loadEngine()` (or the `nim` that `figure` passes you).
The full list with types is in `dist/pkg/nim_web.d.ts` after a build.

| Binding | What it does |
| --- | --- |
| `Board.heaps([3, 4, 5])` | Nim heaps, one row each. |
| `Board.rect(rows, cols)` | Grid; node in row `r`, column `c` has label `c * rows + r`. |
| `Board.triangle(side)` | Triangle with lines in three directions (side ≤ 11). |
| `Board.kayles(n)` | A row where a move takes one pin or two neighbours. |
| `Board.fromLines([[0, 1, 2], [2, 3]], xy?)` | Any board: lines over labels 0–127, optional `[x0, y0, x1, y1, …]`. |
| `board.nodes()`, `board.labels()` | Labels left in play; all labels the board started with. |
| `board.lineCount()`, `board.line(i)`, `board.layout()` | The lines as built and where to draw each label. |
| `board.isMove(take)`, `board.canExtend(picked)` | Is `take` a legal move; could `picked` still grow into one. |
| `board.play(take)` | A new board after the move (throws if illegal). Boards are values. |
| `board.moves()` | One move per class of interchangeable moves. |
| `board.isOver()`, `String(board)` | No dots left; the lines as the engine sees them. |
| `nimber(board)` | The nimber. 0 means the player to move loses. |
| `isLosing(board)` | Same as `nimber(board) === 0`, often much faster. |
| `winningMove(board)` | A move to nimber 0, or `undefined`. |
| `botMove(board)` | A winning move, else the smallest move; `undefined` when over. |
| `analyse(board)` | `{ nimber, moves: [{ take, nimber }] }`, winning moves first. |
| `parts(board)` | Independent pieces: `[{ nodes, nimber }]`; their nimbers XOR to the board's. |
| `cacheStats()`, `clearCache()` | What the shared solver has cached; forget it. |

Sets of nodes are arrays of labels both ways (you get `Uint32Array`s back;
use `Array.from` when you need array methods).

## Add a binding

Put it in your section's module, e.g. `crates/nim_web/src/search.rs`:

```rust
use wasm_bindgen::prelude::*;
use crate::solver::with_evaluator;

/// How many parts the solver has cached.
#[wasm_bindgen(js_name = cachedParts)]
pub fn cached_parts() -> u32 {
    with_evaluator(|e| e.stats().cached as u32)
}
```

The modules are already listed in `lib.rs`, so nothing else changes. Use
`board.position()` for the engine's `Position`. Return plain numbers, `Vec`s
or a `#[wasm_bindgen(getter_with_clone)]` struct. If you need something the
engine keeps private, add a small public function to `taking_game` or
`impartial` rather than copying code. Run `cargo test -p nim_web` and
`cargo clippy -p nim_web --all-targets -- -D warnings`.

## Maths

Write TeX in your section as `\( x \oplus y \)` (inline) or `\[ … \]`
(display). It is rendered at build time with KaTeX, so the page needs no
JavaScript for it; a TeX error stops the build with the file name. Inside a
figure, use `renderMaths(el, tex)` from `ui.js`. Write nimbers as
`<span class="nimber">∗3</span>` in text and `nimberBadge(3)` in figures.

## Writing

- Plain words in ordinary, connected sentences, the way you would explain it
  to a colleague. No slogans: no clipped dramatic openers or closers, no
  rhetorical questions, no filler, no hype.
- State definitions and claims exactly, with a little notation where it makes
  them shorter (`g(P)`, `σ(L)`), and give the reason for each claim.
- Use a technical term only when you need it, and say what it means the first
  time.
- Show, then tell: if a figure can make the point, let it.
- Call them dots and lines in prose (the code says nodes). A move *takes* dots.
- Each section starts with `<section id="…">` and `<h2><span class="tile">n</span> Title</h2>`;
  the contents list is built from these.

## Look

Dark and grainy, inspired by Baba Is You. Chunky strokes (`--stroke`), the
pixel font only for headings, buttons and labels, and the body font for
anything longer than a few words. SVG drawings get the hand-drawn wobble from
the `boil` class (or `wobble` for a still version); `BoardView` does this for
you and stops it off screen and for readers who prefer reduced motion. Test
on a narrow phone screen and with the keyboard.
