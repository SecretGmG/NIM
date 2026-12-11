//! The terminal interface: menu, games and the level editor.

use std::{
    io::{self, Write},
    sync::atomic::{AtomicBool, Ordering},
    thread,
    time::{Duration, Instant},
};

use crossterm::{
    cursor::{Hide, MoveTo, Show},
    event::{self, Event, KeyCode, KeyEvent, KeyEventKind},
    execute, queue,
    style::{Color, Print, ResetColor, SetForegroundColor},
    terminal::{
        Clear, ClearType, EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode,
        enable_raw_mode,
    },
};
use impartial::Cancelled;
use taking_game::{Evaluator, MAX_NODES, analysis};

use crate::{
    board::{Axis, Cell, Maze},
    cache,
    game::{Compiled, Game, Move, PlayerKind, Random, TooManyCells, random_move},
};

struct TerminalGuard;

impl TerminalGuard {
    fn enter() -> io::Result<Self> {
        enable_raw_mode()?;
        execute!(io::stdout(), EnterAlternateScreen, Hide)?;
        Ok(Self)
    }
}

impl Drop for TerminalGuard {
    fn drop(&mut self) {
        let _ = disable_raw_mode();
        let _ = execute!(io::stdout(), Show, LeaveAlternateScreen);
    }
}

#[derive(Clone, Copy)]
enum MenuChoice {
    HumanVsHuman,
    HumanVsCpu,
    Editor,
}

struct Selection {
    cursor: Cell,
    axis: Axis,
    cells: Vec<Cell>,
}

impl Selection {
    fn new() -> Self {
        Self {
            cursor: Cell::new(0, 0),
            axis: Axis::Horizontal,
            cells: Vec::new(),
        }
    }

    fn corridor(&self, maze: &Maze) -> Vec<Cell> {
        maze.corridor(self.cursor, self.axis)
    }

    fn move_cursor(&mut self, maze: &Maze, row_delta: isize, col_delta: isize) {
        let old_corridor = self.corridor(maze);
        self.cursor.row = self
            .cursor
            .row
            .saturating_add_signed(row_delta)
            .min(maze.rows() - 1);
        self.cursor.col = self
            .cursor
            .col
            .saturating_add_signed(col_delta)
            .min(maze.cols() - 1);
        if self.corridor(maze) != old_corridor {
            self.cells.clear();
        }
    }

    fn toggle_axis(&mut self) {
        self.axis = self.axis.toggled();
        self.cells.clear();
    }

