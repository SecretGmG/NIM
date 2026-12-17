//! The level editor with its live solver.

use std::{
    fmt::Display,
    fs,
    io::{self, Write},
    path::Path,
    time::{Duration, Instant},
};

use crossterm::{event::KeyCode, style::Color};
use impartial::Cancelled;
use taking_game::{Evaluator, analysis};

use super::{
    Config, Next, direction, leave, read_key,
    screen::{Frame, draw_maze},
    solver::{self, Progress},
};
use crate::{
    board::{Axis, Cell, Maze},
    cache,
    file::write_atomically,
    game::{Compiled, TooManyCells},
};

const MAX_SOLVER_THREADS: usize = 256;

/// What Space toggles: the node under the cursor, or the wall after it
/// along an axis.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Target {
    Node,
    Wall(Axis),
}

impl Target {
    fn name(self) -> &'static str {
        match self {
            Self::Node => "node",
            Self::Wall(Axis::Horizontal) => "vertical wall",
            Self::Wall(Axis::Vertical) => "horizontal wall",
        }
    }
}

/// A solved editor position.
#[derive(Clone, Copy, Debug)]
struct Report {
    nimber: usize,
    elapsed: Duration,
    cells: usize,
    lines: usize,
    parts: usize,
}

/// What the editor knows about the nimber of its maze.
#[derive(Debug)]
enum Nimber {
    Unknown,
    Current(Report),
    /// The maze was edited since this report.
    Stale(Report),
    Cancelled,
    TooManyCells(TooManyCells),
}

/// The board shared with games, the solver cache, and the editing state.
pub struct Editor {
    pub maze: Maze,
    pub evaluator: Evaluator,
    config: Config,
    cursor: Cell,
    target: Target,
    nimber: Nimber,
    status: Option<String>,
}

impl Editor {
    pub fn new(mut config: Config) -> Self {
        Self {
            maze: config.maze.take().unwrap_or_else(Maze::demo),
            evaluator: Evaluator::new(),
            config,
            cursor: Cell::new(0, 0),
            target: Target::Node,
            nimber: Nimber::Unknown,
            status: None,
        }
    }

    fn move_cursor(&mut self, row_delta: isize, col_delta: isize) {
        self.cursor.row = self.cursor.row.saturating_add_signed(row_delta);
        self.cursor.col = self.cursor.col.saturating_add_signed(col_delta);
        self.clamp_cursor();
    }

    /// Node, then the wall kinds the maze has room for.
    fn cycle_target(&mut self) {
        self.target = match self.target {
            Target::Node if self.maze.cols() > 1 => Target::Wall(Axis::Horizontal),
            Target::Node | Target::Wall(Axis::Horizontal) if self.maze.rows() > 1 => {
                Target::Wall(Axis::Vertical)
            }
            _ => Target::Node,
        };
        self.clamp_cursor();
    }

    fn toggle_current(&mut self) {
        match self.target {
            Target::Node => self.maze.toggle_alive(self.cursor),
            Target::Wall(axis) => self.maze.toggle_wall(self.cursor, axis),
        }
        self.edited();
    }

    /// Marks the nimber as out of date after an edit.
    fn edited(&mut self) {
        self.nimber = match std::mem::replace(&mut self.nimber, Nimber::Unknown) {
            Nimber::Current(report) | Nimber::Stale(report) => Nimber::Stale(report),
            _ => Nimber::Unknown,
        };
    }

    fn replace_maze(&mut self, maze: Maze) {
        self.maze = maze;
        self.target = Target::Node;
        self.clamp_cursor();
        self.edited();
    }

    fn resize(&mut self, row_delta: isize, col_delta: isize) {
        let rows = self.maze.rows().saturating_add_signed(row_delta).max(1);
        let cols = self.maze.cols().saturating_add_signed(col_delta).max(1);
        if (rows, cols) != (self.maze.rows(), self.maze.cols()) {
            let target = self.target;
            self.replace_maze(self.maze.resized(rows, cols));
            // Keep editing walls while the maze still has them.
            if self.target_dimensions_for(target).is_some() {
                self.target = target;
                self.clamp_cursor();
            }
        }
    }

    fn clear_cache(&mut self) {
        self.evaluator.clear();
        self.nimber = Nimber::Unknown;
        self.status = Some("cache cleared".to_owned());
    }

