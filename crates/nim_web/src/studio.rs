//! Bindings for NIM Studio (`blog/play.html`): the studio's logic from the
//! `nim_studio` crate, driven by the page.
//!
//! The page sends input events and commands in and gets back everything it
//! draws as one JSON value ([`Studio::view`], see `nim_studio::display`).
//! The studio never solves anything itself: [`Studio::queries`] lists what
//! it would like to know, a Web Worker answers one query at a time with
//! [`solve_query`], and the page hands each answer back with
//! [`Studio::answer`]. Every call that may depend on time takes `now`, the
//! page's clock in seconds.

use std::sync::atomic::AtomicBool;

use nim_studio::geom::Vec2;
use nim_studio::gesture::Button;
use nim_studio::studio::{Mode, Opponent, Tool};
use nim_studio::{Answer, App, KeyEffect, Query, Settings};
use wasm_bindgen::prelude::*;

use crate::solver::with_evaluator;

/// The studio: one board, its game and everything shown about it.
#[wasm_bindgen]
pub struct Studio {
    app: App,
}

fn button(code: u8) -> Button {
    match code {
        1 => Button::Middle,
        2 => Button::Secondary,
        _ => Button::Primary,
    }
}

#[wasm_bindgen]
impl Studio {
    /// A studio with the default board (a 3 × 4 rectangle).
    #[wasm_bindgen(constructor)]
    #[allow(clippy::new_without_default)]
    pub fn new() -> Studio {
        Studio {
            app: App::default(),
        }
    }

    /// The settings to keep between visits, as JSON.
    pub fn settings(&self) -> String {
        serde_json::to_string(&self.app.settings()).expect("settings serialise")
    }

    /// Applies settings saved earlier; broken or unknown ones are ignored.
    pub fn restore(&mut self, json: &str) {
        if let Ok(settings) = serde_json::from_str::<Settings>(json) {
            self.app.restore(&settings);
        }
    }

    /// The board element's size in pixels, and how much of its top and
    /// bottom other things cover.
    pub fn resize(&mut self, width: f32, height: f32, top: f32, bottom: f32) {
        self.app.resize(width, height, top, bottom);
    }

    /// A button pressed on the board: 0 primary, 1 middle, 2 secondary.
    #[wasm_bindgen(js_name = pointerDown)]
    pub fn pointer_down(&mut self, now: f64, x: f32, y: f32, button: u8, shift: bool, touch: bool) {
        self.app.set_clock(now);
        self.app
            .pointer_down(Vec2::new(x, y), self::button(button), shift, touch);
    }

    #[wasm_bindgen(js_name = pointerMove)]
    pub fn pointer_move(&mut self, now: f64, x: f32, y: f32, shift: bool, touch: bool) {
        self.app.set_clock(now);
        self.app.pointer_move(Vec2::new(x, y), shift, touch);
    }

    #[wasm_bindgen(js_name = pointerUp)]
    pub fn pointer_up(&mut self, now: f64, x: f32, y: f32, button: u8) {
        self.app.set_clock(now);
        self.app.pointer_up(Vec2::new(x, y), self::button(button));
    }

    #[wasm_bindgen(js_name = pointerLeave)]
    pub fn pointer_leave(&mut self) {
        self.app.pointer_leave();
    }

    /// The pointer was taken away, or a second finger came: undo whatever
    /// the first one started.
    #[wasm_bindgen(js_name = pointerCancel)]
    pub fn pointer_cancel(&mut self, now: f64) {
        self.app.set_clock(now);
        self.app.pointer_cancel();
    }

    /// Zooms by `factor` about the point (x, y), as the wheel does.
    pub fn zoom(&mut self, x: f32, y: f32, factor: f32) {
        self.app.zoom(Vec2::new(x, y), factor);
    }

    /// Moves the view by (dx, dy) pixels, as two fingers do.
    pub fn pan(&mut self, dx: f32, dy: f32) {
        self.app.pan(Vec2::new(dx, dy));
    }

    /// Whether a drag is under way (dots, a line, a box or the view).
    #[wasm_bindgen(js_name = isDragging)]
    pub fn is_dragging(&self) -> bool {
        self.app.is_dragging()
    }

    /// A key pressed on the page. Returns "" when the key means nothing
    /// here, "done" when it was handled, and "save" or "open" when the page
    /// should save the board as a file or let the reader pick one.
    #[allow(clippy::too_many_arguments)]
    pub fn key(
        &mut self,
        now: f64,
        key: &str,
        ctrl: bool,
        shift: bool,
        alt: bool,
        on_board: bool,
        on_button: bool,
    ) -> String {
        self.app.set_clock(now);
        match self.app.key(key, ctrl, shift, alt, on_board, on_button) {
            KeyEffect::Ignored => "",
            KeyEffect::Done => "done",
            KeyEffect::Save => "save",
            KeyEffect::Open => "open",
        }
        .into()
    }

