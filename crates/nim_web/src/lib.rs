//! WebAssembly bindings of the taking-game engine for the blog's figures.
//!
//! The shared part is a [`Board`] (a labelled position plus a drawing
//! layout) and the solver functions in [`solver`], which all use one
//! evaluator, so every figure on the page shares one cache.
//!
//! Each section of the blog keeps its own bindings in its own module below.
//! Add functions there with `#[wasm_bindgen]`; nothing else needs to change.
//! The JavaScript names are camelCase (`js_name`), the Rust names snake_case.

mod board;
mod solver;

// One module per blog section, in alphabetical order (rustfmt sorts them):
// 1 game, 2 theory, 3 search, 4 canon, 5 symmetry.
mod canon;
mod game;
mod search;
mod studio;
mod symmetry;
mod theory;

pub use board::{Board, Move};
pub use solver::{Analysis, PartInfo, Stats};

use wasm_bindgen::prelude::*;

/// Runs once when the module is loaded: Rust panics show up in the console.
#[wasm_bindgen(start)]
pub fn start() {
    console_error_panic_hook::set_once();
}
