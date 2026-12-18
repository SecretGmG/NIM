//! NIM Studio: draw taking games, play them against a friend or a bot, and
//! analyse them with the solver from `taking_game`.
//!
//! This crate is the studio's logic without any windowing or drawing: the
//! board and its edits, the game, the selection, pointer gestures, the view,
//! presets, the file and link formats and the analysis settings. The play
//! page (`blog/play.html`) runs it as WebAssembly through `nim_web` and only
//! draws what [`App::display`] returns.
//!
//! | Module | Role |
//! | --- | --- |
//! | [`model`] | boards, games and line shapes as plain data |
//! | [`studio`] | the whole studio state and every command on it |
//! | [`gesture`] | pointer gestures as a state machine |
//! | [`view`] | pan, zoom and framing |
//! | [`query`] | questions for the solver, their answers, and [`query::solve`] |
//! | [`app`] | input events, commands and solver bookkeeping for a front end |
//! | [`display`] | everything a front end shows, as one value |
//! | [`codec`] | the board in a link |
//! | [`presets`] | well-known boards from `taking_game::Builder` |
//! | [`geom`] | points and rectangles |

pub mod app;
pub mod codec;
pub mod display;
pub mod geom;
pub mod gesture;
pub mod model;
pub mod presets;
pub mod query;
pub mod studio;
pub mod view;

pub use app::{App, KeyEffect, Settings};
pub use display::Display;
pub use query::{Answer, Answers, Query, solve};