    fn change_threads(&mut self, delta: isize) {
        let threads = self
            .evaluator
            .threads()
            .saturating_add_signed(delta)
            .clamp(1, MAX_SOLVER_THREADS);
        self.evaluator.set_threads(threads);
        self.status = Some(format!("solver threads: {threads}; cache kept"));
    }

    fn save_cache(&mut self) {
        let path = &self.config.cache_path;
        let saved = cache::save(&self.evaluator, path).map(|n| format!("saved {n} entries to"));
        self.status = Some(file_status(path, saved, "save cache to"));
    }

    fn load_cache(&mut self) {
        let path = &self.config.cache_path;
        let loaded = cache::load(&self.evaluator, path).map(|n| format!("loaded {n} entries from"));
        self.status = Some(file_status(path, loaded, "load cache from"));
    }

    fn save_maze(&mut self) {
        let path = &self.config.maze_path;
        let text = self.maze.to_string();
        let saved = write_atomically(path, |out| out.write_all(text.as_bytes()))
            .map(|()| "saved the board to".into());
        self.status = Some(file_status(path, saved, "save the board to"));
    }

    fn load_maze(&mut self) {
        let path = self.config.maze_path.clone();
        let loaded = read_maze(&path).map(|maze| {
            self.replace_maze(maze);
            "loaded the board from".into()
        });
        self.status = Some(file_status(&path, loaded, "load the board from"));
    }

    fn clamp_cursor(&mut self) {
        let (rows, cols) = self
            .target_dimensions_for(self.target)
            .expect("the target fits the maze");
        self.cursor.row = self.cursor.row.min(rows - 1);
        self.cursor.col = self.cursor.col.min(cols - 1);
    }

    /// The positions of `target` in the maze, `None` if it has none.
    fn target_dimensions_for(&self, target: Target) -> Option<(usize, usize)> {
        let (rows, cols) = (self.maze.rows(), self.maze.cols());
        let (rows, cols) = match target {
            Target::Node => (rows, cols),
            Target::Wall(Axis::Horizontal) => (rows, cols - 1),
            Target::Wall(Axis::Vertical) => (rows - 1, cols),
        };
        (rows > 0 && cols > 0).then_some((rows, cols))
    }

    /// Applies an editing key; `None` keeps editing.
    fn handle(&mut self, key: KeyCode) -> Option<Next> {
        if let Some((rows, cols)) = direction(key) {
            self.move_cursor(rows, cols);
            return None;
        }
        match key {
            KeyCode::Tab => self.cycle_target(),
            KeyCode::Char(' ') => self.toggle_current(),
            KeyCode::Char('c') => self.clear_cache(),
            KeyCode::Char('S') => self.save_cache(),
            KeyCode::Char('L') => self.load_cache(),
            KeyCode::Char('W') => self.save_maze(),
            KeyCode::Char('R') => self.load_maze(),
            KeyCode::Char('[') => self.change_threads(-1),
            KeyCode::Char(']') => self.change_threads(1),
            KeyCode::Char('r') => self.replace_maze(Maze::demo()),
            KeyCode::Char('o') => self.replace_maze(Maze::open(self.maze.rows(), self.maze.cols())),
            KeyCode::Char('+' | '=') => self.resize(1, 0),
            KeyCode::Char('-') => self.resize(-1, 0),
            KeyCode::Char('>' | '.') => self.resize(0, 1),
            KeyCode::Char('<' | ',') => self.resize(0, -1),
            _ => return leave(key),
        }
        None
    }

