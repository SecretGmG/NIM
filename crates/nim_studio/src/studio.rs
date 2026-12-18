//! The whole state of the app as plain data, and every command on it.
//!
//! [`Studio`] owns the board, its edit history, the game being played, the
//! selection and the analysis settings. The pointer gestures, the keyboard
//! and the panel all act through its methods; it knows nothing about
//! rendering or input devices, so its behaviour is tested directly.
//!
//! It never reads a clock: [`Studio::set_clock`] tells it the time, which
//! the bot's pause before moving and fading notices are measured against.

use std::collections::HashSet;

use taking_game::{Nodes, Position};

use crate::geom::Vec2;
use crate::model::{
    Board, BoardFile, Game, Indexed, MoveError, NodeId, Player, TooManyNodes, align_move,
    twin_classes,
};
use crate::presets::Preset;
use crate::query::{Answers, Query};

/// The radius of a dot, in world units (neighbouring dots of a preset are
/// [`SPACING`](crate::presets::SPACING) = 80 apart).
pub const NODE_RADIUS: f32 = 18.0;
/// The width of a line's stroke, in world units.
pub const LINE_WIDTH: f32 = 12.0;
/// Seconds the bot waits before moving, so its moves can be followed.
pub const BOT_DELAY: f64 = 0.5;
/// Seconds a notice stays on screen.
pub const NOTICE_SECONDS: f64 = 4.0;
/// Seconds the dots of a refused command flash.
pub const FLASH_SECONDS: f64 = 0.8;
const HISTORY_LIMIT: usize = 200;
const TOO_BIG: &str = "This board has too many dots for the solver.";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Mode {
    #[default]
    Edit,
    Play,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Opponent {
    Human,
    Bot,
}

/// What a press with the primary button (or a finger) does in the editor.
/// The mouse also has Shift and the right button; a phone has only these.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Tool {
    /// Tap empty space for a dot; drag a dot to move it, empty space to
    /// pick dots in a box. What a mouse does.
    #[default]
    Dot,
    /// Drag from a dot across others to draw a line through them.
    Line,
    /// Drag dots to move them; drag empty space to move the view.
    Move,
    /// Tap a dot or a line to delete it.
    Erase,
}

impl Tool {
    pub const ALL: [Tool; 4] = [Tool::Dot, Tool::Line, Tool::Move, Tool::Erase];

    pub fn key(self) -> &'static str {
        match self {
            Tool::Dot => "dot",
            Tool::Line => "line",
            Tool::Move => "move",
            Tool::Erase => "erase",
        }
    }

    pub fn from_key(key: &str) -> Option<Tool> {
        Tool::ALL.into_iter().find(|tool| tool.key() == key)
    }

    pub fn help(self) -> &'static str {
        match self {
            Tool::Dot => {
                "Tap empty space to add a dot, and tap a dot or a line to pick it. Drag a dot to move it, or drag across empty space to pick the dots inside a box."
            }
            Tool::Line => {
                "Drag from a dot across others to draw a line through them, or pick dots and press Make line."
            }
            Tool::Move => {
                "Drag dots to move them; a picked dot takes the other picked dots along. Drag empty space to move the view."
            }
            Tool::Erase => "Tap a dot or a line to delete it.",
        }
    }
}

/// Selected nodes in selection order and, in the editor, a selected line.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Selection {
    pub nodes: Vec<NodeId>,
    pub line: Option<usize>,
}

impl Selection {
    pub fn contains(&self, id: NodeId) -> bool {
        self.nodes.contains(&id)
    }

    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty() && self.line.is_none()
    }
}

/// What lies under a point of the board.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hit {
    Node(NodeId),
    Line(usize),
    Empty,
}

/// A short message for the user, optionally flashing some nodes.
#[derive(Clone, Debug)]
pub struct Notice {
    pub text: String,
    pub error: bool,
    pub since: f64,
    pub flash: Vec<NodeId>,
}

/// What a requested hint shows.
#[derive(Clone, Debug, PartialEq)]
pub enum Hint {
    /// The solver is still looking.
    Searching,
    /// Every move loses against perfect play.
    NoWinningMove,
    /// A winning move, aligned with the selection where possible; `extends`
    /// says whether it contains the whole selection.
    Move { nodes: Vec<NodeId>, extends: bool },
}

pub struct Studio {
    mode: Mode,
    /// What the primary button does in the editor.
    pub tool: Tool,
    board: Board,
    undo: Vec<Board>,
    redo: Vec<Board>,
    game: Game,
    /// The board topology the game is played on.
    game_topology: u64,
    selection: Selection,
    pub opponent: Opponent,
    /// The side the bot plays when the opponent is the bot.
    pub bot_side: Player,
    /// Live analysis: keep the nimber (and in play, every move) evaluated.
    pub analysis: bool,
    /// The position whose nimber the user asked to see.
    reveal: Option<Position>,
    /// The position whose winning move the user asked to see.
    hint: Option<Position>,
    notice: Option<Notice>,
    /// Seconds since startup, set every frame.
    clock: f64,
    /// When the current turn began, for the bot delay.
    turn_started: f64,
    /// Set when the camera should frame the board.
    fit_requested: bool,
    /// The position on the nodes in play, and the board topology and (in
    /// play) game revision it was computed for.
    position: Result<Indexed, TooManyNodes>,
    position_key: (u64, Option<u64>),
}

