//! The studio as a page sees it: input events and commands in, a whole
//! picture of the state and a list of questions for the solver out.
//!
//! [`App`] wraps the [`Studio`] with what an interactive front end adds:
//! the [`View`], the pointer [`Gesture`] in progress, the keyboard cursor,
//! the preset sizes being typed, and the bookkeeping of solver questions.
//!
//! Solving happens elsewhere (in the browser, in a Web Worker that can only
//! be stopped by ending it). [`App::queries`] lists what the studio would
//! like to know, most important first, each with an id; [`App::answer`]
//! accepts an answer by that id whenever it arrives. An answer to a
//! question that is no longer wanted, or that was never asked, is ignored,
//! so late answers can never change what is shown for a newer position.
//!
//! The app never reads a clock. Every entry point that may depend on time
//! is preceded by [`App::set_clock`], and [`App::wake`] says when the
//! picture will change on its own (the bot's pause, a fading notice).

use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};

use crate::codec;
use crate::geom::{Rect, Vec2};
use crate::gesture::{Button, Gesture, Pointer};
use crate::model::NodeId;
use crate::model::Player;
use crate::presets::{Preset, SPACING};
use crate::query::{Answer, Answers, Query};
use crate::studio::{Mode, Opponent, Studio, Tool};
use crate::view::View;

/// Seconds a question runs before the page says that the solver is thinking.
pub const SLOW_SECONDS: f64 = 0.3;

/// What a key press asks of the page, beyond what the app did itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyEffect {
    /// The key means nothing here; let the browser have it.
    Ignored,
    /// Handled.
    Done,
    /// Save the board as a file (Ctrl+S).
    Save,
    /// Open a board file (Ctrl+O).
    Open,
}

/// The settings a page keeps between visits.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Settings {
    pub tool: String,
    pub opponent: String,
    pub bot_first: bool,
    pub analysis: bool,
    pub preset: String,
    pub sizes: HashMap<String, Vec<String>>,
}

#[derive(Clone, Debug, Default)]
struct PointerState {
    pos: Option<Vec2>,
    down: Vec<Button>,
    shift: bool,
    touch: bool,
}

pub struct App {
    pub studio: Studio,
    pub view: View,
    pub(crate) gesture: Gesture,
    pointer: PointerState,
    /// The dot the keyboard is on, and whether the keyboard was used last.
    pub(crate) focus: Option<NodeId>,
    pub(crate) keyboard: bool,
    /// A winning move pointed at in the panel, by its place in the list.
    pub(crate) preview: Option<usize>,
    pub(crate) answers: Answers,
    /// The questions wanted now, with their ids.
    pub(crate) issued: Vec<(u32, Query)>,
    next_id: u32,
    /// Questions the reader stopped; not asked again while they stay wanted.
    pub(crate) stopped: HashSet<Query>,
    /// Questions the solver failed on, with its message.
    pub(crate) failed: HashMap<Query, String>,
    /// The question the solver is on, and since when.
    pub(crate) running: Option<(u32, f64)>,
    /// The preset kind shown and the sizes typed for each kind.
    pub(crate) preset: &'static str,
    pub(crate) sizes: HashMap<&'static str, Vec<String>>,
}

impl Default for App {
    fn default() -> Self {
        Self::new(Preset::Rect(3, 4).board())
    }
}

impl App {
    pub fn new(board: crate::model::Board) -> Self {
        let mut studio = Studio::new(board);
        studio.opponent = Opponent::Human;
        let sizes = Preset::KINDS
            .iter()
            .map(|kind| {
                (
                    kind.key,
                    kind.sizes.iter().map(|(_, v)| v.to_string()).collect(),
                )
            })
            .collect();
        Self {
            studio,
            view: View::default(),
            gesture: Gesture::Idle,
            pointer: PointerState::default(),
            focus: None,
            keyboard: false,
            preview: None,
            answers: Answers::default(),
            issued: Vec::new(),
            next_id: 1,
            stopped: HashSet::new(),
            failed: HashMap::new(),
            running: None,
            preset: "rect",
            sizes,
        }
    }

    pub fn set_clock(&mut self, now: f64) {
        self.studio.set_clock(now);
    }

    // ------------------------------------------------------------------
    // Settings.

