//! The terminal interface: menu, games and the level editor.

mod editor;
mod play;
mod screen;
mod solver;

use std::{
    io::{self, Write},
    path::PathBuf,
};

use crossterm::{
    cursor::{Hide, Show},
    event::{self, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers},
    execute,
    style::Color,
    terminal::{
        Clear, ClearType, EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode,
        enable_raw_mode,
    },
};

use crate::{
    board::Maze,
    game::{
        Game,
        PlayerKind::{self, Human, SolverCpu},
    },
};
use editor::Editor;
use screen::Frame;

/// Where the interface keeps its files and what it starts with.
#[derive(Clone, Debug)]
pub struct Config {
    /// The solver cache file used by `S` and `L` in the editor.
    pub cache_path: PathBuf,
    /// The maze file used by `W` and `R` in the editor.
    pub maze_path: PathBuf,
    /// The board to start with, the demo board if `None`.
    pub maze: Option<Maze>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            cache_path: "nim_light.cache".into(),
            maze_path: "nim_light.maze".into(),
            maze: None,
        }
    }
}

pub fn run(config: Config) -> io::Result<()> {
    let _terminal = TerminalGuard::enter()?;
    let mut stdout = io::stdout();
    let mut editor = Editor::new(config);
    let mut notice = None;

    loop {
        let Some(choice) = menu(&mut stdout, &editor.maze, notice.take())? else {
            return Ok(());
        };
        let next = match choice {
            MenuChoice::Editor => editor::edit(&mut stdout, &mut editor)?,
            MenuChoice::Game(_) if editor.maze.alive_count() == 0 => {
                notice = Some("The board has no live nodes: add some in the editor first.");
                continue;
            }
            MenuChoice::Game(players) => {
                let game = Game::new(editor.maze.clone(), players);
                play::play(&mut stdout, game, &editor.evaluator)?
            }
        };
        if let Next::Quit = next {
            return Ok(());
        }
    }
}

/// Where a screen hands control after it is done.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Next {
    Menu,
    Quit,
}

struct TerminalGuard;

impl TerminalGuard {
    fn enter() -> io::Result<Self> {
        enable_raw_mode()?;
        // Restore the terminal even if entering the alternate screen fails.
        let guard = Self;
        execute!(io::stdout(), EnterAlternateScreen, Hide)?;
        Ok(guard)
    }
}

impl Drop for TerminalGuard {
    fn drop(&mut self) {
        let _ = execute!(io::stdout(), Show, LeaveAlternateScreen);
        let _ = disable_raw_mode();
    }
}

enum MenuChoice {
    Game([PlayerKind; 2]),
    Editor,
}

fn menu(
    stdout: &mut impl Write,
    maze: &Maze,
    mut notice: Option<&str>,
) -> io::Result<Option<MenuChoice>> {
    loop {
        let mut frame = Frame::new();
        frame
            .colored(Color::Cyan, "NIM LIGHT")
            .line()
            .line()
            .text("Take one or more nodes from one corridor. Last move wins.")
            .line()
            .line()
            .colored(
                Color::DarkGrey,
                format!(
                    "Board: {}×{}, {} live nodes",
                    maze.rows(),
                    maze.cols(),
                    maze.alive_count()
                ),
            )
            .line()
            .line();
        for item in [
            "  1  Human vs human",
            "  2  Human vs solver CPU",
            "  3  Level editor / solver",
            "  4  Solver CPU vs human (CPU moves first)",
            "",
            "  q  Quit",
        ] {
            frame.text(item).line();
        }
        if let Some(notice) = notice {
            frame.line().colored(Color::Yellow, notice).line();
        }
        frame.present(stdout)?;

        let Some(key) = read_key()? else { continue };
        notice = None;
        return Ok(Some(match key {
            KeyCode::Char('1') => MenuChoice::Game([Human, Human]),
            KeyCode::Char('2') => MenuChoice::Game([Human, SolverCpu]),
            KeyCode::Char('3') => MenuChoice::Editor,
            KeyCode::Char('4') => MenuChoice::Game([SolverCpu, Human]),
            KeyCode::Char('q') | KeyCode::Esc => return Ok(None),
            _ => continue,
        }));
    }
}

/// Waits for the next key press, `None` for other events. After a resize
/// the screen is cleared, since frames only overwrite what they cover.
fn read_key() -> io::Result<Option<KeyCode>> {
    Ok(match event::read()? {
        Event::Key(key) => key_code(key),
        Event::Resize(..) => {
            execute!(io::stdout(), Clear(ClearType::All))?;
            None
        }
        _ => None,
    })
}

/// The key a press means. Raw mode delivers Ctrl+C as a key, so it reads as
/// `q` (quit) rather than `c`, which clears the cache in the editor; other
/// Ctrl and Alt chords are ignored.
fn key_code(key: KeyEvent) -> Option<KeyCode> {
    if !matches!(key.kind, KeyEventKind::Press | KeyEventKind::Repeat) {
        return None;
    }
    let chord = key.modifiers & (KeyModifiers::CONTROL | KeyModifiers::ALT);
    match key.code {
        _ if chord.is_empty() => Some(key.code),
        KeyCode::Char('c') if chord == KeyModifiers::CONTROL => Some(KeyCode::Char('q')),
        _ => None,
    }
}

/// The cursor step of an arrow or hjkl key.
fn direction(key: KeyCode) -> Option<(isize, isize)> {
    match key {
        KeyCode::Up | KeyCode::Char('k') => Some((-1, 0)),
        KeyCode::Down | KeyCode::Char('j') => Some((1, 0)),
        KeyCode::Left | KeyCode::Char('h') => Some((0, -1)),
        KeyCode::Right | KeyCode::Char('l') => Some((0, 1)),
        _ => None,
    }
}

/// Where `m`, Esc and `q` lead from a screen.
fn leave(key: KeyCode) -> Option<Next> {
    match key {
        KeyCode::Char('m') | KeyCode::Esc => Some(Next::Menu),
        KeyCode::Char('q') => Some(Next::Quit),
        _ => None,
    }
}

fn player_color(player: usize) -> Color {
    if player == 0 {
        Color::Cyan
    } else {
        Color::Magenta
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn control_c_quits_and_other_chords_are_ignored() {
        let press = |code, modifiers| key_code(KeyEvent::new(code, modifiers));
        assert_eq!(
            press(KeyCode::Char('c'), KeyModifiers::CONTROL),
            Some(KeyCode::Char('q'))
        );
        assert_eq!(
            press(KeyCode::Char('c'), KeyModifiers::NONE),
            Some(KeyCode::Char('c'))
        );
        assert_eq!(
            press(KeyCode::Char('S'), KeyModifiers::SHIFT),
            Some(KeyCode::Char('S'))
        );
        assert_eq!(press(KeyCode::Char('l'), KeyModifiers::CONTROL), None);
        assert_eq!(press(KeyCode::Char('n'), KeyModifiers::ALT), None);
        let mut release = KeyEvent::new(KeyCode::Char('n'), KeyModifiers::NONE);
        release.kind = KeyEventKind::Release;
        assert_eq!(key_code(release), None);
    }
}