impl Default for Studio {
    fn default() -> Self {
        Self::new(Preset::Rect(3, 4).board())
    }
}

impl Studio {
    pub fn new(board: Board) -> Self {
        Self {
            mode: Mode::Edit,
            tool: Tool::Dot,
            position: board.indexed(|_| true),
            position_key: (board.topology(), None),
            board,
            undo: Vec::new(),
            redo: Vec::new(),
            game: Game::default(),
            game_topology: 0,
            selection: Selection::default(),
            opponent: Opponent::Bot,
            bot_side: Player::Second,
            analysis: false,
            reveal: None,
            hint: None,
            notice: None,
            clock: 0.0,
            turn_started: 0.0,
            fit_requested: true,
        }
    }

    // ------------------------------------------------------------------
    // Reading the state.

    pub fn mode(&self) -> Mode {
        self.mode
    }

    pub fn board(&self) -> &Board {
        &self.board
    }

    pub fn game(&self) -> &Game {
        &self.game
    }

    pub fn selection(&self) -> &Selection {
        &self.selection
    }

    /// Whether a node is in play: every node in the editor, the untaken
    /// ones in a game.
    pub fn is_live(&self, id: NodeId) -> bool {
        self.mode == Mode::Edit || !self.game.is_taken(id)
    }

    /// The position on the nodes in play, unless the solver cannot hold it.
    pub fn position(&self) -> Option<&Indexed> {
        self.position.as_ref().ok()
    }

    pub fn position_error(&self) -> Option<TooManyNodes> {
        self.position.as_ref().err().copied()
    }

    /// The 1-based number shown for a node.
    pub fn label(&self, id: NodeId) -> Option<usize> {
        self.board
            .nodes()
            .iter()
            .position(|node| node.id == id)
            .map(|i| i + 1)
    }

    /// Nodes as "#k", in increasing order.
    pub fn labels(&self, ids: &[NodeId]) -> String {
        let mut numbers: Vec<usize> = ids.iter().filter_map(|&id| self.label(id)).collect();
        numbers.sort_unstable();
        numbers
            .iter()
            .map(|n| format!("#{n}"))
            .collect::<Vec<_>>()
            .join(" ")
    }

    /// What lies at `world` for a view showing `scale` world units per
    /// pixel. Nodes win over lines; in the editor only a line's outline
    /// counts, so nodes can be added inside two-dimensional lines.
    pub fn hit(&self, world: Vec2, scale: f32) -> Hit {
        self.hit_within(world, scale, 8.0)
    }

    /// Like [`Studio::hit`], with dots reaching at least `pixels` screen
    /// pixels from their centre (more for a finger than for a mouse).
    pub fn hit_within(&self, world: Vec2, scale: f32, pixels: f32) -> Hit {
        let live = |id| self.is_live(id);
        if let Some(id) = self
            .board
            .node_at(world, NODE_RADIUS.max(pixels * scale), live)
        {
            return Hit::Node(id);
        }
        let tolerance = LINE_WIDTH / 2.0 + 0.75 * pixels * scale;
        let interior = self.mode == Mode::Play;
        match self.board.line_at(world, tolerance, live, interior) {
            Some(line) => Hit::Line(line),
            None => Hit::Empty,
        }
    }

    /// The time as last set.
    pub fn clock(&self) -> f64 {
        self.clock
    }

    /// When the current turn began, for the bot's pause.
    pub fn turn_started(&self) -> f64 {
        self.turn_started
    }

    /// The last notice, even once it has faded, for its timing.
    pub fn last_notice(&self) -> Option<&Notice> {
        self.notice.as_ref()
    }

    pub fn notice(&self) -> Option<&Notice> {
        self.notice
            .as_ref()
            .filter(|notice| self.clock - notice.since < NOTICE_SECONDS)
    }

    pub fn is_flashing(&self, id: NodeId) -> bool {
        self.notice.as_ref().is_some_and(|notice| {
            self.clock - notice.since < FLASH_SECONDS && notice.flash.contains(&id)
        })
    }

    /// Takes the request to frame the board, if there is one.
    pub fn take_fit_request(&mut self) -> bool {
        std::mem::take(&mut self.fit_requested)
    }

    pub fn request_fit(&mut self) {
        self.fit_requested = true;
    }

    // ------------------------------------------------------------------
    // Bookkeeping.

    /// Advances the clock to `seconds` since startup.
    pub fn set_clock(&mut self, seconds: f64) {
        self.clock = seconds;
    }

    pub fn info(&mut self, text: impl Into<String>) {
        self.notify(text.into(), false, Vec::new());
    }

    pub fn error(&mut self, text: impl Into<String>, flash: Vec<NodeId>) {
        self.notify(text.into(), true, flash);
    }

    fn notify(&mut self, text: String, error: bool, flash: Vec<NodeId>) {
        self.notice = Some(Notice {
            text,
            error,
            since: self.clock,
            flash,
        });
    }