    pub fn settings(&self) -> Settings {
        Settings {
            tool: self.studio.tool.key().into(),
            opponent: match self.studio.opponent {
                Opponent::Human => "human".into(),
                Opponent::Bot => "bot".into(),
            },
            bot_first: self.studio.bot_side == Player::First,
            analysis: self.studio.analysis,
            preset: self.preset.into(),
            sizes: self
                .sizes
                .iter()
                .map(|(&k, v)| (k.to_string(), v.clone()))
                .collect(),
        }
    }

    /// Applies saved settings; anything unknown is left at its default.
    pub fn restore(&mut self, settings: &Settings) {
        if let Some(tool) = Tool::from_key(&settings.tool) {
            self.studio.tool = tool;
        }
        self.studio.opponent = if settings.opponent == "bot" {
            Opponent::Bot
        } else {
            Opponent::Human
        };
        self.studio.bot_side = if settings.bot_first {
            Player::First
        } else {
            Player::Second
        };
        self.studio.analysis = settings.analysis;
        if let Some(kind) = Preset::KINDS.iter().find(|k| k.key == settings.preset) {
            self.preset = kind.key;
        }
        for kind in Preset::KINDS {
            if let Some(values) = settings.sizes.get(kind.key)
                && values.len() == kind.sizes.len()
            {
                self.sizes.insert(kind.key, values.clone());
            }
        }
    }

    // ------------------------------------------------------------------
    // The board's size, the pointer and the camera.

    /// The board element is `width` × `height` pixels; `top` and `bottom`
    /// of them are covered by the status line and the buttons.
    pub fn resize(&mut self, width: f32, height: f32, top: f32, bottom: f32) {
        self.view.canvas = Rect::new(0.0, 0.0, width, height);
        self.view.insets = (top, bottom);
        self.settle();
    }

    /// Frames the board if that was asked for and the board has a size.
    fn settle(&mut self) {
        if self.studio.take_fit_request() && !self.view.fit(self.studio.board().bounds()) {
            self.studio.request_fit();
        }
        if self.focus.is_some_and(|id| !self.live(id)) {
            self.focus = None;
        }
        if self
            .preview
            .is_some_and(|i| i >= self.winning_moves().len())
        {
            self.preview = None;
        }
    }

    fn live(&self, id: NodeId) -> bool {
        self.studio.board().node(id).is_some() && self.studio.is_live(id)
    }

    fn step(&mut self, pressed: Option<Button>) {
        let pos = self.pointer.pos;
        let over = pos.is_some_and(|p| self.view.canvas.contains(p));
        let pointer = Pointer {
            pos,
            hovered: over,
            pressed: pressed.into_iter().collect(),
            down: self.pointer.down.clone(),
            shift: self.pointer.shift,
            touch: self.pointer.touch,
        };
        self.gesture
            .update(&pointer, &mut self.studio, &mut self.view);
        self.settle();
    }

    pub fn pointer_down(&mut self, pos: Vec2, button: Button, shift: bool, touch: bool) {
        self.keyboard = false;
        self.pointer = PointerState {
            pos: Some(pos),
            shift,
            touch,
            down: self.pointer.down.clone(),
        };
        if !self.pointer.down.contains(&button) {
            self.pointer.down.push(button);
        }
        self.step(Some(button));
    }

    pub fn pointer_move(&mut self, pos: Vec2, shift: bool, touch: bool) {
        self.pointer.pos = Some(pos);
        self.pointer.shift = shift;
        self.pointer.touch = touch;
        self.step(None);
    }

    pub fn pointer_up(&mut self, pos: Vec2, button: Button) {
        self.pointer.pos = Some(pos);
        self.pointer.down.retain(|&b| b != button);
        self.step(None);
    }

    /// The pointer left the board without a button held.
    pub fn pointer_leave(&mut self) {
        if self.pointer.down.is_empty() {
            self.pointer.pos = None;
        }
    }

    /// The browser took the pointer away, or a second finger came: whatever
    /// the first one started is undone.
    pub fn pointer_cancel(&mut self) {
        self.gesture.cancel(&mut self.studio);
        self.gesture = Gesture::Idle;
        self.pointer.down.clear();
        self.settle();
    }

    /// Zooms by `factor` about a screen point, as the wheel does.
    pub fn zoom(&mut self, at: Vec2, factor: f32) {
        self.view.zoom_at(at, factor);
    }