    fn toggle_current(&mut self, maze: &Maze) {
        if !maze.is_alive(self.cursor) {
            return;
        }
        if let Some(index) = self.cells.iter().position(|&cell| cell == self.cursor) {
            self.cells.swap_remove(index);
        } else {
            self.cells.push(self.cursor);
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

    fn select_cell(&mut self, cell: Cell) {
        if !self.cells.contains(&cell) {
            self.cells.push(cell);
        }
    }

    fn deselect_cell(&mut self, cell: Cell) {
        if let Some(index) = self.cells.iter().position(|&selected| selected == cell) {
            self.cells.swap_remove(index);
        }
    }

    fn take_move(&mut self) -> Option<Move> {
        if self.cells.is_empty() {
            return None;
        }
        Some(Move {
            axis: self.axis,
            anchor: self.cursor,
            cells: std::mem::take(&mut self.cells),
        })
    }
}

struct LastSpace {
    at: Instant,
    corridor: Vec<Cell>,
    sweep_select: bool,
}

const DOUBLE_SPACE_WINDOW: Duration = Duration::from_millis(350);
const SWEEP_FRAME: Duration = Duration::from_millis(28);
const SOLVER_REFRESH: Duration = Duration::from_millis(350);
const MAX_SOLVER_THREADS: usize = 256;
const CACHE_FILE: &str = "nim_light.cache";

pub fn run() -> io::Result<()> {
    let _terminal = TerminalGuard::enter()?;
    let mut stdout = io::stdout();
    let mut editor = Editor::new();

    while let Some(choice) = menu(&mut stdout)? {
        let next = match choice {
            MenuChoice::HumanVsHuman => {
                let mut game = Game::human_vs_human_on(editor.maze.clone());
                play_game(&mut stdout, &mut game, &editor.evaluator)?
            }
            MenuChoice::HumanVsCpu => {
                let mut game = Game::human_vs_cpu_on(editor.maze.clone());
                play_game(&mut stdout, &mut game, &editor.evaluator)?
            }
            MenuChoice::Editor => edit_board(&mut stdout, &mut editor)?,
        };
        if let PostGame::Quit = next {
            break;
        }
    }
    Ok(())
}

fn menu(stdout: &mut impl Write) -> io::Result<Option<MenuChoice>> {
    loop {
        queue!(
            stdout,
            MoveTo(0, 0),
            Clear(ClearType::All),
            SetForegroundColor(Color::Cyan),
            Print("NIM LIGHT\r\n\r\n"),
            ResetColor,
            Print("Take one or more nodes from one corridor. Last move wins.\r\n\r\n"),
            Print("  1  Human vs human\r\n"),
            Print("  2  Human vs solver CPU\r\n"),
            Print("  3  Level editor / solver\r\n\r\n"),
            Print("  q  Quit\r\n")
        )?;
        stdout.flush()?;

        if let Event::Key(key) = event::read()?
            && is_press(key)
        {
            match key.code {
                KeyCode::Char('1') => return Ok(Some(MenuChoice::HumanVsHuman)),
                KeyCode::Char('2') => return Ok(Some(MenuChoice::HumanVsCpu)),
                KeyCode::Char('3') => return Ok(Some(MenuChoice::Editor)),
                KeyCode::Char('q') | KeyCode::Esc => return Ok(None),
                _ => {}
            }
        }
    }
}

/// Live measurements of a running solver, beyond the evaluator's own stats.
struct Progress {
    elapsed: Duration,
    /// Expansions per second since the previous sample.
    rate: f64,
    cancelling: bool,
}

/// Runs `work` on a worker thread while redrawing with `draw`. Esc or `x`
/// cancel the work through its flag; `q` cancels it and requests to quit,
/// which the second value reports.
fn run_solver<W: Write, T: Send>(
    stdout: &mut W,
    evaluator: &Evaluator,
    work: impl FnOnce(&AtomicBool) -> T + Send,
    mut draw: impl FnMut(&mut W, &Progress) -> io::Result<()>,
) -> io::Result<(T, bool)> {
    let cancel = AtomicBool::new(false);
    let started = Instant::now();
    let mut quit = false;
    thread::scope(|scope| {
        let worker = scope.spawn(|| work(&cancel));
        let mut watch = || -> io::Result<()> {
            let mut last = (Instant::now(), evaluator.stats().expanded);
            while !worker.is_finished() {
                let (now, expanded) = (Instant::now(), evaluator.stats().expanded);
                let seconds = now.duration_since(last.0).as_secs_f64().max(1e-3);
                let rate = expanded.saturating_sub(last.1) as f64 / seconds;
                last = (now, expanded);
                let progress = Progress {
                    elapsed: started.elapsed(),
                    rate,
                    cancelling: cancel.load(Ordering::Relaxed),
                };
                draw(stdout, &progress)?;
                if event::poll(SOLVER_REFRESH)?
                    && let Event::Key(key) = event::read()?
                    && is_press(key)
                {
                    match key.code {
                        KeyCode::Esc | KeyCode::Char('x') => cancel.store(true, Ordering::Relaxed),
                        KeyCode::Char('q') => {
                            quit = true;
                            cancel.store(true, Ordering::Relaxed);
                        }
                        _ => {}
                    }
                }
            }
            Ok(())
        };
        let watched = watch();
        if watched.is_err() {
            cancel.store(true, Ordering::Relaxed);
        }
        let result = worker.join().expect("solver worker panicked");
        watched.map(|()| (result, quit))
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum EditTarget {
    Node,
    VerticalWall,
    HorizontalWall,
}

impl EditTarget {
    fn name(self) -> &'static str {
        match self {
            Self::Node => "node",
            Self::VerticalWall => "vertical wall",
            Self::HorizontalWall => "horizontal wall",
        }
    }
}

/// A solved editor position.
#[derive(Clone, Copy)]
struct Report {
    nimber: usize,
    elapsed: Duration,
    cells: usize,
    lines: usize,
    parts: usize,
}

/// What the editor knows about the nimber of its maze.
enum Nimber {
    Unknown,
    Current(Report),
    /// The maze was edited since this report.
    Stale(Report),
    Cancelled,
    TooManyCells(TooManyCells),
}

struct Editor {
    maze: Maze,
    row: usize,
    col: usize,
    target: EditTarget,
    evaluator: Evaluator,
    nimber: Nimber,
    status: Option<String>,
}

impl Editor {
    fn new() -> Self {
        Self {
            maze: Maze::demo(),
            row: 0,
            col: 0,
            target: EditTarget::Node,
            evaluator: Evaluator::new(),
            nimber: Nimber::Unknown,
            status: None,
        }
    }

    fn move_cursor(&mut self, row_delta: isize, col_delta: isize) {
        let (rows, cols) = self.target_dimensions();
        self.row = self.row.saturating_add_signed(row_delta).min(rows - 1);
        self.col = self.col.saturating_add_signed(col_delta).min(cols - 1);
    }

    fn cycle_target(&mut self) {
        self.target = match self.target {
            EditTarget::Node if self.maze.cols() > 1 => EditTarget::VerticalWall,
            EditTarget::Node | EditTarget::VerticalWall if self.maze.rows() > 1 => {
                EditTarget::HorizontalWall
            }
            _ => EditTarget::Node,
        };
        self.clamp_cursor();
    }

    fn toggle_current(&mut self) {
        match self.target {
            EditTarget::Node => self.maze.toggle_alive(Cell::new(self.row, self.col)),
            EditTarget::VerticalWall => self.maze.toggle_vertical_wall(self.row, self.col),
            EditTarget::HorizontalWall => self.maze.toggle_horizontal_wall(self.row, self.col),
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
        self.target = EditTarget::Node;
        self.clamp_cursor();
        self.edited();
    }

    fn resize(&mut self, row_delta: isize, col_delta: isize) {
        let rows = self.maze.rows().saturating_add_signed(row_delta).max(1);
        let cols = self.maze.cols().saturating_add_signed(col_delta).max(1);
        self.replace_maze(self.maze.resized(rows, cols));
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
        self.status = Some(match cache::save(&self.evaluator, CACHE_FILE) {
            Ok(entries) => format!("saved {entries} entries to {CACHE_FILE}"),
            Err(error) => format!("failed to save cache: {error}"),
        });
    }

    fn load_cache(&mut self) {
        self.status = Some(match cache::load(&self.evaluator, CACHE_FILE) {
            Ok(entries) => format!("loaded {entries} entries from {CACHE_FILE}"),
            Err(error) => format!("failed to load cache: {error}"),
        });
    }

    fn clamp_cursor(&mut self) {
        let (rows, cols) = self.target_dimensions();
        self.row = self.row.min(rows - 1);
        self.col = self.col.min(cols - 1);
    }

    fn target_dimensions(&self) -> (usize, usize) {
        match self.target {
            EditTarget::Node => (self.maze.rows(), self.maze.cols()),
            EditTarget::VerticalWall => (self.maze.rows(), self.maze.cols() - 1),
            EditTarget::HorizontalWall => (self.maze.rows() - 1, self.maze.cols()),
        }
    }
}

fn edit_board(stdout: &mut impl Write, editor: &mut Editor) -> io::Result<PostGame> {
    loop {
        render_editor(stdout, editor, None)?;

        if let Event::Key(key) = event::read()?
            && is_press(key)
        {
            match key.code {
                KeyCode::Up | KeyCode::Char('k') => editor.move_cursor(-1, 0),
                KeyCode::Down | KeyCode::Char('j') => editor.move_cursor(1, 0),
                KeyCode::Left | KeyCode::Char('h') => editor.move_cursor(0, -1),
                KeyCode::Right | KeyCode::Char('l') => editor.move_cursor(0, 1),
                KeyCode::Tab => editor.cycle_target(),
                KeyCode::Char(' ') => editor.toggle_current(),
                KeyCode::Char('n') => {
                    if evaluate_editor(stdout, editor)? {
                        return Ok(PostGame::Quit);
                    }
                }
                KeyCode::Char('c') => editor.clear_cache(),
                KeyCode::Char('S') => editor.save_cache(),
                KeyCode::Char('L') => editor.load_cache(),
                KeyCode::Char('[') => editor.change_threads(-1),
                KeyCode::Char(']') => editor.change_threads(1),
                KeyCode::Char('r') => editor.replace_maze(Maze::demo()),
                KeyCode::Char('o') => {
                    editor.replace_maze(Maze::open(editor.maze.rows(), editor.maze.cols()))
                }
                KeyCode::Char('+') | KeyCode::Char('=') => editor.resize(1, 0),
                KeyCode::Char('-') => editor.resize(-1, 0),
                KeyCode::Char('>') | KeyCode::Char('.') => editor.resize(0, 1),
                KeyCode::Char('<') | KeyCode::Char(',') => editor.resize(0, -1),
                KeyCode::Char('m') | KeyCode::Esc => return Ok(PostGame::Menu),
                KeyCode::Char('q') => return Ok(PostGame::Quit),
                _ => {}
            }
        }
    }
}

/// Computes the nimber of the editor's maze. Returns whether the user asked
/// to quit meanwhile.
fn evaluate_editor(stdout: &mut impl Write, editor: &mut Editor) -> io::Result<bool> {
    let compiled = match Compiled::new(&editor.maze) {
        Ok(compiled) => compiled,
        Err(too_many) => {
            editor.nimber = Nimber::TooManyCells(too_many);
            return Ok(false);
        }
    };
    let started = Instant::now();
    let shown: &Editor = editor;
    let (result, quit) = run_solver(
        stdout,
        &shown.evaluator,
        |cancel| analysis::nimber(&shown.evaluator, &compiled.position, cancel),
        |stdout, progress| render_editor(stdout, shown, Some(progress)),
    )?;
    editor.nimber = match result {
        Ok(nimber) => Nimber::Current(Report {
            nimber,
            elapsed: started.elapsed(),
            cells: compiled.position.nodes().count_ones() as usize,
            lines: compiled.position.lines().len(),
            parts: compiled.position.parts().len(),
        }),
        Err(Cancelled) => Nimber::Cancelled,
    };
    Ok(quit)
}

enum PostGame {
    Menu,
    Quit,
}

fn play_game(
    stdout: &mut impl Write,
    game: &mut Game,
    evaluator: &Evaluator,
) -> io::Result<PostGame> {
    let mut selection = Selection::new();
    let mut last_space = None;
    let mut random = Random::seeded_from_clock();
    let initial_maze = game.maze.clone();
    let has_cpu = game
        .players
        .iter()
        .any(|player| player.kind == PlayerKind::SolverCpu);

    loop {
        let panel = has_cpu.then(|| SolverPanel {
            evaluator,
            status: if game.maze.alive_count() > MAX_NODES {
                "Too many live cells for the solver: the CPU plays randomly"
            } else {
                "Solver"
            },
            progress: None,
        });
        render(stdout, game, &selection, panel)?;

        if game.winner.is_some() {
            if let Event::Key(key) = event::read()?
                && is_press(key)
            {
                match key.code {
                    KeyCode::Char('r') => {
                        *game = if has_cpu {
                            Game::human_vs_cpu_on(initial_maze.clone())
                        } else {
                            Game::human_vs_human_on(initial_maze.clone())
                        };
                        selection = Selection::new();
                        last_space = None;
                    }
                    KeyCode::Char('m') | KeyCode::Esc => return Ok(PostGame::Menu),
                    KeyCode::Char('q') => return Ok(PostGame::Quit),
                    _ => {}
                }
            }
            continue;
        }

        if game.current_player().kind == PlayerKind::SolverCpu {
            match run_cpu_turn(stdout, game, &selection, evaluator, &mut random)? {
                CpuTurn::Played => {}
                CpuTurn::Cancelled => return Ok(PostGame::Menu),
                CpuTurn::Quit => return Ok(PostGame::Quit),
            }
            continue;
        }

        if let Event::Key(key) = event::read()?
            && is_press(key)
        {
            match key.code {
                KeyCode::Up | KeyCode::Char('k') => {
                    selection.move_cursor(&game.maze, -1, 0);
                    last_space = None;
                }
                KeyCode::Down | KeyCode::Char('j') => {
                    selection.move_cursor(&game.maze, 1, 0);
                    last_space = None;
                }
                KeyCode::Left | KeyCode::Char('h') => {
                    selection.move_cursor(&game.maze, 0, -1);
                    last_space = None;
                }
                KeyCode::Right | KeyCode::Char('l') => {
                    selection.move_cursor(&game.maze, 0, 1);
                    last_space = None;
                }
                KeyCode::Tab => {
                    selection.toggle_axis();
                    last_space = None;
                }
                KeyCode::Char(' ') => {
                    let corridor = selection.corridor(&game.maze);
                    let is_double_space = last_space.as_ref().is_some_and(|last: &LastSpace| {
                        last.at.elapsed() <= DOUBLE_SPACE_WINDOW && last.corridor == corridor
                    });
                    if is_double_space {
                        let select = last_space
                            .as_ref()
                            .map(|last| last.sweep_select)
                            .unwrap_or_else(|| !selection.corridor_is_fully_selected(&game.maze));
                        animate_corridor_sweep(stdout, game, &mut selection, panel, select)?;
                        last_space = None;
                    } else {
                        let sweep_select = !selection.corridor_is_fully_selected(&game.maze);
                        selection.toggle_current(&game.maze);
                        last_space = Some(LastSpace {
                            at: Instant::now(),
                            corridor,
                            sweep_select,
                        });
                    }
                }
                KeyCode::Enter => {
                    if let Some(movement) = selection.take_move() {
                        game.play(movement)
                            .expect("the UI must only construct legal moves");
                    }
                    last_space = None;
                }
                KeyCode::Esc => {
                    selection.cells.clear();
                    last_space = None;
                }
                KeyCode::Char('m') => return Ok(PostGame::Menu),
                KeyCode::Char('q') => return Ok(PostGame::Quit),
                _ => {}
            }
        }
    }
}

/// The solver status shown below the board in games against the CPU.
#[derive(Clone, Copy)]
struct SolverPanel<'a> {
    evaluator: &'a Evaluator,
    status: &'a str,
    progress: Option<&'a Progress>,
}

enum CpuTurn {
    Played,
    Cancelled,
    Quit,
}

fn run_cpu_turn(
    stdout: &mut impl Write,
    game: &mut Game,
    selection: &Selection,
    evaluator: &Evaluator,
    random: &mut Random,
) -> io::Result<CpuTurn> {
    let movement = match Compiled::new(&game.maze) {
        Err(_) => random_move(&game.maze, random),
        Ok(compiled) => {
            let shown: &Game = game;
            let (result, quit) = run_solver(
                stdout,
                evaluator,
                |cancel| compiled.bot_move(evaluator, cancel),
                |stdout, progress| {
                    let status = if progress.cancelling {
                        "CPU cancelling..."
                    } else {
                        "CPU thinking...  Esc/x: cancel"
                    };
                    let panel = SolverPanel {
                        evaluator,
                        status,
                        progress: Some(progress),
                    };
                    render(stdout, shown, selection, Some(panel))
                },
            )?;
            if quit {
                return Ok(CpuTurn::Quit);
            }
            match result {
                Ok(movement) => movement,
                Err(Cancelled) => return Ok(CpuTurn::Cancelled),
            }
        }
    };
    if let Some(movement) = movement {
        game.play(movement)
            .expect("the CPU must generate a legal move");
    }
    Ok(CpuTurn::Played)
}

fn animate_corridor_sweep(
    stdout: &mut impl Write,
    game: &Game,
    selection: &mut Selection,
    solver_panel: Option<SolverPanel>,
    select: bool,
) -> io::Result<()> {
    let cells = selection.alive_corridor(&game.maze);
    if cells.is_empty() {
        return Ok(());
    }

    for cell in cells {
        if select {
            selection.select_cell(cell);
        } else {
            selection.deselect_cell(cell);
        }
        render(stdout, game, selection, solver_panel)?;
        thread::sleep(SWEEP_FRAME);
    }
    Ok(())
}

fn is_press(key: KeyEvent) -> bool {
    matches!(key.kind, KeyEventKind::Press | KeyEventKind::Repeat)
}

fn player_color(player: usize) -> Color {
    if player == 0 {
        Color::Cyan
    } else {
        Color::Magenta
    }
}

fn render(
    stdout: &mut impl Write,
    game: &Game,
    selection: &Selection,
    solver: Option<SolverPanel>,
) -> io::Result<()> {
    queue!(stdout, MoveTo(0, 0), Clear(ClearType::All))?;

    if let Some(winner) = game.winner {
        queue!(
            stdout,
            SetForegroundColor(Color::Green),
            Print(format!("{} wins!\r\n", game.players[winner].name)),
            ResetColor,
            Print("r: rematch   m/Esc: menu   q: quit\r\n\r\n")
        )?;
    } else {
        queue!(
            stdout,
            Print("Turn: "),
            SetForegroundColor(player_color(game.turn)),
            Print(&game.current_player().name),
            ResetColor,
            Print(format!(
                "    nodes: {}    corridor: {}\r\n",
                game.maze.alive_count(),
                selection.axis.name()
            )),
            Print("Move: arrows/hjkl  Axis: Tab  Select: Space  Sweep: Space×2  Take: Enter\r\n"),
            Print("Esc clears selection  ·  m menu  ·  q quit\r\n\r\n")
        )?;
    }

    render_maze(stdout, &game.maze, selection)?;

    if let Some((player, movement)) = &game.last_move {
        queue!(
            stdout,
            Print("\r\n"),
            SetForegroundColor(player_color(*player)),
            Print(&game.players[*player].name),
            ResetColor,
            Print(format!(
                " took {} node{} from a {} corridor.",
                movement.cells.len(),
                if movement.cells.len() == 1 { "" } else { "s" },
                movement.axis.name()
            ))
        )?;
    }

    if let Some(panel) = solver {
        queue!(
            stdout,
            Print("\r\n\r\n"),
            Print(panel.status),
            Print("\r\n")
        )?;
        render_stats(stdout, panel.evaluator, panel.progress)?;
    }

    stdout.flush()
}

/// One line of solver statistics, with rates while a solver runs.
fn render_stats(
    stdout: &mut impl Write,
    evaluator: &Evaluator,
    progress: Option<&Progress>,
) -> io::Result<()> {
    let stats = evaluator.stats();
    queue!(
        stdout,
        Print(format!(
            "threads {}  cached {}  expanded {}",
            evaluator.threads(),
            stats.cached,
            stats.expanded
        ))
    )?;
    if let Some(progress) = progress {
        queue!(
            stdout,
            Print(format!(
                "  {:.0} expansions/s  elapsed {:.2?}",
                progress.rate, progress.elapsed
            ))
        )?;
    }
    queue!(stdout, Print("\r\n"))
}

fn render_editor(
    stdout: &mut impl Write,
    editor: &Editor,
    computing: Option<&Progress>,
) -> io::Result<()> {
    queue!(
        stdout,
        MoveTo(0, 0),
        Clear(ClearType::All),
        SetForegroundColor(Color::Cyan),
        Print("NIM LIGHT — editor\r\n"),
        ResetColor,
        Print(format!(
            "{}×{}  target: {}  nodes: {}\r\n",
            editor.maze.rows(),
            editor.maze.cols(),
            editor.target.name(),
            editor.maze.alive_count(),
        )),
        Print("Move arrows/hjkl · Tab target · Space toggle · n nimber · c clear cache\r\n"),
        Print("S save cache · L load cache · [/] threads · +/- rows · </> cols\r\n"),
        Print("r demo · o open · m/Esc menu · q quit\r\n\r\n")
    )?;

    render_editor_maze(stdout, editor)?;
    queue!(stdout, Print("\r\n"))?;

    let (color, line) = match (computing, &editor.nimber) {
        (Some(progress), _) if progress.cancelling => (Color::Yellow, "Cancelling...".to_owned()),
        (Some(_), _) => (
            Color::Yellow,
            "Computing nimber...  Esc/x: cancel".to_owned(),
        ),
        (None, Nimber::Unknown) => (
            Color::Reset,
            "nimber: not computed for this edit state".to_owned(),
        ),
        (None, Nimber::Current(report)) => (
            if report.nimber == 0 {
                Color::Green
            } else {
                Color::Magenta
            },
            format!(
                "nimber: {}\r\n{} nodes, {} lines, {} part{}; solved in {:.2?}",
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
            "nimber: cancelled; finished cache entries were kept".to_owned(),
        ),
        (None, Nimber::TooManyCells(too_many)) => (Color::Yellow, format!("nimber: {too_many}")),
    };
    queue!(
        stdout,
        SetForegroundColor(color),
        Print(line),
        ResetColor,
        Print("\r\n")
    )?;
    render_stats(stdout, &editor.evaluator, computing)?;

    if let Some(status) = &editor.status {
        queue!(
            stdout,
            SetForegroundColor(Color::DarkGrey),
            Print(format!("{status}\r\n")),
            ResetColor
        )?;
    }

    stdout.flush()
}

fn render_editor_maze(stdout: &mut impl Write, editor: &Editor) -> io::Result<()> {
    render_editor_horizontal_boundary(stdout, editor, None)?;
    for row in 0..editor.maze.rows() {
        queue!(stdout, Print("│"))?;
        for col in 0..editor.maze.cols() {
            let node_cursor =
                editor.target == EditTarget::Node && editor.row == row && editor.col == col;
            let cell = Cell::new(row, col);

            queue!(stdout, Print(" "))?;
            if node_cursor {
                queue!(
                    stdout,
                    SetForegroundColor(Color::White),
                    Print(if editor.maze.is_alive(cell) {
                        "◉"
                    } else {
                        "⊗"
                    }),
                    ResetColor
                )?;
            } else if editor.maze.is_alive(cell) {
                queue!(
                    stdout,
                    SetForegroundColor(Color::Green),
                    Print("•"),
                    ResetColor
                )?;
            } else {
                queue!(
                    stdout,
                    SetForegroundColor(Color::DarkGrey),
                    Print("×"),
                    ResetColor
                )?;
            }
            queue!(stdout, Print(" "))?;

            let wall_cursor = editor.target == EditTarget::VerticalWall
                && editor.row == row
                && editor.col == col
                && col + 1 < editor.maze.cols();
            let wall = col + 1 == editor.maze.cols() || !editor.maze.connected_right(row, col);
            if wall_cursor {
                queue!(
                    stdout,
                    SetForegroundColor(Color::Yellow),
                    Print(if wall { "┃" } else { "╎" }),
                    ResetColor
                )?;
            } else if wall {
                queue!(stdout, Print("│"))?;
            } else {
                queue!(stdout, Print(" "))?;
            }
        }
        queue!(stdout, Print("\r\n"))?;

        if row + 1 < editor.maze.rows() {
            render_editor_horizontal_boundary(stdout, editor, Some(row))?;
        }
    }
    render_editor_horizontal_boundary(stdout, editor, Some(editor.maze.rows() - 1))
}

fn render_editor_horizontal_boundary(
    stdout: &mut impl Write,
    editor: &Editor,
    above: Option<usize>,
) -> io::Result<()> {
    queue!(stdout, Print("+"))?;
    for col in 0..editor.maze.cols() {
        let wall = match above {
            None => true,
            Some(row) if row + 1 == editor.maze.rows() => true,
            Some(row) => !editor.maze.connected_down(row, col),
        };
        let wall_cursor = matches!(above, Some(row) if row + 1 < editor.maze.rows()
            && editor.target == EditTarget::HorizontalWall
            && editor.row == row
            && editor.col == col);

        if wall_cursor {
            queue!(
                stdout,
                SetForegroundColor(Color::Yellow),
                Print(if wall { "━━━" } else { "┄┄┄" }),
                ResetColor,
                Print("+")
            )?;
        } else {
            queue!(stdout, Print(if wall { "───" } else { "   " }), Print("+"))?;
        }
    }
    queue!(stdout, Print("\r\n"))
}

fn render_maze(stdout: &mut impl Write, maze: &Maze, selection: &Selection) -> io::Result<()> {
    let active_corridor = selection.corridor(maze);

    render_horizontal_boundary(stdout, maze, None)?;
    for row in 0..maze.rows() {
        queue!(stdout, Print("│"))?;
        for col in 0..maze.cols() {
            let cell = Cell::new(row, col);
            let selected = selection.cells.contains(&cell);
            let cursor = selection.cursor == cell;
            let active = active_corridor.contains(&cell);

            queue!(stdout, Print(" "))?;
            if selected {
                queue!(
                    stdout,
                    SetForegroundColor(Color::Yellow),
                    Print("◆"),
                    ResetColor
                )?;
            } else if cursor {
                queue!(
                    stdout,
                    SetForegroundColor(Color::White),
                    Print(if maze.is_alive(cell) { "◉" } else { "⊗" }),
                    ResetColor
                )?;
            } else if maze.is_alive(cell) {
                queue!(
                    stdout,
                    SetForegroundColor(if active {
                        Color::DarkCyan
                    } else {
                        Color::Green
                    }),
                    Print(if active { "●" } else { "•" }),
                    ResetColor
                )?;
            } else {
                queue!(
                    stdout,
                    SetForegroundColor(Color::DarkGrey),
                    Print("×"),
                    ResetColor
                )?;
            }
            queue!(stdout, Print(" "))?;

            if col + 1 == maze.cols() || !maze.connected_right(row, col) {
                queue!(stdout, Print("│"))?;
            } else {
                queue!(stdout, Print(" "))?;
            }
        }
        queue!(stdout, Print("\r\n"))?;

        if row + 1 < maze.rows() {
            render_horizontal_boundary(stdout, maze, Some(row))?;
        }
    }
    render_horizontal_boundary(stdout, maze, Some(maze.rows() - 1))
}

/// `above = None` is the outer top border; the final row is the outer bottom
/// border. Other values describe the boundary below that logical row.
fn render_horizontal_boundary(
    stdout: &mut impl Write,
    maze: &Maze,
    above: Option<usize>,
) -> io::Result<()> {
    queue!(stdout, Print("+"))?;
    for col in 0..maze.cols() {
        let wall = match above {
            None => true,
            Some(row) if row + 1 == maze.rows() => true,
            Some(row) => !maze.connected_down(row, col),
        };
        queue!(stdout, Print(if wall { "───" } else { "   " }), Print("+"))?;
    }
    queue!(stdout, Print("\r\n"))
}