    /// Recomputes the position if the nodes in play changed, and forgets
    /// requests made for other positions.
    fn refresh(&mut self) {
        let revision = (self.mode == Mode::Play).then(|| self.game.revision());
        let key = (self.board.topology(), revision);
        if key != self.position_key {
            self.position_key = key;
            self.position = self.board.indexed(|id| self.is_live(id));
            // Line indices may refer to other lines now.
            if self
                .selection
                .line
                .is_some_and(|line| line >= self.board.lines().len())
            {
                self.selection.line = None;
            }
        }
        let current = self.position.as_ref().ok().map(|indexed| &indexed.position);
        if self.reveal.as_ref() != current {
            self.reveal = None;
        }
        if self.hint.as_ref() != current {
            self.hint = None;
        }
    }

    fn checkpoint(&mut self) {
        if self.undo.len() == HISTORY_LIMIT {
            self.undo.remove(0);
        }
        self.undo.push(self.board.clone());
        self.redo.clear();
    }

    /// Replaces the board, keeping the old one for undo. A new board is
    /// always edited first: the game belongs to the old one.
    fn replace_board(&mut self, board: Board) {
        self.set_mode(Mode::Edit);
        self.checkpoint();
        self.board = board;
        self.selection = Selection::default();
        self.fit_requested = true;
        self.refresh();
    }

    // ------------------------------------------------------------------
    // Commands shared by both modes.

    pub fn set_mode(&mut self, mode: Mode) {
        if self.mode == mode {
            return;
        }
        self.mode = mode;
        self.selection = Selection::default();
        self.hint = None;
        // Resume the game unless the board changed or the game is over.
        if mode == Mode::Play
            && (self.game_topology != self.board.topology()
                || self.game.winner(&self.board).is_some())
        {
            self.game = Game::default();
            self.game_topology = self.board.topology();
        }
        self.turn_started = self.clock;
        self.refresh();
    }

    pub fn clear_selection(&mut self) {
        self.selection = Selection::default();
    }

    pub fn can_undo(&self) -> bool {
        match self.mode {
            Mode::Edit => !self.undo.is_empty(),
            Mode::Play => self.game.can_undo(),
        }
    }

    pub fn can_redo(&self) -> bool {
        match self.mode {
            Mode::Edit => !self.redo.is_empty(),
            Mode::Play => self.game.can_redo(),
        }
    }

    pub fn undo(&mut self) {
        self.step(true);
    }

    pub fn redo(&mut self) {
        self.step(false);
    }

    fn step(&mut self, undo: bool) {
        let stepped = match self.mode {
            Mode::Edit => {
                let (from, to) = if undo {
                    (&mut self.undo, &mut self.redo)
                } else {
                    (&mut self.redo, &mut self.undo)
                };
                from.pop()
                    .map(|board| to.push(std::mem::replace(&mut self.board, board)))
                    .is_some()
            }
            Mode::Play => {
                let step = |game: &mut Game| if undo { game.undo() } else { game.redo() };
                let stepped = step(&mut self.game);
                // Against the bot, step on to the next turn of the human.
                while stepped
                    && self.opponent == Opponent::Bot
                    && self.game.to_move() == self.bot_side
                    && self.game.winner(&self.board).is_none()
                    && step(&mut self.game)
                {}
                self.turn_started = self.clock;
                stepped
            }
        };
        if stepped {
            self.selection = Selection::default();
            self.refresh();
        } else {
            self.info(if undo {
                "There is nothing to undo."
            } else {
                "There is nothing to redo."
            });
        }
    }

    /// Shows or hides the nimber of the current position. It hides itself
    /// once the position changes, so it never gives away anything unasked.
    pub fn toggle_reveal(&mut self) {
        self.reveal = self.toggled(self.reveal.is_some());
    }

    /// What a request for the current position becomes when toggled from
    /// `shown`.
    fn toggled(&mut self, shown: bool) -> Option<Position> {
        match self.position() {
            Some(_) if shown => None,
            Some(indexed) => Some(indexed.position.clone()),
            None => {
                self.error(TOO_BIG, Vec::new());
                None
            }
        }
    }

    /// Whether the nimber of the current position should be shown.
    pub fn shows_nimber(&self) -> bool {
        self.analysis || self.reveal.is_some()
    }

    pub fn toggle_analysis(&mut self) {
        self.analysis = !self.analysis;
    }

    /// Whether the reader asked to see the nimber of this position once.
    pub fn is_revealing(&self) -> bool {
        self.reveal.is_some()
    }

    // ------------------------------------------------------------------
    // Editing.

    pub fn add_node(&mut self, pos: Vec2, select: bool) -> NodeId {
        self.checkpoint();
        let id = self.board.add_node(pos);
        if select {
            self.selection.nodes.push(id);
        }
        self.refresh();
        id
    }

    pub fn toggle_node(&mut self, id: NodeId) {
        let nodes = &mut self.selection.nodes;
        match nodes.iter().position(|&other| other == id) {
            Some(i) => {
                nodes.remove(i);
            }
            None => nodes.push(id),
        }
    }

    pub fn toggle_line(&mut self, line: usize) {
        self.selection.line = (self.selection.line != Some(line)).then_some(line);
    }

    /// Replaces the selected nodes.
    pub fn select_nodes(&mut self, nodes: Vec<NodeId>) {
        self.selection.nodes = nodes;
    }

    /// The nodes in play among `ids`.
    fn live(&self, ids: impl IntoIterator<Item = NodeId>) -> Vec<NodeId> {
        ids.into_iter().filter(|&id| self.is_live(id)).collect()
    }

