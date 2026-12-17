//! A game between humans or against the solver CPU.

use std::{
    io::{self, Write},
    thread,
    time::{Duration, Instant},
};

use crossterm::{event::KeyCode, style::Color};
use impartial::Cancelled;
use taking_game::{Evaluator, MAX_NODES};

use super::{
    Next, direction, leave, player_color, read_key,
    screen::{Frame, draw_maze},
    solver::{self, Progress},
};
use crate::{
    board::{Axis, Cell, Maze},
    game::{Game, Move, PlayerKind, Random, cpu_move, random_move},
};

const DOUBLE_SPACE_WINDOW: Duration = Duration::from_millis(350);
const SWEEP_FRAME: Duration = Duration::from_millis(28);

pub fn play(stdout: &mut impl Write, game: Game, evaluator: &Evaluator) -> io::Result<Next> {
    Play::new(game, Random::seeded_from_clock()).run(stdout, evaluator)
}

struct Play {
    game: Game,
    selection: Selection,
    space: SpaceTracker,
    random: Random,
    /// The user cancelled the CPU's search; it waits for Enter or `x`.
    cpu_cancelled: bool,
    notice: Option<String>,
}

impl Play {
    fn new(game: Game, random: Random) -> Self {
        Self {
            game,
            selection: Selection::default(),
            space: SpaceTracker::default(),
            random,
            cpu_cancelled: false,
            notice: None,
        }
    }

    fn run(mut self, stdout: &mut impl Write, evaluator: &Evaluator) -> io::Result<Next> {
        loop {
            if self.cpu_to_move() && !self.cpu_cancelled {
                if let Some(next) = self.cpu_turn(stdout, evaluator)? {
                    return Ok(next);
                }
                continue;
            }
            self.draw(evaluator, None).present(stdout)?;
            let Some(key) = read_key()? else { continue };
            let handled = if self.game.is_over() {
                self.after_game(key)
            } else if self.cpu_to_move() {
                self.cancelled_cpu(key)
            } else {
                self.human_turn(stdout, evaluator, key)?
            };
            if let Some(next) = handled {
                return Ok(next);
            }
        }
    }

    fn cpu_to_move(&self) -> bool {
        !self.game.is_over() && self.game.players[self.game.turn] == PlayerKind::SolverCpu
    }

    fn cpu_turn(
        &mut self,
        stdout: &mut impl Write,
        evaluator: &Evaluator,
    ) -> io::Result<Option<Next>> {
        let shown: &Self = self;
        let mut random = self.random.clone();
        let run = solver::run(
            stdout,
            evaluator,
            |cancel| cpu_move(&shown.game.maze, evaluator, &mut random, cancel),
            |stdout, progress| shown.draw(evaluator, Some(progress)).present(stdout),
        )?;
        self.random = random;
        if run.quit {
            return Ok(Some(Next::Quit));
        }
        match run.result {
            Ok(movement) => self.play(movement.expect("an unfinished game has a move")),
            Err(Cancelled) => self.cpu_cancelled = true,
        }
        Ok(None)
    }

    fn cancelled_cpu(&mut self, key: KeyCode) -> Option<Next> {
        match key {
            KeyCode::Enter => self.cpu_cancelled = false,
            KeyCode::Char('x') => {
                self.cpu_cancelled = false;
                let movement = random_move(&self.game.maze, &mut self.random);
                self.play(movement.expect("an unfinished game has a move"));
            }
            _ => return leave(key),
        }
        None
    }

    fn after_game(&mut self, key: KeyCode) -> Option<Next> {
        if key != KeyCode::Char('r') {
            return leave(key);
        }
        *self = Self::new(self.game.restarted(), self.random.clone());
        None
    }

