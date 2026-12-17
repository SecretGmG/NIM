//! Nim Light: a maze taking game for the terminal.
//!
//! [`board`] holds the maze and its text format, [`game`] the players and the
//! bridge to the [`taking_game`] engine, [`cache`] persists the solver cache
//! and [`ui`] is the crossterm interface.

pub mod board;
pub mod cache;
mod file;
pub mod game;
pub mod ui;
