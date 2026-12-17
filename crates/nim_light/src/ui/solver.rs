//! Running the solver on a worker thread while the interface stays live.

use std::{
    io::{self, Write},
    sync::atomic::{AtomicBool, Ordering},
    thread,
    time::{Duration, Instant},
};

use crossterm::event::{self, KeyCode};
use taking_game::Evaluator;

use super::{read_key, screen::Frame};

/// Results that arrive within this delay show no progress screen at all.
const FIRST_DRAW: Duration = Duration::from_millis(40);
const REFRESH: Duration = Duration::from_millis(350);
/// How often the worker is checked for completion between key presses.
const POLL: Duration = Duration::from_millis(10);

/// Live measurements of a running solver, beyond the evaluator's own stats.
pub struct Progress {
    pub elapsed: Duration,
    /// Expansions per second since the previous sample.
    pub rate: f64,
    pub cancelling: bool,
}

/// How a solver run ended.
pub struct Run<T> {
    pub result: T,
    /// Whether the user asked to quit the program meanwhile.
    pub quit: bool,
}

/// Runs `work` on a worker thread while redrawing with `draw`. Esc or `x`
/// cancel the work through its flag; `q` cancels it and asks to quit.
pub fn run<W: Write, T: Send>(
    stdout: &mut W,
    evaluator: &Evaluator,
    work: impl FnOnce(&AtomicBool) -> T + Send,
    mut draw: impl FnMut(&mut W, &Progress) -> io::Result<()>,
) -> io::Result<Run<T>> {
    let cancel = AtomicBool::new(false);
    let started = Instant::now();
    let mut quit = false;
    thread::scope(|scope| {
        let worker = scope.spawn(|| work(&cancel));
        let mut watch = || -> io::Result<()> {
            let mut sample = (started, evaluator.stats().expanded);
            let mut next_draw = started + FIRST_DRAW;
            while !worker.is_finished() {
                let now = Instant::now();
                if now >= next_draw {
                    let expanded = evaluator.stats().expanded;
                    let seconds = now.duration_since(sample.0).as_secs_f64().max(1e-3);
                    let progress = Progress {
                        elapsed: now.duration_since(started),
                        rate: expanded.saturating_sub(sample.1) as f64 / seconds,
                        cancelling: cancel.load(Ordering::Relaxed),
                    };
                    sample = (now, expanded);
                    next_draw = now + REFRESH;
                    draw(stdout, &progress)?;
                }
                if event::poll(POLL)? {
                    match read_key()? {
                        Some(KeyCode::Esc | KeyCode::Char('x')) => {
                            cancel.store(true, Ordering::Relaxed);
                        }
                        Some(KeyCode::Char('q')) => {
                            quit = true;
                            cancel.store(true, Ordering::Relaxed);
                        }
                        // Show the cancellation, or redraw after a resize.
                        _ => {}
                    }
                    next_draw = next_draw.min(Instant::now());
                }
            }
            Ok(())
        };
        let watched = watch();
        if watched.is_err() {
            cancel.store(true, Ordering::Relaxed);
        }
        let result = worker.join().expect("solver worker panicked");
        watched.map(|()| Run { result, quit })
    })
}

/// One line of solver statistics, with rates while a solver runs.
pub fn stats_line(frame: &mut Frame, evaluator: &Evaluator, progress: Option<&Progress>) {
    let stats = evaluator.stats();
    let mut line = format!(
        "threads {}  cached {}  expanded {}",
        evaluator.threads(),
        stats.cached,
        stats.expanded
    );
    if let Some(progress) = progress {
        line += &format!(
            "  {:.0} expansions/s  elapsed {:.2?}",
            progress.rate, progress.elapsed
        );
    }
    frame.text(line).line();
}