    /// Moves the view by a number of screen pixels.
    pub fn pan(&mut self, delta: Vec2) {
        self.view.pan(delta);
    }

    /// Zooms about the middle of the board, as the + and − buttons do.
    fn zoom_middle(&mut self, factor: f32) {
        let middle = self.view.canvas.center();
        self.view.zoom_at(middle, factor);
    }

    /// Frames the board now if a command asked for it.
    pub fn fit_if_asked(&mut self) {
        self.settle();
    }

    pub fn fit(&mut self) {
        self.studio.request_fit();
        self.settle();
    }

    pub fn is_dragging(&self) -> bool {
        !self.gesture.is_idle()
    }

    /// The pointer position while no button is held, for hover marks.
    pub(crate) fn hover_point(&self) -> Option<Vec2> {
        self.pointer
            .pos
            .filter(|_| self.pointer.down.is_empty() && !self.pointer.touch)
    }

    // ------------------------------------------------------------------
    // The keyboard.

    /// A key pressed on the page. `on_board` says the board has the focus,
    /// `on_button` that a button or link does (Enter and Space are theirs).
    pub fn key(
        &mut self,
        key: &str,
        ctrl: bool,
        shift: bool,
        alt: bool,
        on_board: bool,
        on_button: bool,
    ) -> KeyEffect {
        let key = if key.chars().count() == 1 {
            key.to_lowercase()
        } else {
            key.to_owned()
        };
        let edit = self.studio.mode() == Mode::Edit;
        let effect = KeyEffect::Done;
        if alt {
            return KeyEffect::Ignored;
        }
        if ctrl {
            match key.as_str() {
                "z" if shift => self.studio.redo(),
                "z" => self.studio.undo(),
                "y" => self.studio.redo(),
                "a" => self.studio.select_all(),
                "s" => return KeyEffect::Save,
                "o" => return KeyEffect::Open,
                _ => return KeyEffect::Ignored,
            }
            self.settle();
            return effect;
        }
        if let Some(direction) = arrow(&key) {
            if !on_board {
                return KeyEffect::Ignored;
            }
            self.keyboard = true;
            if shift && edit {
                self.nudge(direction);
            } else {
                self.move_focus(direction);
            }
            self.settle();
            return effect;
        }
        match key.as_str() {
            "Escape" => {
                if !self.gesture.cancel(&mut self.studio) {
                    if self.studio.is_hinting() {
                        self.studio.toggle_hint();
                    } else {
                        self.studio.clear_selection();
                    }
                }
                self.gesture = Gesture::Idle;
            }
            " " if on_board && self.focus.is_some() => {
                let id = self.focus.expect("checked");
                if edit {
                    self.studio.toggle_node(id);
                } else {
                    self.studio.click_node(id);
                }
            }
            "Enter" | " " if !on_button => {
                if !edit {
                    self.studio.take();
                } else if key == "Enter" {
                    self.studio.make_line_from_selection();
                } else {
                    return KeyEffect::Ignored;
                }
            }
            "l" if edit => {
                self.studio.make_line_from_selection();
            }
            "Delete" | "Backspace" | "x" if edit => match self.focus {
                Some(id) if on_board && self.studio.selection().is_empty() => {
                    self.studio.delete_node(id)
                }
                _ => self.studio.delete_selection(),
            },
            "n" if edit => self.add_dot_nearby(),
            "n" => self.studio.new_game(),
            "h" => self.toggle_hint(),
            "g" => self.toggle_reveal(),
            "a" => self.toggle_analysis(),
            "f" => self.fit(),
            "e" => self.set_mode(Mode::Edit),
            "p" => self.set_mode(Mode::Play),
            "+" | "=" => self.zoom_middle(1.25),
            "-" | "_" => self.zoom_middle(0.8),
            _ => return KeyEffect::Ignored,
        }
        self.settle();
        effect
    }