    pub fn select_all(&mut self) {
        let live = self.live(self.board.nodes().iter().map(|node| node.id));
        match self.mode {
            Mode::Edit => self.selection.nodes = live,
            Mode::Play => self.select_move(live),
        }
    }

    /// Makes a line through `nodes` and selects it.
    pub fn make_line(&mut self, nodes: &[NodeId]) -> bool {
        let mut next = self.board.clone();
        match next.add_line(nodes.iter().copied()) {
            Ok(line) => {
                self.checkpoint();
                self.board = next;
                self.selection = Selection {
                    nodes: Vec::new(),
                    line: Some(line),
                };
                self.refresh();
                true
            }
            Err(error) => {
                self.error(
                    format!("There can be no line here: {error}."),
                    nodes.to_vec(),
                );
                false
            }
        }
    }

    pub fn make_line_from_selection(&mut self) -> bool {
        if self.selection.nodes.len() < 2 {
            self.info("Pick at least two dots, then make a line through them.");
            return false;
        }
        let nodes = self.selection.nodes.clone();
        self.make_line(&nodes)
    }

    pub fn delete_selection(&mut self) {
        if self.selection.is_empty() {
            self.info("Pick dots or a line to delete.");
            return;
        }
        self.checkpoint();
        // Remove the line first: removing nodes renumbers lines.
        if let Some(line) = self.selection.line {
            self.board.remove_line(line);
        }
        self.board.remove_nodes(&self.selection.nodes);
        self.selection = Selection::default();
        self.refresh();
    }

    pub fn delete_node(&mut self, id: NodeId) {
        if self.board.node(id).is_none() {
            return;
        }
        self.checkpoint();
        self.board.remove_nodes(&[id]);
        self.selection.nodes.retain(|&node| node != id);
        // Shrinking lines can merge or renumber them.
        self.selection.line = None;
        self.refresh();
    }

    pub fn delete_line(&mut self, line: usize) {
        if line >= self.board.lines().len() {
            return;
        }
        self.checkpoint();
        self.board.remove_line(line);
        self.selection.line = match self.selection.line {
            Some(selected) if selected == line => None,
            Some(selected) if selected > line => Some(selected - 1),
            other => other,
        };
        self.refresh();
    }

    /// Records the board before a drag moves nodes.
    pub fn begin_move(&mut self) {
        self.checkpoint();
    }

    /// Moves nodes during a drag; positions are not part of the game, so
    /// nothing needs recomputing.
    pub fn move_nodes(&mut self, moves: impl IntoIterator<Item = (NodeId, Vec2)>) {
        for (id, pos) in moves {
            self.board.move_node(id, pos);
        }
    }

    /// Puts the nodes of a cancelled drag back.
    pub fn cancel_move(&mut self) {
        if let Some(board) = self.undo.pop() {
            self.board = board;
        }
    }

    pub fn clear_board(&mut self) {
        if !self.board.is_empty() {
            self.replace_board(Board::default());
        }
    }

    pub fn load_preset(&mut self, preset: Preset) {
        self.replace_board(preset.board());
    }

    /// Replaces the board with another one, such as a board opened from a
    /// link, and says so.
    pub fn open_board(&mut self, board: Board, notice: impl Into<String>) {
        self.replace_board(board);
        self.info(notice);
    }

    /// The board in the file format (see [`BoardFile`]), as JSON.
    pub fn file_json(&self) -> String {
        serde_json::to_string_pretty(&self.board.to_file()).expect("boards serialise")
    }

    /// Opens a board file's text; `name` is only used in the notice.
    pub fn open_file(&mut self, name: &str, json: &str) -> bool {
        match serde_json::from_str::<BoardFile>(json) {
            Ok(file) => {
                let board = Board::from_file(&file);
                let (dots, lines) = (board.nodes().len(), board.lines().len());
                self.open_board(
                    board,
                    format!(
                        "Opened {name}, a board with {} and {}.",
                        count(dots, "dot"),
                        count(lines, "line")
                    ),
                );
                true
            }
            Err(error) => {
                self.error(
                    format!("{name} does not hold a board in the studio's format: {error}."),
                    Vec::new(),
                );
                false
            }
        }
    }

    // ------------------------------------------------------------------
    // Playing.

    pub fn winner(&self) -> Option<Player> {
        match self.mode {
            Mode::Edit => None,
            Mode::Play => self.game.winner(&self.board),
        }
    }

    pub fn is_bot(&self, player: Player) -> bool {
        self.opponent == Opponent::Bot && player == self.bot_side
    }

    /// Whether the bot is to move in an unfinished game.
    pub fn is_bot_turn(&self) -> bool {
        self.mode == Mode::Play
            && self.is_bot(self.game.to_move())
            && self.winner().is_none()
            && !self.board.is_empty()
    }

    /// Whether the user may select nodes: always in the editor, on their
    /// own turn in an unfinished game.
    pub fn can_select(&self) -> bool {
        match self.mode {
            Mode::Edit => true,
            Mode::Play => !self.is_bot_turn() && self.winner().is_none(),
        }
    }