    fn human_turn(
        &mut self,
        stdout: &mut impl Write,
        evaluator: &Evaluator,
        key: KeyCode,
    ) -> io::Result<Option<Next>> {
        let maze = &self.game.maze;
        if key != KeyCode::Char(' ') {
            self.space = SpaceTracker::default();
        }
        if let Some((rows, cols)) = direction(key) {
            self.selection.move_cursor(maze, rows, cols);
            return Ok(None);
        }
        match key {
            KeyCode::Tab => self.selection.toggle_axis(),
            KeyCode::Char(' ') => {
                let corridor = self.selection.corridor(maze);
                let full = self.selection.corridor_is_fully_selected(maze);
                match self.space.press(Instant::now(), corridor, full) {
                    Space::Toggle => self.selection.toggle_current(maze),
                    Space::Sweep { select } => self.sweep(stdout, evaluator, select)?,
                }
            }
            KeyCode::Enter => match self.selection.take_move() {
                Some(movement) => self.play(movement),
                None => self.notice = Some("Select nodes with Space first.".into()),
            },
            KeyCode::Esc => self.selection.cells.clear(),
            _ => return Ok(leave(key)),
        }
        Ok(None)
    }

    /// Plays a move, reporting an illegal one instead of panicking.
    fn play(&mut self, movement: Move) {
        self.notice = self
            .game
            .play(movement)
            .err()
            .map(|error| format!("Illegal move: {error}."));
    }

    /// Selects or deselects the live cells of the current corridor one by one.
    fn sweep(
        &mut self,
        stdout: &mut impl Write,
        evaluator: &Evaluator,
        select: bool,
    ) -> io::Result<()> {
        for cell in self.selection.alive_corridor(&self.game.maze) {
            if select {
                self.selection.select(cell);
            } else {
                self.selection.deselect(cell);
            }
            self.draw(evaluator, None).present(stdout)?;
            thread::sleep(SWEEP_FRAME);
        }
        Ok(())
    }

    fn draw(&self, evaluator: &Evaluator, progress: Option<&Progress>) -> Frame {
        let game = &self.game;
        let mut frame = Frame::new();
        if let Some(winner) = game.winner {
            frame
                .colored(Color::Green, format!("{} wins!", game.name(winner)))
                .line()
                .text("r: rematch   m/Esc: menu   q: quit")
                .line()
                .line();
        } else {
            frame
                .text("Turn: ")
                .colored(player_color(game.turn), game.name(game.turn))
                .text(format!(
                    "    nodes: {}    corridor: {}",
                    game.maze.alive_count(),
                    self.selection.axis.name()
                ))
                .line()
                .text("Move: arrows/hjkl  Axis: Tab  Select: Space  Sweep: Space×2  Take: Enter")
                .line()
                .text("Esc clears selection  ·  m menu  ·  q quit")
                .line()
                .line();
        }

        let taken: &[Cell] = game
            .last_move
            .as_ref()
            .map_or(&[], |(_, movement)| &movement.cells);
        let taken_color = game
            .last_move
            .as_ref()
            .map_or(Color::DarkGrey, |&(player, _)| player_color(player));
        let active = self.selection.corridor(&game.maze);
        let glyph = |cell: Cell| {
            let alive = game.maze.is_alive(cell);
            if self.selection.cells.contains(&cell) {
                (Color::Yellow, '◆')
            } else if self.selection.cursor == cell && !game.is_over() {
                (Color::White, if alive { '◉' } else { '⊗' })
            } else if alive && active.contains(&cell) && !game.is_over() {
                (Color::DarkCyan, '●')
            } else if alive {
                (Color::Green, '•')
            } else if taken.contains(&cell) {
                (taken_color, '×')
            } else {
                (Color::DarkGrey, '×')
            }
        };
        draw_maze(&mut frame, &game.maze, glyph, None);

        if let Some((player, movement)) = &game.last_move {
            let count = movement.cells.len();
            frame
                .line()
                .colored(player_color(*player), game.name(*player))
                .text(format!(
                    " took {count} node{} from a {} corridor.",
                    if count == 1 { "" } else { "s" },
                    movement.axis.name()
                ))
                .line();
        }
        if let Some(notice) = &self.notice {
            frame.colored(Color::Yellow, notice).line();
        }

        if game.has_cpu() {
            let status = match progress {
                Some(progress) if progress.cancelling => "CPU cancelling...",
                Some(_) => "CPU thinking...  Esc/x: cancel",
                None if self.cpu_to_move() && self.cpu_cancelled => {
                    "CPU move cancelled.  Enter: retry  ·  x: random move  ·  m menu  ·  q quit"
                }
                None if game.maze.alive_count() > MAX_NODES => {
                    "Too many live cells for the solver: the CPU plays randomly"
                }
                None => "Solver",
            };
            frame.line().text(status).line();
            solver::stats_line(&mut frame, evaluator, progress);
        }
        frame
    }
}