    /// The nearest dot in play roughly in `direction` (screen, y down) from
    /// the keyboard cursor, or the one nearest the middle of the view.
    fn move_focus(&mut self, direction: Vec2) {
        let board = self.studio.board();
        let screen = |id| self.view.to_screen(board.pos(id).expect("dots exist"));
        let candidates = board
            .nodes()
            .iter()
            .map(|n| n.id)
            .filter(|&id| self.live(id));
        let next = match self.focus.filter(|&id| self.live(id)) {
            None => {
                let middle = self.view.canvas.center();
                candidates.min_by(|&a, &b| {
                    screen(a)
                        .distance(middle)
                        .total_cmp(&screen(b).distance(middle))
                })
            }
            Some(from) => {
                let origin = screen(from);
                candidates
                    .filter(|&id| id != from)
                    .filter_map(|id| {
                        let d = screen(id) - origin;
                        let along = d.dot(direction);
                        let across = d.perp_dot(direction).abs();
                        (along > 0.0 && across <= along * 1.5).then_some((along + 2.0 * across, id))
                    })
                    .min_by(|a, b| a.0.total_cmp(&b.0))
                    .map(|(_, id)| id)
                    .or(Some(from))
            }
        };
        self.focus = next;
        if let Some(id) = next {
            self.keep_in_view(id);
        }
    }

    /// Pans so that dot `id` is not hidden at an edge.
    fn keep_in_view(&mut self, id: NodeId) {
        let Some(pos) = self.studio.board().pos(id) else {
            return;
        };
        let at = self.view.to_screen(pos);
        let canvas = self.view.canvas;
        let margin = 48.0;
        let (top, bottom) = self.view.insets;
        let push = |v: f32, lo: f32, hi: f32| {
            if v < lo {
                lo - v
            } else if v > hi {
                hi - v
            } else {
                0.0
            }
        };
        let dx = push(at.x, canvas.min.x + margin, canvas.max.x - margin);
        let dy = push(
            at.y,
            canvas.min.y + margin + top,
            canvas.max.y - margin - bottom,
        );
        self.view.pan(Vec2::new(dx, dy));
    }

    /// Moves the selected dots (or the one under the keyboard cursor) half
    /// a step, as one undoable edit.
    fn nudge(&mut self, direction: Vec2) {
        let ids = match (&self.studio.selection().nodes[..], self.focus) {
            ([], Some(id)) => vec![id],
            (ids, _) => ids.to_vec(),
        };
        if ids.is_empty() {
            return;
        }
        let step = Vec2::new(direction.x, -direction.y) * (SPACING / 2.0);
        let moves: Vec<(NodeId, Vec2)> = ids
            .iter()
            .filter_map(|&id| Some((id, self.studio.board().pos(id)? + step)))
            .collect();
        self.studio.begin_move();
        self.studio.move_nodes(moves);
    }

    /// Adds a dot beside the keyboard cursor (or in the middle of the view)
    /// and puts the cursor on it.
    pub fn add_dot_nearby(&mut self) {
        let board = self.studio.board();
        let mut pos = match self.focus.and_then(|id| board.pos(id)) {
            Some(pos) => pos + Vec2::X * SPACING,
            None => self.view.to_world(self.view.canvas.center()),
        };
        // Step right past dots already there.
        while board
            .nodes()
            .iter()
            .any(|node| node.pos.distance(pos) < SPACING / 2.0)
        {
            pos += Vec2::X * SPACING;
        }
        let id = self.studio.add_node(pos, false);
        self.focus = Some(id);
        self.keep_in_view(id);
    }

    // ------------------------------------------------------------------
    // Commands from the panel.

    pub fn set_mode(&mut self, mode: Mode) {
        if self.studio.mode() != mode {
            self.gesture.cancel(&mut self.studio);
            self.gesture = Gesture::Idle;
            self.studio.set_mode(mode);
            self.preview = None;
        }
    }

    pub fn toggle_reveal(&mut self) {
        self.studio.toggle_reveal();
        self.resume();
    }

    pub fn toggle_analysis(&mut self) {
        self.studio.toggle_analysis();
        self.resume();
    }

    pub fn toggle_hint(&mut self) {
        self.studio.toggle_hint();
        self.resume();
    }

    pub fn set_opponent(&mut self, opponent: Opponent) {
        if self.studio.opponent != opponent {
            self.studio.opponent = opponent;
            self.studio.new_game();
        }
    }

    pub fn set_bot_first(&mut self, first: bool) {
        let side = if first { Player::First } else { Player::Second };
        if self.studio.bot_side != side {
            self.studio.bot_side = side;
            self.studio.new_game();
        }
    }

    /// Shows the sizes of another kind of preset.
    pub fn choose_preset(&mut self, key: &str) {
        if let Some(kind) = Preset::KINDS.iter().find(|k| k.key == key) {
            self.preset = kind.key;
        }
    }