    pub fn player_name(&self, player: Player) -> &'static str {
        match (self.opponent, player) {
            (Opponent::Bot, player) if self.is_bot(player) => "The bot",
            (Opponent::Bot, _) => "You",
            (Opponent::Human, Player::First) => "Player 1",
            (Opponent::Human, Player::Second) => "Player 2",
        }
    }

    /// Who is to move, as shown above the board and in the panel.
    pub fn turn_text(&self) -> String {
        match self.player_name(self.game.to_move()) {
            _ if self.is_bot_turn() => "The bot is thinking about its move.".to_owned(),
            "You" => "Your move.".to_owned(),
            player => format!("{player} to move."),
        }
    }

    /// Who won the finished game.
    pub fn winner_text(&self) -> Option<String> {
        Some(match self.player_name(self.winner()?) {
            "You" => "You took the last dot and win.".to_owned(),
            player => format!("{player} took the last dot and wins."),
        })
    }

    /// Live, unselected nodes that extend a nonempty selection to a move.
    pub fn additions(&self) -> HashSet<NodeId> {
        let selected = &self.selection.nodes;
        if selected.is_empty() {
            return HashSet::new();
        }
        self.board
            .lines_covering(selected)
            .flat_map(|line| line.nodes().iter().copied())
            .filter(|&id| self.is_live(id) && !selected.contains(&id))
            .collect()
    }

    /// Whether `id` may join the selection in play.
    fn can_add(&self, id: NodeId) -> bool {
        let selected = &self.selection.nodes;
        self.is_live(id)
            && !selected.contains(&id)
            && (selected.is_empty()
                || self
                    .board
                    .lines_covering(selected)
                    .any(|line| line.contains(id)))
    }

    /// Ignore incompatible clicks so an existing legal selection stays intact.
    pub fn click_node(&mut self, id: NodeId) {
        if !self.can_select() || !self.is_live(id) {
            return;
        }
        if self.selection.contains(id) || self.can_add(id) {
            self.toggle_node(id);
        }
    }

    /// Adds a node crossed by a selecting drag, if it fits.
    pub fn sweep_node(&mut self, id: NodeId) {
        if self.can_select() && self.can_add(id) {
            self.selection.nodes.push(id);
        }
    }

    /// Selects the remaining nodes of a line.
    pub fn select_line_nodes(&mut self, line: usize) {
        if !self.can_select() {
            return;
        }
        if let Some(line) = self.board.lines().get(line) {
            self.selection.nodes = self.live(line.nodes().iter().copied());
        }
    }

    /// Selects a move, if it is legal.
    pub fn select_move(&mut self, nodes: Vec<NodeId>) {
        let legal = self.board.check_move(&nodes, |id| self.is_live(id)).is_ok();
        if self.can_select() && legal {
            self.selection.nodes = nodes;
        }
    }

    /// The position left by taking the selection, or why that is illegal;
    /// `None` without a selection or outside a game.
    pub fn after_selection(&self) -> Option<Result<Position, MoveError>> {
        if self.mode != Mode::Play || self.selection.nodes.is_empty() {
            return None;
        }
        if let Err(error) = self
            .board
            .check_move(&self.selection.nodes, |id| self.is_live(id))
        {
            return Some(Err(error));
        }
        let indexed = self.position()?;
        Some(Ok(indexed.position.play(
            indexed.nodes_of(self.selection.nodes.iter().copied()),
        )))
    }

    /// Takes the selected nodes.
    pub fn take(&mut self) -> bool {
        if self.mode != Mode::Play {
            return false;
        }
        if self.winner().is_some() {
            self.info("The game is over. Start a new game to play again.");
            return false;
        }
        if self.is_bot_turn() {
            self.info("Wait for the bot to move.");
            return false;
        }
        self.play(self.selection.nodes.clone(), "These dots cannot be taken")
    }

    /// Plays `take`, or flashes it with the reason it is illegal.
    fn play(&mut self, take: Vec<NodeId>, refusal: &str) -> bool {
        match self.game.play(&self.board, &take) {
            Ok(()) => {
                self.after_move();
                true
            }
            Err(error) => {
                self.error(format!("{refusal}: {error}."), take);
                false
            }
        }
    }

    fn after_move(&mut self) {
        self.selection = Selection::default();
        self.turn_started = self.clock;
        self.refresh();
    }

    pub fn new_game(&mut self) {
        self.game = Game::default();
        self.game_topology = self.board.topology();
        self.after_move();
        if self.board.is_empty() {
            self.info("The board is empty. Draw some dots first.");
        }
    }

    /// Shows or hides a winning move for the current position.
    pub fn toggle_hint(&mut self) {
        if self.mode == Mode::Play && self.can_select() {
            self.hint = self.toggled(self.hint.is_some());
        }
    }

    /// Whether a hint is showing for the current position.
    pub fn is_hinting(&self) -> bool {
        self.mode == Mode::Play && self.hint.is_some()
    }

    /// The requested hint, if any, from what the solver has answered.
    pub fn hint(&self, answers: &Answers) -> Option<Hint> {
        let indexed = self.position()?;
        let position = self.hint.as_ref().filter(|_| self.mode == Mode::Play)?;
        let candidates: Vec<Nodes> = match answers.winning_moves(position) {
            Some(moves) => moves.to_vec(),
            None => match answers.winning(position) {
                Some(take) => take.into_iter().collect(),
                None => return Some(Hint::Searching),
            },
        };
        let selected = indexed.nodes_of(self.selection.nodes.iter().copied());
        let classes = twin_classes(position);
        let aligned = candidates
            .iter()
            .map(|&take| align_move(&classes, take, selected));
        let best = aligned
            .clone()
            .find(|take| take & selected == selected)
            .or_else(|| aligned.max_by_key(|take| (take & selected).count_ones()));
        Some(match best {
            Some(take) => Hint::Move {
                nodes: indexed.ids_of(take),
                extends: take & selected == selected,
            },
            None => Hint::NoWinningMove,
        })
    }

    /// Plays the bot's move once its pause is over and the solver has
    /// answered for the current position. With `hurry` (the reader pressed
    /// Move now), it moves at once with what is known: a winning move if
    /// one was found, else the smallest move. Returns whether it moved.
    pub fn bot_step(&mut self, answers: &Answers, hurry: bool) -> bool {
        if !self.is_bot_turn() || (!hurry && self.clock - self.turn_started < BOT_DELAY) {
            return false;
        }
        let take = match &self.position {
            Ok(indexed) => {
                let position = &indexed.position;
                let take = match answers.winning(position) {
                    Some(take) => take.or_else(|| smallest_move(position)),
                    None if hurry => smallest_move(position),
                    None => return false,
                };
                match take {
                    Some(take) => indexed.ids_of(take),
                    None => return false,
                }
            }
            // Too big to solve: take any single dot.
            Err(_) => match self.board.nodes().iter().find(|node| self.is_live(node.id)) {
                Some(node) => vec![node.id],
                None => return false,
            },
        };
        self.play(take, "The bot chose dots that cannot be taken")
    }

    /// Seconds until the bot may move, while it waits for its turn's pause.
    pub fn bot_wait(&self) -> Option<f64> {
        self.is_bot_turn()
            .then(|| (self.turn_started + BOT_DELAY - self.clock).max(0.0))
    }

    /// What the solver should work on now, most important first. Nothing is
    /// asked unless the reader asked for analysis, a hint or a bot.
    pub fn demand(&self) -> Vec<Query> {
        let Some(indexed) = self.position() else {
            return Vec::new();
        };
        let position = &indexed.position;
        let playing = self.mode == Mode::Play;
        let mut wanted = Vec::new();
        let mut want = |query| {
            if !wanted.contains(&query) {
                wanted.push(query);
            }
        };
        if self.is_bot_turn() || self.is_hinting() {
            want(Query::Winning(position.clone()));
        }
        if self.analysis {
            // The pieces give the nimber too.
            want(Query::Parts(position.clone()));
            if playing && !position.is_empty() {
                want(Query::WinningMoves(position.clone()));
            }
            if let Some(Ok(after)) = self.after_selection() {
                want(Query::Nimber(after));
            }
        } else if self.reveal.is_some() {
            want(Query::Nimber(position.clone()));
        }
        wanted
    }
}

