//! The whole state of the app as plain data, and every command on it.
//!
//! [`Studio`] owns the board, its edit history, the game being played, the
//! selection and the analysis settings. The UI, the pointer gestures and the
//! keyboard all act through its methods; it knows nothing about rendering or
//! input devices, so its behaviour is tested directly.

use std::collections::HashSet;
use std::path::Path;

use bevy::math::Vec2;
use bevy::prelude::Resource;
use taking_game::{Nodes, Position};

use crate::model::{
    Board, BoardFile, Game, Indexed, MoveError, NodeId, Player, TooManyNodes, align_move,
    twin_classes,
};
use crate::presets::Preset;
use crate::solver::{Query, Solver};

/// The radius of a node, in world units.
pub const NODE_RADIUS: f32 = 14.0;
/// The width of a line's stroke, in world units.
pub const LINE_WIDTH: f32 = 4.0;
/// Seconds the bot waits before moving, so its moves can be followed.
pub const BOT_DELAY: f64 = 0.5;
const NOTICE_SECONDS: f64 = 3.5;
const FLASH_SECONDS: f64 = 0.8;
const HISTORY_LIMIT: usize = 200;
const TOO_BIG: &str = "This board is too big for the solver";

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

#[derive(Resource)]
pub struct Studio {
    mode: Mode,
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
        let live = |id| self.is_live(id);
        if let Some(id) = self
            .board
            .node_at(world, NODE_RADIUS.max(8.0 * scale), live)
        {
            return Hit::Node(id);
        }
        let tolerance = LINE_WIDTH / 2.0 + 6.0 * scale;
        let interior = self.mode == Mode::Play;
        match self.board.line_at(world, tolerance, live, interior) {
            Some(line) => Hit::Line(line),
            None => Hit::Empty,
        }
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
                "Nothing to undo"
            } else {
                "Nothing to redo"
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
                self.error(format!("Cannot make a line: {error}"), nodes.to_vec());
                false
            }
        }
    }

    pub fn make_line_from_selection(&mut self) -> bool {
        let nodes = self.selection.nodes.clone();
        self.make_line(&nodes)
    }

    pub fn delete_selection(&mut self) {
        if self.selection.is_empty() {
            self.info("Select nodes or a line to delete");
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

    pub fn save(&mut self, path: &str) {
        let result = serde_json::to_string_pretty(&self.board.to_file())
            .map_err(|error| error.to_string())
            .and_then(|json| std::fs::write(path, json).map_err(|error| error.to_string()));
        match result {
            Ok(()) => self.info(format!("Saved {path}")),
            Err(error) => self.error(format!("Could not save {path}: {error}"), Vec::new()),
        }
    }

    pub fn load(&mut self, path: &str) {
        match read_board(Path::new(path)) {
            Ok(board) => {
                self.replace_board(board);
                self.info(format!("Loaded {path}"));
            }
            Err(error) => self.error(format!("Could not load {path}: {error}"), Vec::new()),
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

    /// Who is to move, as shown in the panel and above the board.
    pub fn turn_text(&self) -> String {
        match self.player_name(self.game.to_move()) {
            _ if self.is_bot_turn() => "The bot is thinking…".to_owned(),
            "You" => "Your move".to_owned(),
            player => format!("{player} to move"),
        }
    }

    /// Who won the finished game.
    pub fn winner_text(&self) -> Option<String> {
        Some(match self.player_name(self.winner()?) {
            "You" => "You win".to_owned(),
            player => format!("{player} wins"),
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
            self.info("The game is over");
            return false;
        }
        if self.is_bot_turn() {
            self.info("Wait for the bot to move");
            return false;
        }
        self.play(self.selection.nodes.clone(), "Illegal move")
    }

    /// Plays `take`, or flashes it with the reason it is illegal.
    fn play(&mut self, take: Vec<NodeId>, refusal: &str) -> bool {
        match self.game.play(&self.board, &take) {
            Ok(()) => {
                self.after_move();
                true
            }
            Err(error) => {
                self.error(format!("{refusal}: {error}"), take);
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
            self.info("The board is empty: draw something first");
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

    /// The requested hint, if any.
    pub fn hint(&self, solver: &Solver) -> Option<Hint> {
        let indexed = self.position()?;
        let position = self.hint.as_ref().filter(|_| self.mode == Mode::Play)?;
        let candidates: Vec<Nodes> = match solver.analysis(position) {
            Some(analysis) => analysis.winning_moves().collect(),
            None => match solver.winning(position) {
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

    /// Plays the bot's move once it is due and known. Returns whether it
    /// moved.
    pub fn bot_step(&mut self, solver: &Solver) -> bool {
        if !self.is_bot_turn() || self.clock - self.turn_started < BOT_DELAY {
            return false;
        }
        let take = match &self.position {
            Ok(indexed) => {
                let position = &indexed.position;
                let take = match solver.winning(position) {
                    Some(take) => take.or_else(|| smallest_move(position)),
                    // Told to hurry: whatever is known already, else small.
                    None if solver.is_stopped(&Query::Winning(position.clone())) => solver
                        .cached_winning_move(position)
                        .or_else(|| smallest_move(position)),
                    None => return false,
                };
                match take {
                    Some(take) => indexed.ids_of(take),
                    None => return false,
                }
            }
            // Too big to solve: take any single node.
            Err(_) => match self.board.nodes().iter().find(|node| self.is_live(node.id)) {
                Some(node) => vec![node.id],
                None => return false,
            },
        };
        self.play(take, "The bot chose an illegal move")
    }

    /// What the solver should work on now, most important first.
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
        if self.is_bot_turn() || self.hint.is_some() {
            want(Query::Winning(position.clone()));
        }
        if self.reveal.is_some() {
            want(Query::Nimber(position.clone()));
        }
        if self.analysis {
            want(if playing && !position.is_empty() {
                Query::Analyse(position.clone())
            } else {
                Query::Nimber(position.clone())
            });
            if let Some(Ok(after)) = self.after_selection() {
                want(Query::Nimber(after));
            }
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

fn read_board(path: &Path) -> Result<Board, String> {
    let json = std::fs::read_to_string(path).map_err(|error| error.to_string())?;
    let file: BoardFile = serde_json::from_str(&json).map_err(|error| error.to_string())?;
    Ok(Board::from_file(&file))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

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
        // The bot waits for its delay and for the solver.
        let mut solver = Solver::default();
        studio.set_clock(0.1);
        assert!(!studio.bot_step(&solver));
        studio.set_clock(1.0);
        let deadline = Instant::now() + Duration::from_secs(10);
        while !studio.bot_step(&solver) {
            assert!(Instant::now() < deadline);
            solver.update(studio.demand());
            std::thread::sleep(Duration::from_millis(1));
        }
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
        let mut solver = Solver::default();
        solver.update(studio.demand());
        assert!(solver.running().is_some());
        solver.stop();
        solver.update(studio.demand());
        assert!(studio.bot_step(&solver));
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
            [Query::Winning(position.clone()), Query::Nimber(position)]
        );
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
        assert!(matches!(demand[0], Query::Analyse(_)));
        assert!(matches!(demand[1], Query::Nimber(_)));
        // The editor only needs the nimber of the board.
        studio.set_mode(Mode::Edit);
        assert!(matches!(studio.demand()[..], [Query::Nimber(_)]));
    }

    #[test]
    fn hints_extend_the_selection_through_twins() {
        // Heaps of three and two: the winning move takes one from the three.
        let (mut board, ids) = row(5);
        board.add_line(ids[..3].to_vec()).unwrap();
        board.add_line(ids[3..].to_vec()).unwrap();
        let mut studio = human_game(board);
        let mut solver = Solver::default();
        studio.toggle_hint();
        assert_eq!(studio.hint(&solver), Some(Hint::Searching));
        let deadline = Instant::now() + Duration::from_secs(10);
        while studio.hint(&solver) == Some(Hint::Searching) {
            assert!(Instant::now() < deadline);
            solver.update(studio.demand());
            std::thread::sleep(Duration::from_millis(1));
        }
        let hint = |studio: &Studio| match studio.hint(&solver) {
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
        let path =
            std::env::temp_dir().join(format!("nim_studio_test_{}.json", std::process::id()));
        let path = path.to_str().unwrap().to_owned();
        let mut studio = Studio::new(Preset::Triangle(3).board());
        studio.save(&path);
        assert!(!studio.notice().unwrap().error);
        let saved = studio.board().clone();
        studio.set_mode(Mode::Play);
        studio.load_preset(Preset::Heap(2));
        studio.load(&path);
        std::fs::remove_file(&path).unwrap();
        assert_eq!(studio.mode(), Mode::Edit);
        assert_eq!(studio.board().to_file(), saved.to_file());
        assert!(studio.take_fit_request());
        // Loading is undoable; a missing file changes nothing.
        studio.undo();
        assert_eq!(studio.board().nodes().len(), 2);
        studio.load(&path);
        assert!(studio.notice().unwrap().error);
        assert_eq!(studio.board().nodes().len(), 2);
    }
}