/// The cells a human has picked from the corridor under the cursor.
struct Selection {
    cursor: Cell,
    axis: Axis,
    cells: Vec<Cell>,
}

impl Default for Selection {
    fn default() -> Self {
        Self {
            cursor: Cell::new(0, 0),
            axis: Axis::Horizontal,
            cells: Vec::new(),
        }
    }
}

impl Selection {
    fn corridor(&self, maze: &Maze) -> Vec<Cell> {
        maze.corridor(self.cursor, self.axis)
    }

    /// Moves the cursor, dropping the selection if it leaves the corridor.
    fn move_cursor(&mut self, maze: &Maze, row_delta: isize, col_delta: isize) {
        let old_corridor = self.corridor(maze);
        let step = |at: usize, delta, len: usize| at.saturating_add_signed(delta).min(len - 1);
        self.cursor = Cell::new(
            step(self.cursor.row, row_delta, maze.rows()),
            step(self.cursor.col, col_delta, maze.cols()),
        );
        if !old_corridor.contains(&self.cursor) {
            self.cells.clear();
        }
    }

    fn toggle_axis(&mut self) {
        self.axis = self.axis.toggled();
        self.cells.clear();
    }

    fn toggle_current(&mut self, maze: &Maze) {
        if self.cells.contains(&self.cursor) {
            self.deselect(self.cursor);
        } else if maze.is_alive(self.cursor) {
            self.select(self.cursor);
        }
    }

    fn alive_corridor(&self, maze: &Maze) -> Vec<Cell> {
        self.corridor(maze)
            .into_iter()
            .filter(|&cell| maze.is_alive(cell))
            .collect()
    }

    fn corridor_is_fully_selected(&self, maze: &Maze) -> bool {
        let alive = self.alive_corridor(maze);
        !alive.is_empty() && alive.iter().all(|cell| self.cells.contains(cell))
    }

    fn select(&mut self, cell: Cell) {
        if !self.cells.contains(&cell) {
            self.cells.push(cell);
        }
    }

    fn deselect(&mut self, cell: Cell) {
        self.cells.retain(|&selected| selected != cell);
    }

    fn take_move(&mut self) -> Option<Move> {
        (!self.cells.is_empty()).then(|| Move {
            axis: self.axis,
            anchor: self.cursor,
            cells: std::mem::take(&mut self.cells),
        })
    }
}

/// What a press of Space does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Space {
    /// Toggle the cell under the cursor.
    Toggle,
    /// Select or deselect the whole corridor.
    Sweep { select: bool },
}

/// Recognises a quick second Space in the same corridor as a sweep.
#[derive(Default)]
struct SpaceTracker {
    last: Option<(Instant, Vec<Cell>, bool)>,
}