    /// A command from the panel, by name, with an optional value:
    ///
    /// | Name | Value |
    /// | --- | --- |
    /// | `mode` | `edit` or `play` |
    /// | `tool` | `dot`, `line`, `move` or `erase` |
    /// | `opponent` | `human` or `bot` |
    /// | `bot-first` | `yes` or `no` |
    /// | `preset-kind` | a preset's key |
    /// | `preview` | the number of a winning move in the list, or empty |
    /// | `pick` | the number of a winning move in the list |
    ///
    /// and without a value: `make-line`, `delete`, `add-dot`, `select-all`,
    /// `undo`, `redo`, `clear`, `take`, `unpick`, `hint`, `new-game`,
    /// `reveal`, `live`, `stop`, `resume`, `move-now`, `fit`, `zoom-in`,
    /// `zoom-out`; `shared` with `copied`, `shown` or `saved` reports how
    /// the board was shared. Returns false for an unknown command.
    pub fn command(&mut self, now: f64, name: &str, value: &str) -> bool {
        self.app.set_clock(now);
        let app = &mut self.app;
        let index = value.parse::<usize>().ok();
        match name {
            "mode" => app.set_mode(if value == "play" {
                Mode::Play
            } else {
                Mode::Edit
            }),
            "tool" => match Tool::from_key(value) {
                Some(tool) => app.studio.tool = tool,
                None => return false,
            },
            "opponent" => app.set_opponent(if value == "bot" {
                Opponent::Bot
            } else {
                Opponent::Human
            }),
            "bot-first" => app.set_bot_first(value == "yes"),
            "preset-kind" => app.choose_preset(value),
            "preview" => app.preview_move(index),
            "pick" => {
                if let Some(index) = index {
                    app.pick_move(index);
                }
            }
            "make-line" => {
                app.studio.make_line_from_selection();
            }
            "delete" => app.studio.delete_selection(),
            "add-dot" => app.add_dot_nearby(),
            "select-all" => app.studio.select_all(),
            "undo" => app.studio.undo(),
            "redo" => app.studio.redo(),
            "clear" => app.studio.clear_board(),
            "take" => {
                app.studio.take();
            }
            "unpick" => app.studio.clear_selection(),
            "hint" => app.toggle_hint(),
            "new-game" => app.studio.new_game(),
            "reveal" => app.toggle_reveal(),
            "live" => app.toggle_analysis(),
            "stop" => app.stop(),
            "resume" => app.resume(),
            "move-now" => app.move_now(),
            "shared" => app.shared(value),
            "fit" => app.fit(),
            "zoom-in" | "zoom-out" => {
                let middle = app.view.canvas.center();
                app.zoom(middle, if name == "zoom-in" { 1.25 } else { 0.8 });
            }
            _ => return false,
        }
        app.fit_if_asked();
        true
    }

    /// Loads a preset with the sizes the reader typed (as text).
    #[wasm_bindgen(js_name = loadPreset)]
    pub fn load_preset(&mut self, now: f64, kind: &str, sizes: Vec<String>) -> bool {
        self.app.set_clock(now);
        self.app.load_preset(kind, sizes)
    }

    /// Lets the bot move if its pause is over and its move known. Returns
    /// whether anything changed.
    pub fn tick(&mut self, now: f64) -> bool {
        self.app.set_clock(now);
        self.app.tick()
    }

    /// Everything to draw, as JSON (see `nim_studio::display::Display`).
    pub fn view(&mut self, now: f64) -> String {
        self.app.set_clock(now);
        serde_json::to_string(&self.app.display()).expect("the display serialises")
    }

    /// The dots in play as `[x, y, id, x, y, id, …]`, in pixels of the board.
    #[wasm_bindgen(js_name = dotsInPlay)]
    pub fn dots_in_play(&self) -> Vec<f32> {
        self.app
            .dots_in_play()
            .into_iter()
            .flat_map(|(at, id)| [at.x, at.y, id.0 as f32])
            .collect()
    }

    /// What the solver should answer, most important first, as JSON:
    /// `[{"id": 3, "query": {...}, "dots": 12}, …]`. `query` goes to
    /// [`solve_query`] as it is.
    pub fn queries(&mut self) -> String {
        let list: Vec<serde_json::Value> = self
            .app
            .queries()
            .into_iter()
            .map(|(id, query)| {
                serde_json::json!({
                    "id": id,
                    "query": serde_json::from_str::<serde_json::Value>(&query.to_json())
                        .expect("queries are JSON"),
                    "dots": query.position().nodes().count_ones(),
                })
            })
            .collect();
        serde_json::to_string(&list).expect("queries serialise")
    }