    /// Loads a preset of kind `key` with the sizes typed by the reader.
    pub fn load_preset(&mut self, key: &str, sizes: Vec<String>) -> bool {
        self.choose_preset(key);
        match Preset::parse(key, &sizes) {
            Ok(preset) => {
                self.sizes.insert(self.preset, sizes);
                self.studio.load_preset(preset);
                let board = self.studio.board();
                let text = format!(
                    "Loaded a board with {} and {}.",
                    crate::studio::count(board.nodes().len(), "dot"),
                    crate::studio::count(board.lines().len(), "line")
                );
                self.studio.info(text);
                self.settle();
                true
            }
            Err(error) => {
                self.studio.error(error, Vec::new());
                false
            }
        }
    }

    /// Points at the `index`th winning move in the panel, or at none.
    pub fn preview_move(&mut self, index: Option<usize>) {
        self.preview = index.filter(|&i| i < self.winning_moves().len());
    }

    /// Picks the `index`th winning move in the panel.
    pub fn pick_move(&mut self, index: usize) {
        if let Some(ids) = self.winning_moves().get(index).cloned() {
            self.studio.select_move(ids);
        }
    }

    /// The winning moves of the current position as dot ids, once known.
    pub(crate) fn winning_moves(&self) -> Vec<Vec<NodeId>> {
        let Some(indexed) = self.studio.position() else {
            return Vec::new();
        };
        if self.studio.mode() != Mode::Play || !self.studio.analysis {
            return Vec::new();
        }
        self.answers
            .winning_moves(&indexed.position)
            .map(|moves| moves.iter().map(|&take| indexed.ids_of(take)).collect())
            .unwrap_or_default()
    }

    // ------------------------------------------------------------------
    // Links and files.

    pub fn link(&self) -> String {
        codec::encode(self.studio.board())
    }

    /// Opens a board from a link. With `replace` it replaces the board as an
    /// edit that can be undone, with a notice; without (at start-up) it
    /// quietly becomes the board.
    pub fn open_link(&mut self, text: &str, replace: bool) -> bool {
        match codec::decode(text) {
            Ok(board) if replace => {
                self.studio
                    .open_board(board, "Opened the board from the link.");
                self.settle();
                true
            }
            Ok(board) => {
                let (opponent, side, analysis, tool) = (
                    self.studio.opponent,
                    self.studio.bot_side,
                    self.studio.analysis,
                    self.studio.tool,
                );
                self.studio = Studio::new(board);
                self.studio.opponent = opponent;
                self.studio.bot_side = side;
                self.studio.analysis = analysis;
                self.studio.tool = tool;
                self.settle();
                true
            }
            Err(error) => {
                self.studio.error(error, Vec::new());
                false
            }
        }
    }

    pub fn file(&self) -> String {
        self.studio.file_json()
    }

    /// Says how sharing went: `"copied"` (the link is on the clipboard),
    /// `"shown"` (copying was refused, the link is shown to copy by hand)
    /// or `"saved"` (the board was offered as a file).
    pub fn shared(&mut self, how: &str) {
        let text = match how {
            "copied" => "The link to this board is copied. Whoever opens it gets this board.",
            "shown" => "Copying is blocked here, so the link is shown below to copy by hand.",
            "saved" => {
                "The board is saved as a file. Open it again with Ctrl+O or the Open button."
            }
            _ => return,
        };
        self.studio.info(text);
    }

    pub fn open_file(&mut self, name: &str, json: &str) -> bool {
        let opened = self.studio.open_file(name, json);
        self.settle();
        opened
    }

    // ------------------------------------------------------------------
    // Time and the bot.

    /// Lets the bot move once its pause is over and its move is known.
    /// Returns whether anything changed.
    pub fn tick(&mut self) -> bool {
        let moved = self.studio.bot_step(&self.answers, false);
        if moved {
            self.settle();
        }
        moved
    }

    /// The bot moves at once with what is known.
    pub fn move_now(&mut self) {
        self.studio.bot_step(&self.answers, true);
        self.settle();
    }