impl SpaceTracker {
    /// `fully_selected` tells whether every live cell of `corridor` is
    /// selected before this press; a sweep fills the corridor unless the
    /// press that started it found it full.
    fn press(&mut self, now: Instant, corridor: Vec<Cell>, fully_selected: bool) -> Space {
        match self.last.take() {
            Some((at, last, select))
                if now.duration_since(at) <= DOUBLE_SPACE_WINDOW && last == corridor =>
            {
                Space::Sweep { select }
            }
            _ => {
                self.last = Some((now, corridor, !fully_selected));
                Space::Toggle
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(cols: std::ops::Range<usize>) -> Vec<Cell> {
        cols.map(|col| Cell::new(0, col)).collect()
    }

    #[test]
    fn selections_stay_in_one_corridor() {
        let mut maze = Maze::open(2, 3);
        maze.set_wall(Cell::new(0, 1), Axis::Horizontal, true);
        maze.set_alive(Cell::new(0, 1), false);
        let mut selection = Selection::default();

        selection.toggle_current(&maze);
        assert_eq!(selection.cells, row(0..1));
        // Moving within the corridor, even onto a taken cell, keeps it.
        selection.move_cursor(&maze, 0, 1);
        selection.toggle_current(&maze);
        assert_eq!(selection.cells, row(0..1));
        // Crossing the wall leaves the corridor.
        selection.move_cursor(&maze, 0, 1);
        assert!(selection.cells.is_empty());

        selection.toggle_current(&maze);
        selection.toggle_axis();
        assert!(selection.cells.is_empty());
        selection.move_cursor(&maze, 5, 5);
        assert_eq!(selection.cursor, Cell::new(1, 2));
        selection.move_cursor(&maze, -5, -5);
        assert_eq!(selection.cursor, Cell::new(0, 0));
    }

    #[test]
    fn selected_moves_are_legal() {
        let maze = Maze::open(2, 3);
        let mut selection = Selection::default();
        assert_eq!(selection.take_move(), None);
        for _ in 0..3 {
            selection.toggle_current(&maze);
            selection.move_cursor(&maze, 0, 1);
        }
        assert!(selection.corridor_is_fully_selected(&maze));
        let movement = selection.take_move().unwrap();
        assert!(selection.cells.is_empty());
        let mut game = Game::new(maze, [PlayerKind::Human; 2]);
        game.play(movement).unwrap();
        assert_eq!(game.maze.alive_count(), 3);
    }

    #[test]
    fn double_space_sweeps_the_corridor() {
        let start = Instant::now();
        let later = |ms| start + Duration::from_millis(ms);
        let mut space = SpaceTracker::default();
        assert_eq!(space.press(start, row(0..3), false), Space::Toggle);
        assert_eq!(
            space.press(later(100), row(0..3), false),
            Space::Sweep { select: true }
        );
        // A third press starts over.
        assert_eq!(space.press(later(200), row(0..3), true), Space::Toggle);
        assert_eq!(
            space.press(later(300), row(0..3), false),
            Space::Sweep { select: false }
        );
        // Too slow, or in another corridor, is two toggles.
        assert_eq!(space.press(later(400), row(0..3), false), Space::Toggle);
        assert_eq!(space.press(later(1000), row(0..3), false), Space::Toggle);
        assert_eq!(space.press(later(1100), row(0..2), false), Space::Toggle);
    }

    #[test]
    fn frames_show_the_game_state() {
        let evaluator = Evaluator::with_threads(1);
        let game = Game::new(Maze::open(1, 2), [PlayerKind::Human, PlayerKind::SolverCpu]);
        let mut play = Play::new(game, Random::seeded(1));
        let text = play.draw(&evaluator, None).plain();
        assert!(text.contains("Turn: Human"), "{text}");
        assert!(text.contains("Solver"));

        play.play(Move {
            axis: Axis::Horizontal,
            anchor: Cell::new(0, 0),
            cells: row(0..1),
        });
        play.cpu_cancelled = true;
        let text = play.draw(&evaluator, None).plain();
        assert!(text.contains("Human took 1 node from a horizontal corridor."));
        assert!(text.contains("CPU move cancelled."));

        assert_eq!(play.cancelled_cpu(KeyCode::Char('x')), None);
        assert_eq!(play.game.winner, Some(1));
        let text = play.draw(&evaluator, None).plain();
        assert!(text.contains("CPU wins!"), "{text}");
        assert_eq!(play.after_game(KeyCode::Char('r')), None);
        assert_eq!(play.game.maze, Maze::open(1, 2));
        assert_eq!(play.after_game(KeyCode::Char('q')), Some(Next::Quit));
    }
}