    /// The answer (JSON from [`solve_query`]) to question `id`. Returns
    /// false when it was ignored: the question is no longer wanted, or the
    /// answer does not fit it.
    pub fn answer(&mut self, now: f64, id: u32, answer: &str) -> bool {
        self.app.set_clock(now);
        match Answer::from_json(answer) {
            Ok(answer) => self.app.answer(id, answer),
            Err(_) => false,
        }
    }

    /// The solver could not answer question `id`.
    pub fn failed(&mut self, now: f64, id: u32, message: &str) -> bool {
        self.app.set_clock(now);
        self.app.fail(id, message)
    }

    /// The solver is now working on question `id` (since `since`), or on
    /// nothing.
    pub fn solving(&mut self, id: Option<u32>, since: f64) {
        self.app.solving(id, since);
    }

    /// The board as a link code (the part after `#`).
    pub fn link(&self) -> String {
        self.app.link()
    }

    /// Opens a board from a link code. With `replace`, it replaces the
    /// board as an undoable edit; without, it becomes the board (at start).
    #[wasm_bindgen(js_name = openLink)]
    pub fn open_link(&mut self, now: f64, code: &str, replace: bool) -> bool {
        self.app.set_clock(now);
        self.app.open_link(code, replace)
    }

    /// The board in the studio's file format (JSON).
    pub fn file(&self) -> String {
        self.app.file()
    }

    /// Opens a board file's text; `name` appears in the notice.
    #[wasm_bindgen(js_name = openFile)]
    pub fn open_file(&mut self, now: f64, name: &str, text: &str) -> bool {
        self.app.set_clock(now);
        self.app.open_file(name, text)
    }
}

/// Answers one query from [`Studio::queries`] (its `query` field, as JSON)
/// and returns the answer as JSON for [`Studio::answer`]. This is the only
/// call that solves; the page runs it in a Web Worker.
#[wasm_bindgen(js_name = solveQuery)]
pub fn solve_query(query: &str) -> Result<String, JsError> {
    let query = Query::from_json(query).map_err(|e| JsError::new(&e))?;
    let run = AtomicBool::new(false);
    let answer = with_evaluator(|e| nim_studio::solve(e, &query, &run))
        .expect("the worker's searches are never cancelled from inside");
    Ok(answer.to_json())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The page's loop, without the worker: ask, solve, answer.
    fn settle(studio: &mut Studio, now: f64) {
        loop {
            let queries: Vec<serde_json::Value> = serde_json::from_str(&studio.queries()).unwrap();
            if queries.is_empty() {
                break;
            }
            for q in queries {
                let id = q["id"].as_u64().unwrap() as u32;
                let answer = solve_query(&q["query"].to_string()).unwrap();
                assert!(studio.answer(now, id, &answer));
            }
        }
    }

    #[test]
    fn the_page_loop_plays_a_game_against_the_bot() {
        let mut studio = Studio::new();
        studio.resize(800.0, 600.0, 40.0, 40.0);
        assert!(studio.command(0.0, "opponent", "bot"));
        assert!(studio.command(0.0, "bot-first", "yes"));
        assert!(studio.command(0.0, "mode", "play"));
        assert!(!studio.command(0.0, "dance", ""));
        let mut now = 0.0;
        for _ in 0..40 {
            now += 1.0;
            settle(&mut studio, now);
            studio.tick(now);
            let view: serde_json::Value = serde_json::from_str(&studio.view(now)).unwrap();
            if view["play"]["tone"] != "" {
                break;
            }
            // Our turn: take the first dot in play.
            if let Some(dot) = view["board"]["dots"]
                .as_array()
                .unwrap()
                .iter()
                .find(|d| d["live"] == true)
                && view["play"]["turn"] == "Your move."
            {
                let (x, y) = (
                    dot["x"].as_f64().unwrap() as f32,
                    dot["y"].as_f64().unwrap() as f32,
                );
                studio.pointer_down(now, x, y, 0, false, false);
                studio.pointer_up(now, x, y, 0);
                assert!(studio.command(now, "take", ""));
            }
        }
        let view: serde_json::Value = serde_json::from_str(&studio.view(now)).unwrap();
        // 3×4 has a winning first move, so the bot wins.
        assert_eq!(view["play"]["tone"], "lose");
        assert_eq!(view["play"]["turn"], "The bot took the last dot and wins.");
        assert!(studio.dots_in_play().is_empty());
    }

    #[test]
    fn broken_input_is_refused() {
        let mut studio = Studio::new();
        assert!(!studio.answer(0.0, 1, "not json"));
        assert!(!studio.open_link(0.0, "7.abc", true));
        assert!(!studio.open_file(0.0, "x.json", "[]"));
        studio.restore("{broken");
        assert!(studio.settings().contains("\"tool\":\"dot\""));
        assert_eq!(
            studio.key(0.0, "s", true, false, false, false, false),
            "save"
        );
    }
}