    /// Seconds until the picture changes on its own, if it will.
    pub fn wake(&self) -> Option<f64> {
        let now = self.studio.clock();
        let mut times = Vec::new();
        if let Some(wait) = self.studio.bot_wait()
            && let Some(indexed) = self.studio.position()
            && self.answers.winning(&indexed.position).is_some()
        {
            times.push(wait);
        }
        if let Some(notice) = self.studio.last_notice() {
            for end in [crate::studio::FLASH_SECONDS, crate::studio::NOTICE_SECONDS] {
                let left = notice.since + end - now;
                if left > 0.0 {
                    times.push(left);
                }
            }
        }
        if let Some((id, since)) = self.running
            && self.issued.iter().any(|(i, _)| *i == id)
        {
            let slow = since + SLOW_SECONDS - now;
            // Once slow, the elapsed time is shown in tenths of a second.
            times.push(if slow > 0.0 { slow } else { 0.1 });
        }
        times.into_iter().reduce(f64::min)
    }

    // ------------------------------------------------------------------
    // Questions for the solver.

    /// What the solver should answer now, most important first, each with
    /// an id that stays the same while the question stays wanted. Answered
    /// and stopped questions are left out.
    pub fn queries(&mut self) -> Vec<(u32, Query)> {
        let wanted: Vec<Query> = self
            .studio
            .demand()
            .into_iter()
            .filter(|q| !self.answers.is_answered(q) && !self.failed.contains_key(q))
            .collect();
        self.stopped.retain(|q| wanted.contains(q));
        let mut issued = Vec::with_capacity(wanted.len());
        for query in wanted {
            let id = match self.issued.iter().find(|(_, q)| *q == query) {
                Some(&(id, _)) => id,
                None => {
                    self.next_id += 1;
                    self.next_id
                }
            };
            issued.push((id, query));
        }
        self.issued = issued;
        self.issued
            .iter()
            .filter(|(_, q)| !self.stopped.contains(q))
            .cloned()
            .collect()
    }

    /// Accepts the answer to question `id`. Returns false, and changes
    /// nothing, when that question is not wanted any more (or never was)
    /// or the answer does not fit it.
    pub fn answer(&mut self, id: u32, answer: Answer) -> bool {
        let Some((_, query)) = self.issued.iter().find(|(i, _)| *i == id) else {
            return false;
        };
        let query = query.clone();
        // The state may have moved on since the questions were last listed.
        if !self.studio.demand().contains(&query) || !self.answers.insert(&query, answer) {
            return false;
        }
        if self.running.is_some_and(|(r, _)| r == id) {
            self.running = None;
        }
        self.settle();
        true
    }

    /// The solver could not answer question `id`.
    pub fn fail(&mut self, id: u32, message: &str) -> bool {
        let Some((_, query)) = self.issued.iter().find(|(i, _)| *i == id) else {
            return false;
        };
        self.failed.insert(query.clone(), message.to_owned());
        if self.running.is_some_and(|(r, _)| r == id) {
            self.running = None;
        }
        true
    }

    /// The solver is now on question `id` (since `since`), or idle.
    pub fn solving(&mut self, id: Option<u32>, since: f64) {
        self.running = id.map(|id| (id, since));
    }

    /// Stops solving: everything wanted now stays unanswered until
    /// [`App::resume`] or until it is no longer wanted.
    pub fn stop(&mut self) {
        self.stopped
            .extend(self.issued.iter().map(|(_, q)| q.clone()));
        self.running = None;
    }

    pub fn resume(&mut self) {
        self.stopped.clear();
    }

    /// Whether a wanted question waits because the reader stopped it.
    pub(crate) fn is_paused(&self) -> bool {
        self.studio
            .demand()
            .iter()
            .any(|q| self.stopped.contains(q) && !self.answers.is_answered(q))
    }
}