    fn draw(&self, computing: Option<&Progress>) -> Frame {
        let maze = &self.maze;
        let mut frame = Frame::new();
        frame
            .colored(Color::Cyan, "NIM LIGHT — editor")
            .line()
            .text(format!(
                "{}×{}  target: {}  nodes: {}",
                maze.rows(),
                maze.cols(),
                self.target.name(),
                maze.alive_count(),
            ))
            .line()
            .text("Move arrows/hjkl · Tab target · Space toggle · n nimber · c clear cache")
            .line()
            .text("S/L save/load cache · W/R save/load board · [/] threads · +/- rows · </> cols")
            .line()
            .text("r demo · o open · m/Esc menu · q quit")
            .line()
            .line();

        let glyph = |cell: Cell| {
            let alive = maze.is_alive(cell);
            if self.target == Target::Node && cell == self.cursor {
                (Color::White, if alive { '◉' } else { '⊗' })
            } else if alive {
                (Color::Green, '•')
            } else {
                (Color::DarkGrey, '×')
            }
        };
        let wall_cursor = match self.target {
            Target::Node => None,
            Target::Wall(axis) => Some((self.cursor, axis)),
        };
        draw_maze(&mut frame, maze, glyph, wall_cursor);
        frame.line();

        let (color, text) = match (computing, &self.nimber) {
            (Some(progress), _) if progress.cancelling => (Color::Yellow, "Cancelling...".into()),
            (Some(_), _) => (Color::Yellow, "Computing nimber...  Esc/x: cancel".into()),
            (None, Nimber::Unknown) => (
                Color::Reset,
                "nimber: not computed for this edit state".into(),
            ),
            (None, Nimber::Current(report)) => (
                if report.nimber == 0 {
                    Color::Green
                } else {
                    Color::Magenta
                },
                format!(
                    "nimber: {}\n{} nodes, {} lines, {} part{}; solved in {:.2?}",
                    report.nimber,
                    report.cells,
                    report.lines,
                    report.parts,
                    if report.parts == 1 { "" } else { "s" },
                    report.elapsed
                ),
            ),
            (None, Nimber::Stale(report)) => (
                Color::DarkGrey,
                format!(
                    "nimber: stale after edits; previous value was {}",
                    report.nimber
                ),
            ),
            (None, Nimber::Cancelled) => (
                Color::Yellow,
                "nimber: cancelled; finished cache entries were kept".into(),
            ),
            (None, Nimber::TooManyCells(too_many)) => {
                (Color::Yellow, format!("nimber: {too_many}"))
            }
        };
        for line in text.lines() {
            frame.colored(color, line).line();
        }
        solver::stats_line(&mut frame, &self.evaluator, computing);
        if let Some(status) = &self.status {
            frame.colored(Color::DarkGrey, status).line();
        }
        frame
    }
}

/// The status line after a file action on `path`: `done` describes a success,
/// `failed` names the action that failed.
fn file_status(path: &Path, done: Result<String, impl Display>, failed: &str) -> String {
    match done {
        Ok(done) => format!("{done} {}", path.display()),
        Err(error) => format!("failed to {failed} {}: {error}", path.display()),
    }
}

fn read_maze(path: &Path) -> Result<Maze, Box<dyn std::error::Error>> {
    Ok(fs::read_to_string(path)?.parse()?)
}

pub fn edit(stdout: &mut impl Write, editor: &mut Editor) -> io::Result<Next> {
    loop {
        editor.draw(None).present(stdout)?;
        let Some(key) = read_key()? else { continue };
        if key == KeyCode::Char('n') {
            if evaluate(stdout, editor)? {
                return Ok(Next::Quit);
            }
        } else if let Some(next) = editor.handle(key) {
            return Ok(next);
        }
    }
}