/// The smallest move, which keeps the most options open for a mistake.
fn smallest_move(position: &Position) -> Option<Nodes> {
    position
        .moves()
        .into_iter()
        .min_by_key(|take| (take.count_ones(), *take))
}

/// `n` things, as "1 dot" or "3 dots".
pub fn count(n: usize, thing: &str) -> String {
    if n == 1 {
        format!("1 {thing}")
    } else {
        format!("{n} {thing}s")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::query::answer_all;
    use taking_game::Evaluator;

    fn row(n: usize) -> (Board, Vec<NodeId>) {
        let mut board = Board::default();
        let ids = (0..n)
            .map(|i| board.add_node(Vec2::new(80.0 * i as f32, 0.0)))
            .collect();
        (board, ids)
    }

    fn human_game(board: Board) -> Studio {
        let mut studio = Studio::new(board);
        studio.opponent = Opponent::Human;
        studio.set_mode(Mode::Play);
        studio
    }

    #[test]
    fn editing_is_undoable_and_keeps_the_position_current() {
        let (board, ids) = row(3);
        let mut studio = Studio::new(board);
        assert_eq!(studio.position().unwrap().position.lines().len(), 3);
        assert!(studio.make_line(&ids[..2]));
        assert_eq!(studio.selection().line, Some(0));
        assert_eq!(studio.position().unwrap().position.lines().len(), 2);
        let added = studio.add_node(Vec2::new(0.0, 80.0), true);
        assert_eq!(studio.selection().nodes, [added]);
        assert_eq!(studio.position().unwrap().ids.len(), 4);
        studio.undo();
        assert_eq!(studio.position().unwrap().ids.len(), 3);
        assert!(studio.selection().is_empty());
        studio.undo();
        assert_eq!(studio.position().unwrap().position.lines().len(), 3);
        studio.redo();
        studio.redo();
        assert_eq!(studio.board().nodes().len(), 4);
        assert!(!studio.can_redo());
        // A duplicate line is refused and flashes its nodes.
        assert!(!studio.make_line(&[ids[1], ids[0]]));
        assert!(studio.is_flashing(ids[0]));
        assert!(studio.notice().unwrap().error);
    }

    #[test]
    fn deleting_lines_keeps_the_selected_line() {
        let (board, ids) = row(4);
        let mut studio = Studio::new(board);
        studio.make_line(&ids[..2]);
        studio.make_line(&ids[1..3]);
        studio.make_line(&ids[2..]);
        assert_eq!(studio.selection().line, Some(2));
        studio.delete_line(0);
        assert_eq!(studio.selection().line, Some(1));
        assert_eq!(studio.board().lines()[1].nodes(), &ids[2..]);
        studio.delete_line(1);
        assert_eq!(studio.selection().line, None);
        studio.undo();
        studio.undo();
        assert_eq!(studio.board().lines().len(), 3);
    }

    #[test]
    fn cancelled_moves_restore_positions_without_an_undo_step() {
        let (board, ids) = row(2);
        let mut studio = Studio::new(board.clone());
        studio.begin_move();
        studio.move_nodes([(ids[0], Vec2::new(5.0, 5.0))]);
        assert_eq!(studio.board().pos(ids[0]), Some(Vec2::new(5.0, 5.0)));
        studio.cancel_move();
        assert_eq!(studio.board(), &board);
        assert!(!studio.can_undo());
    }

    #[test]
    fn the_editor_hits_line_outlines_and_play_hits_their_inside() {
        let mut board = Board::default();
        let ids: Vec<NodeId> = [(0., 0.), (200., 0.), (100., 200.)]
            .into_iter()
            .map(|(x, y)| board.add_node(Vec2::new(x, y)))
            .collect();
        board.add_line(ids.clone()).unwrap();
        let mut studio = Studio::new(board);
        let inside = Vec2::new(100.0, 60.0);
        assert_eq!(studio.hit(inside, 1.0), Hit::Empty);
        assert_eq!(studio.hit(Vec2::new(100.0, 2.0), 1.0), Hit::Line(0));
        assert_eq!(studio.hit(Vec2::new(3.0, 3.0), 1.0), Hit::Node(ids[0]));
        studio.set_mode(Mode::Play);
        assert_eq!(studio.hit(inside, 1.0), Hit::Line(0));
    }

    #[test]
    fn clicks_in_play_keep_the_selection_when_a_node_does_not_fit() {
        let mut board = Board::default();
        let [a, b, c, d, e, solo] = std::array::from_fn(|i| board.add_node(Vec2::X * i as f32));
        board.add_line([a, b, c]).unwrap();
        board.add_line([a, b, d]).unwrap();
        board.add_line([a, e]).unwrap();
        board.add_line([b, e]).unwrap();
        let mut studio = human_game(board);
        let mut click = |id, selected: &[NodeId], additions: &[NodeId]| {
            studio.click_node(id);
            assert_eq!(studio.selection().nodes, selected);
            assert_eq!(studio.additions(), additions.iter().copied().collect());
        };
        click(a, &[a], &[b, c, d, e]);
        click(b, &[a, b], &[c, d]);
        // E shares a line with each selected node, but no line contains all three.
        click(e, &[a, b], &[c, d]);
        click(c, &[a, b, c], &[]);
        click(d, &[a, b, c], &[]);
        click(c, &[a, b], &[c, d]);
        click(b, &[a], &[b, c, d, e]);
        click(a, &[], &[]);
        click(solo, &[solo], &[]);
        click(c, &[solo], &[]);
    }

    #[test]
    fn the_game_resumes_only_on_an_unchanged_board() {
        let (board, ids) = row(3);
        let mut studio = human_game(board);
        studio.select_move(vec![ids[0]]);
        assert!(studio.take());
        studio.set_mode(Mode::Edit);
        assert!(studio.is_live(ids[0]));
        studio.move_nodes([(ids[1], Vec2::new(0.0, 50.0))]);
        studio.set_mode(Mode::Play);
        assert!(!studio.is_live(ids[0]), "moving nodes keeps the game");
        studio.set_mode(Mode::Edit);
        studio.add_node(Vec2::new(0.0, -80.0), false);
        studio.set_mode(Mode::Play);
        assert!(studio.is_live(ids[0]), "a changed board starts a new game");
    }

    #[test]
    fn taking_and_undoing_against_the_bot_returns_to_the_human() {
        let (board, ids) = row(4);
        let mut studio = Studio::new(board);
        studio.set_mode(Mode::Play);
        studio.select_move(vec![ids[0]]);
        assert!(studio.take());
        assert!(studio.is_bot_turn());
        assert!(!studio.can_select());
        // The bot waits for its pause and for the solver.
        let mut answers = Answers::default();
        let evaluator = Evaluator::with_threads(1);
        studio.set_clock(0.1);
        assert_eq!(studio.bot_wait(), Some(0.4));
        answer_all(&evaluator, &studio.demand(), &mut answers);
        assert!(!studio.bot_step(&answers, false));
        studio.set_clock(1.0);
        assert!(!studio.bot_step(&Answers::default(), false));
        assert!(studio.bot_step(&answers, false));
        assert_eq!(studio.game().history().len(), 2);
        assert!(!studio.is_bot_turn());
        studio.undo();
        assert!(studio.game().history().is_empty());
        studio.redo();
        assert_eq!(studio.game().history().len(), 2);
    }

    #[test]
    fn a_stopped_bot_moves_at_once() {
        let board = Preset::Rect(6, 7).board();
        let mut studio = Studio::new(board);
        studio.bot_side = Player::First;
        studio.set_mode(Mode::Play);
        studio.set_clock(1.0);
        let answers = Answers::default();
        assert!(!studio.bot_step(&answers, false));
        assert!(studio.bot_step(&answers, true));
        assert_eq!(studio.game().history()[0].len(), 1);
    }

    #[test]
    fn illegal_takes_are_refused_and_flash() {
        let (mut board, ids) = row(3);
        board.add_line([ids[0], ids[1]]).unwrap();
        let mut studio = human_game(board);
        studio.click_node(ids[0]);
        studio.click_node(ids[2]);
        assert_eq!(studio.selection().nodes, [ids[0]]);
        // Force an invalid selection to exercise the final legality check.
        studio.selection.nodes = vec![ids[0], ids[2]];
        assert!(!studio.take());
        assert!(studio.is_flashing(ids[2]));
        assert_eq!(studio.after_selection(), Some(Err(MoveError::NotOnOneLine)));
        studio.select_line_nodes(0);
        assert_eq!(studio.selection().nodes, [ids[0], ids[1]]);
        assert!(studio.take());
        studio.select_move(vec![ids[2]]);
        assert!(studio.take());
        assert_eq!(studio.winner(), Some(Player::Second));
        assert!(!studio.can_select());
        assert!(!studio.take());
    }

    #[test]
    fn nimbers_and_hints_are_only_wanted_when_asked_for() {
        let mut studio = human_game(Preset::Kayles(8).board());
        assert!(studio.demand().is_empty());
        studio.toggle_reveal();
        let position = studio.position().unwrap().position.clone();
        assert_eq!(studio.demand(), [Query::Nimber(position.clone())]);
        studio.toggle_hint();
        assert_eq!(
            studio.demand(),
            [
                Query::Winning(position.clone()),
                Query::Nimber(position.clone())
            ]
        );
        // With live analysis, the pieces stand in for the revealed nimber.
        studio.toggle_analysis();
        assert_eq!(
            studio.demand(),
            [
                Query::Winning(position.clone()),
                Query::Parts(position.clone()),
                Query::WinningMoves(position)
            ]
        );
        studio.toggle_analysis();
        // Both are forgotten once the position changes.
        let first = studio.board().nodes()[0].id;
        studio.select_move(vec![first]);
        studio.take();
        assert!(studio.demand().is_empty());
        assert!(!studio.shows_nimber());

        // Analysis follows the game and evaluates the selection.
        studio.toggle_analysis();
        let second = studio.board().nodes()[1].id;
        studio.click_node(second);
        let demand = studio.demand();
        assert!(matches!(
            demand[..],
            [Query::Parts(_), Query::WinningMoves(_), Query::Nimber(_)]
        ));
        // The editor only needs the pieces of the board.
        studio.set_mode(Mode::Edit);
        assert!(matches!(studio.demand()[..], [Query::Parts(_)]));
    }

    #[test]
    fn hints_extend_the_selection_through_twins() {
        // Heaps of three and two: the winning move takes one from the three.
        let (mut board, ids) = row(5);
        board.add_line(ids[..3].to_vec()).unwrap();
        board.add_line(ids[3..].to_vec()).unwrap();
        let mut studio = human_game(board);
        let mut answers = Answers::default();
        studio.toggle_hint();
        assert_eq!(studio.hint(&answers), Some(Hint::Searching));
        answer_all(&Evaluator::with_threads(1), &studio.demand(), &mut answers);
        let hint = |studio: &Studio| match studio.hint(&answers) {
            Some(Hint::Move { nodes, extends }) => (nodes, extends),
            other => panic!("expected a winning move, got {other:?}"),
        };
        let (nodes, extends) = hint(&studio);
        assert!(extends && nodes.len() == 1 && ids[..3].contains(&nodes[0]));
        // Any node of the first heap is an equally good start.
        studio.click_node(ids[2]);
        assert_eq!(hint(&studio), (vec![ids[2]], true));
        // A losing start is not extended, but a winning move is still shown.
        studio.clear_selection();
        studio.click_node(ids[3]);
        let (nodes, extends) = hint(&studio);
        assert!(!extends && ids[..3].contains(&nodes[0]));
    }
    #[test]
    fn boards_round_trip_through_files() {
        let mut studio = Studio::new(Preset::Triangle(3).board());
        let json = studio.file_json();
        let saved = studio.board().clone();
        studio.set_mode(Mode::Play);
        studio.load_preset(Preset::Heaps(vec![2]));
        assert!(studio.take_fit_request());
        assert!(studio.open_file("board.json", &json));
        assert!(!studio.notice().unwrap().error);
        assert_eq!(studio.mode(), Mode::Edit);
        assert_eq!(studio.board().to_file(), saved.to_file());
        assert!(studio.take_fit_request());
        // Opening is undoable; a broken file changes nothing.
        studio.undo();
        assert_eq!(studio.board().nodes().len(), 2);
        assert!(!studio.open_file("notes.txt", "{\"dots\": 3}"));
        assert!(studio.notice().unwrap().error);
        assert_eq!(studio.board().nodes().len(), 2);
    }

    #[test]
    fn notices_fade_and_flashes_end_with_the_clock() {
        let (board, ids) = row(2);
        let mut studio = Studio::new(board);
        studio.set_clock(10.0);
        assert!(!studio.make_line(&[ids[0]]));
        assert!(studio.is_flashing(ids[0]));
        studio.set_clock(10.0 + FLASH_SECONDS);
        assert!(!studio.is_flashing(ids[0]));
        assert!(studio.notice().is_some());
        studio.set_clock(10.0 + NOTICE_SECONDS);
        assert!(studio.notice().is_none());
    }
}