fn arrow(key: &str) -> Option<Vec2> {
    Some(match key {
        "ArrowRight" => Vec2::X,
        "ArrowLeft" => -Vec2::X,
        "ArrowDown" => Vec2::Y,
        "ArrowUp" => -Vec2::Y,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::query::solve;
    use std::sync::atomic::AtomicBool;
    use taking_game::Evaluator;

    /// What the worker does, at once: answers every query in order.
    fn answer_everything(app: &mut App, evaluator: &Evaluator) {
        let run = AtomicBool::new(false);
        loop {
            let queries = app.queries();
            if queries.is_empty() {
                break;
            }
            for (id, query) in queries {
                let answer = solve(evaluator, &query, &run).unwrap();
                assert!(app.answer(id, answer));
            }
        }
    }

    fn app() -> App {
        let mut app = App::default();
        app.resize(800.0, 600.0, 0.0, 0.0);
        app
    }

    fn screen(app: &App, id: NodeId) -> Vec2 {
        app.view.to_screen(app.studio.board().pos(id).unwrap())
    }

    fn click(app: &mut App, at: Vec2) {
        app.pointer_down(at, Button::Primary, false, false);
        app.pointer_up(at, Button::Primary);
    }

    #[test]
    fn answers_come_back_late_out_of_order_or_never() {
        let evaluator = Evaluator::with_threads(1);
        let mut app = app();
        assert!(app.queries().is_empty(), "nothing is asked unasked");
        app.toggle_analysis();
        app.set_mode(Mode::Play);
        let queries = app.queries();
        assert_eq!(queries.len(), 2);
        // Ids stay while the questions stay wanted.
        assert_eq!(app.queries(), queries);
        let run = AtomicBool::new(false);
        let answers: Vec<(u32, Answer)> = queries
            .iter()
            .map(|(id, q)| (*id, solve(&evaluator, q, &run).unwrap()))
            .collect();
        // The second answer arrives first.
        assert!(app.answer(answers[1].0, answers[1].1.clone()));
        assert_eq!(app.queries().len(), 1);
        // An answer of the wrong kind is refused.
        assert!(!app.answer(answers[0].0, answers[1].1.clone()));
        assert!(app.answer(answers[0].0, answers[0].1.clone()));
        assert!(app.queries().is_empty());

        // Pick a dot: a new question; then pick another before the answer
        // comes, so the first answer is stale and ignored.
        let first = app.studio.board().nodes()[0].id;
        let at = screen(&app, first);
        click(&mut app, at);
        let queries = app.queries();
        let [(stale, query)] = &queries[..] else {
            panic!("one question about the pick")
        };
        let stale_answer = solve(&evaluator, query, &run).unwrap();
        click(&mut app, at);
        assert!(app.queries().is_empty());
        assert!(!app.answer(*stale, stale_answer));
        assert!(!app.answer(9999, Answer::Nimber(0)));
        // A question that is never answered stays wanted, with its id.
        click(&mut app, at);
        let again = app.queries();
        assert_eq!(again.len(), 1);
        assert_ne!(again[0].0, *stale);
        assert_eq!(app.queries(), again);
    }

    #[test]
    fn a_late_answer_cannot_make_the_bot_play_on_another_position() {
        let evaluator = Evaluator::with_threads(1);
        let mut app = app();
        app.set_opponent(Opponent::Bot);
        app.set_bot_first(true);
        app.set_mode(Mode::Play);
        app.set_clock(0.0);
        let queries = app.queries();
        let [(id, query)] = &queries[..] else {
            panic!("the bot asks for its move")
        };
        let (id, answer) = (
            *id,
            solve(&evaluator, query, &AtomicBool::new(false)).unwrap(),
        );
        // The reader goes back to edit a dot away before the answer comes.
        app.set_mode(Mode::Edit);
        app.studio.delete_node(app.studio.board().nodes()[0].id);
        app.set_mode(Mode::Play);
        assert!(!app.answer(id, answer));
        app.set_clock(5.0);
        assert!(!app.tick(), "the bot still waits for its own answer");
        assert!(app.wake().is_none());
        answer_everything(&mut app, &evaluator);
        assert_eq!(app.wake(), Some(0.0));
        assert!(app.tick());
        assert_eq!(app.studio.game().history().len(), 1);
    }

    #[test]
    fn the_bot_waits_for_its_pause_and_stop_leaves_questions_unasked() {
        let mut app = App::new(Preset::Rect(6, 7).board());
        app.set_opponent(Opponent::Bot);
        app.set_bot_first(true);
        app.set_clock(1.0);
        app.set_mode(Mode::Play);
        let queries = app.queries();
        assert_eq!(queries.len(), 1);
        app.solving(Some(queries[0].0), 1.0);
        app.set_clock(1.2);
        assert!(
            (app.wake().unwrap() - 0.1).abs() < 1e-9,
            "the thinking line appears at 0.3 s"
        );
        app.stop();
        assert!(app.queries().is_empty());
        assert!(app.is_paused());
        app.set_clock(9.0);
        assert!(!app.tick());
        // Move now plays the smallest move at once.
        app.move_now();
        assert_eq!(app.studio.game().history()[0].len(), 1);
        // Stopped questions are forgotten once no longer wanted.
        assert!(!app.is_paused());
        app.set_opponent(Opponent::Human);
        app.toggle_reveal();
        assert_eq!(app.queries().len(), 1);
    }

    #[test]
    fn a_failed_question_is_not_asked_again() {
        let mut app = app();
        app.toggle_reveal();
        let [(id, _)] = app.queries()[..] else {
            panic!("one question")
        };
        assert!(app.fail(id, "out of memory"));
        assert!(app.queries().is_empty());
        assert!(!app.fail(id, "again"));
    }

    #[test]
    fn keys_follow_the_studio() {
        let mut app = app();
        let n = app.studio.board().nodes().len();
        assert_eq!(
            app.key("n", false, false, false, true, false),
            KeyEffect::Done
        );
        assert_eq!(app.studio.board().nodes().len(), n + 1);
        assert_eq!(
            app.key("z", true, false, false, false, false),
            KeyEffect::Done
        );
        assert_eq!(app.studio.board().nodes().len(), n);
        assert_eq!(
            app.key("s", true, false, false, false, false),
            KeyEffect::Save
        );
        assert_eq!(
            app.key("o", true, false, false, false, false),
            KeyEffect::Open
        );
        assert_eq!(
            app.key("q", false, false, false, false, false),
            KeyEffect::Ignored
        );
        // The keyboard cursor walks between dots; Space picks; Delete deletes.
        app.key("ArrowRight", false, false, false, true, false);
        let start = app.focus.unwrap();
        app.key("ArrowRight", false, false, false, true, false);
        let next = app.focus.unwrap();
        assert_ne!(start, next);
        assert!(screen(&app, next).x > screen(&app, start).x);
        app.key(" ", false, false, false, true, false);
        assert_eq!(app.studio.selection().nodes, [next]);
        // Shift+arrow moves the picked dot half a step, undoably.
        let before = screen(&app, next);
        app.key("ArrowUp", false, true, false, true, false);
        assert!(screen(&app, next).y < before.y);
        app.key("z", true, false, false, false, false);
        assert_eq!(screen(&app, next), before);
        app.key("Escape", false, false, false, true, false);
        assert!(app.studio.selection().is_empty());
        app.key("Delete", false, false, false, true, false);
        assert!(app.studio.board().node(next).is_none());
        assert!(app.focus.is_none());
        // E and P switch modes; Enter on a button is the button's.
        app.key("p", false, false, false, false, false);
        assert_eq!(app.studio.mode(), Mode::Play);
        assert_eq!(
            app.key("Enter", false, false, false, false, true),
            KeyEffect::Ignored
        );
        app.key("e", false, false, false, false, false);
        assert_eq!(app.studio.mode(), Mode::Edit);
    }

    #[test]
    fn settings_and_links_survive_a_reload() {
        let mut app = app();
        app.studio.tool = Tool::Erase;
        app.toggle_analysis();
        app.set_opponent(Opponent::Bot);
        assert!(!app.load_preset("triangle", vec!["0".into()]));
        assert!(app.studio.notice().unwrap().error);
        assert!(app.load_preset("triangle", vec!["5".into()]));
        let link = app.link();
        let settings = serde_json::to_string(&app.settings()).unwrap();

        let mut fresh = App::default();
        fresh.restore(&serde_json::from_str(&settings).unwrap());
        assert!(fresh.open_link(&link, false));
        assert_eq!(fresh.settings(), app.settings());
        assert_eq!(fresh.studio.board().nodes().len(), 15);
        assert!(!fresh.studio.can_undo());
        // Opening a link later is an undoable edit.
        assert!(fresh.open_link(&App::default().link(), true));
        assert!(fresh.studio.can_undo());
        assert!(!fresh.open_link("2.xyz", true));
        // Unknown settings are ignored.
        fresh.restore(
            &serde_json::from_str(r#"{"tool": "hammer", "sizes": {"rect": ["9"]}}"#).unwrap(),
        );
        assert_eq!(fresh.studio.tool, Tool::Erase);
        assert_eq!(fresh.sizes["rect"], ["3", "4"]);
    }
}