/// Computes the nimber of the editor's maze. Returns whether the user asked
/// to quit meanwhile.
fn evaluate(stdout: &mut impl Write, editor: &mut Editor) -> io::Result<bool> {
    let compiled = match Compiled::new(&editor.maze) {
        Ok(compiled) => compiled,
        Err(too_many) => {
            editor.nimber = Nimber::TooManyCells(too_many);
            return Ok(false);
        }
    };
    let started = Instant::now();
    let shown: &Editor = editor;
    let run = solver::run(
        stdout,
        &shown.evaluator,
        |cancel| analysis::nimber(&shown.evaluator, &compiled.position, cancel),
        |stdout, progress| shown.draw(Some(progress)).present(stdout),
    )?;
    editor.nimber = match run.result {
        Ok(nimber) => Nimber::Current(Report {
            nimber,
            elapsed: started.elapsed(),
            cells: compiled.position.nodes().count_ones() as usize,
            lines: compiled.position.lines().len(),
            parts: compiled.position.parts().len(),
        }),
        Err(Cancelled) => Nimber::Cancelled,
    };
    Ok(run.quit)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::file::tests::TempDir;

    fn editor_in(dir: &TempDir) -> Editor {
        Editor::new(Config {
            cache_path: dir.0.join("nim_light.cache"),
            maze_path: dir.0.join("nim_light.maze"),
            maze: None,
        })
    }

    fn keys(editor: &mut Editor, keys: &str) {
        for key in keys.chars() {
            assert_eq!(editor.handle(KeyCode::Char(key)), None, "{key}");
        }
    }

    #[test]
    fn editing_walls_and_nodes() {
        let dir = TempDir::new("editor-edit");
        let mut editor = editor_in(&dir);
        keys(&mut editor, "o ");
        assert!(!editor.maze.is_alive(Cell::new(0, 0)));
        editor.handle(KeyCode::Tab);
        assert_eq!(editor.target, Target::Wall(Axis::Horizontal));
        keys(&mut editor, "llllll ");
        assert_eq!(editor.cursor, Cell::new(0, 3));
        assert!(!editor.maze.connected(Cell::new(0, 3), Axis::Horizontal));
        editor.handle(KeyCode::Tab);
        keys(&mut editor, "jjjjjj ");
        assert_eq!(editor.cursor, Cell::new(2, 3));
        assert!(!editor.maze.connected(Cell::new(2, 3), Axis::Vertical));
        editor.handle(KeyCode::Tab);
        assert_eq!(editor.target, Target::Node);
    }

    #[test]
    fn resizing_keeps_the_cursor_and_target_valid() {
        let dir = TempDir::new("editor-resize");
        let mut editor = editor_in(&dir);
        editor.handle(KeyCode::Tab);
        keys(&mut editor, "jjjlll");
        keys(&mut editor, "--");
        assert_eq!((editor.maze.rows(), editor.maze.cols()), (2, 5));
        assert_eq!(editor.target, Target::Wall(Axis::Horizontal));
        assert_eq!(editor.cursor, Cell::new(1, 3));
        // Down to a single column there is no vertical wall left to edit.
        keys(&mut editor, "<<<<<<");
        assert_eq!(editor.maze.cols(), 1);
        assert_eq!(editor.target, Target::Node);
        assert_eq!(editor.cursor, Cell::new(1, 0));
        keys(&mut editor, "---");
        editor.handle(KeyCode::Tab);
        assert_eq!(editor.target, Target::Node);
        assert_eq!(editor.maze, Maze::open(1, 1));
        keys(&mut editor, "+>");
        assert_eq!(editor.maze, Maze::open(2, 2));
    }

    #[test]
    fn edits_make_reports_stale() {
        let dir = TempDir::new("editor-stale");
        let mut editor = editor_in(&dir);
        editor.nimber = Nimber::Current(Report {
            nimber: 20,
            elapsed: Duration::ZERO,
            cells: 20,
            lines: 9,
            parts: 1,
        });
        assert!(editor.draw(None).plain().contains("nimber: 20"));
        keys(&mut editor, " ");
        assert!(matches!(
            editor.nimber,
            Nimber::Stale(Report { nimber: 20, .. })
        ));
        assert!(editor.draw(None).plain().contains("previous value was 20"));
        keys(&mut editor, "c");
        assert!(matches!(editor.nimber, Nimber::Unknown));
    }

    #[test]
    fn boards_and_caches_persist() {
        let dir = TempDir::new("editor-files");
        let mut editor = editor_in(&dir);
        keys(&mut editor, "R");
        assert!(
            editor
                .status
                .as_ref()
                .unwrap()
                .starts_with("failed to load the board")
        );
        assert_eq!(editor.maze, Maze::demo());

        keys(&mut editor, " W");
        let saved = editor.maze.clone();
        keys(&mut editor, "o");
        assert_ne!(editor.maze, saved);
        keys(&mut editor, "R");
        assert_eq!(editor.maze, saved);

        fs::write(&editor.config.maze_path, "not a maze").unwrap();
        keys(&mut editor, "R");
        assert!(editor.status.as_ref().unwrap().contains("line 1"));
        assert_eq!(editor.maze, saved);

        let parts = Compiled::new(&saved).unwrap().position.parts();
        let nimber = editor.evaluator.nimber(&parts);
        keys(&mut editor, "Sc");
        assert_eq!(editor.evaluator.cached_nimber(&parts), None);
        keys(&mut editor, "L");
        assert_eq!(editor.evaluator.cached_nimber(&parts), Some(nimber));
    }
}
