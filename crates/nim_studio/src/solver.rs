//! Background solving.
//!
//! Systems state what they would like to know each frame by pushing
//! [`Query`]s, most important first, into [`Demand`]. [`run_solver`] keeps at
//! most one query running on a worker thread, cancels it as soon as nobody
//! wants it any more, and stores answers. All queries share one evaluator,
//! so its cache makes repeated and related questions cheap.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use bevy::prelude::*;
use impartial::{Cancelled, Stats};
use taking_game::analysis::{self, Analysis};
use taking_game::{Evaluator, Nodes, Position};

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Query {
    /// The nimber of a position and of every move from it.
    Analyse(Position),
    /// Only the nimber of a position.
    Nimber(Position),
    /// The move the bot plays in a position.
    BotMove(Position),
}

impl Query {
    pub fn describe(&self) -> &'static str {
        match self {
            Query::Analyse(_) => "Analysing the position",
            Query::Nimber(_) => "Computing nimber",
            Query::BotMove(_) => "Bot is thinking",
        }
    }
}

enum Answer {
    Analysis(Analysis),
    Nimber(usize),
    BotMove(Option<Nodes>),
}

struct Job {
    query: Query,
    cancel: Arc<AtomicBool>,
    handle: JoinHandle<Result<Answer, Cancelled>>,
    started: Instant,
}

/// The queries wanted this frame, most important first.
#[derive(Resource, Default)]
pub struct Demand(pub Vec<Query>);

impl Demand {
    pub fn push(&mut self, query: Query) {
        if !self.0.contains(&query) {
            self.0.push(query);
        }
    }
}

#[derive(Resource)]
pub struct Solver {
    evaluator: Arc<Evaluator>,
    analyses: HashMap<Position, Analysis>,
    nimbers: HashMap<Position, usize>,
    bot_moves: HashMap<Position, Option<Nodes>>,
    job: Option<Job>,
    /// Queries the user cancelled; not restarted until resumed.
    stopped: HashSet<Query>,
    /// The last finished query and how long it took.
    pub last: Option<(&'static str, Duration)>,
}

impl Default for Solver {
    fn default() -> Self {
        // Leave a core for the user interface.
        let threads =
            std::thread::available_parallelism().map_or(1, |n| n.get().saturating_sub(1).max(1));
        Self {
            evaluator: Arc::new(Evaluator::with_threads(threads)),
            analyses: HashMap::new(),
            nimbers: HashMap::new(),
            bot_moves: HashMap::new(),
            job: None,
            stopped: HashSet::new(),
            last: None,
        }
    }
}

impl Solver {
    pub fn analysis(&self, position: &Position) -> Option<&Analysis> {
        self.analyses.get(position)
    }

    pub fn nimber(&self, position: &Position) -> Option<usize> {
        if position.is_empty() {
            return Some(0);
        }
        self.nimbers
            .get(position)
            .copied()
            .or_else(|| self.analyses.get(position).map(|analysis| analysis.nimber))
    }

    /// The bot's move, once known: a winning move if there is one, otherwise
    /// the smallest move (as [`analysis::bot_move`] chooses).
    pub fn bot_move(&self, position: &Position) -> Option<Option<Nodes>> {
        if let Some(&take) = self.bot_moves.get(position) {
            return Some(take);
        }
        let analysis = self.analyses.get(position)?;
        Some(analysis.winning_moves().next().or_else(|| {
            analysis
                .moves
                .iter()
                .map(|&(take, _)| take)
                .min_by_key(|take| (take.count_ones(), *take))
        }))
    }

    /// The running query and how long it has been running.
    pub fn running(&self) -> Option<(&Query, Duration)> {
        self.job
            .as_ref()
            .map(|job| (&job.query, job.started.elapsed()))
    }

    pub fn stats(&self) -> Stats {
        self.evaluator.stats()
    }

    pub fn is_stopped(&self, query: &Query) -> bool {
        self.stopped.contains(query)
    }

    pub fn has_stopped(&self) -> bool {
        !self.stopped.is_empty()
    }

    /// Cancels the running query and keeps it from restarting.
    pub fn stop(&mut self) {
        if let Some(job) = self.job.take() {
            job.cancel.store(true, Ordering::Relaxed);
            self.stopped.insert(job.query);
        }
    }

    /// Allows all stopped queries to run again.
    pub fn resume(&mut self) {
        self.stopped.clear();
    }

    /// Forgets everything computed so far.
    pub fn clear_cache(&mut self) {
        self.cancel();
        self.evaluator.clear();
        self.analyses.clear();
        self.nimbers.clear();
        self.bot_moves.clear();
        self.last = None;
    }

    fn cancel(&mut self) {
        if let Some(job) = self.job.take() {
            // The thread notices soon and exits; work it finished stays cached.
            job.cancel.store(true, Ordering::Relaxed);
        }
    }

    fn is_answered(&self, query: &Query) -> bool {
        match query {
            Query::Analyse(position) => self.analyses.contains_key(position),
            Query::Nimber(position) => self.nimber(position).is_some(),
            Query::BotMove(position) => self.bot_move(position).is_some(),
        }
    }

    fn start(&mut self, query: Query) {
        let cancel = Arc::new(AtomicBool::new(false));
        let evaluator = Arc::clone(&self.evaluator);
        let (task, flag) = (query.clone(), Arc::clone(&cancel));
        let handle = std::thread::Builder::new()
            .name("solver".into())
            .spawn(move || match task {
                Query::Analyse(position) => {
                    analysis::analyse(&evaluator, &position, &flag).map(Answer::Analysis)
                }
                Query::Nimber(position) => {
                    analysis::nimber(&evaluator, &position, &flag).map(Answer::Nimber)
                }
                Query::BotMove(position) => {
                    analysis::bot_move(&evaluator, &position, &flag).map(Answer::BotMove)
                }
            })
            .expect("spawning a solver thread");
        self.job = Some(Job {
            query,
            cancel,
            handle,
            started: Instant::now(),
        });
    }

    /// Collects the answer of a finished job.
    fn poll(&mut self) {
        if !self
            .job
            .as_ref()
            .is_some_and(|job| job.handle.is_finished())
        {
            return;
        }
        let job = self.job.take().expect("checked above");
        let elapsed = job.started.elapsed();
        match job.handle.join() {
            Ok(Ok(answer)) => {
                self.last = Some((job.query.describe(), elapsed));
                match (job.query, answer) {
                    (Query::Analyse(position), Answer::Analysis(analysis)) => {
                        self.analyses.insert(position, analysis);
                    }
                    (Query::Nimber(position), Answer::Nimber(nimber)) => {
                        self.nimbers.insert(position, nimber);
                    }
                    (Query::BotMove(position), Answer::BotMove(take)) => {
                        self.bot_moves.insert(position, take);
                    }
                    _ => unreachable!("answers match their queries"),
                }
            }
            Ok(Err(Cancelled)) => {}
            Err(_) => {
                error!("the solver panicked on {:?}", job.query);
                self.stopped.insert(job.query);
            }
        }
    }
}

/// Starts, cancels and collects solver jobs according to this frame's demand.
pub fn run_solver(mut solver: ResMut<Solver>, mut demand: ResMut<Demand>) {
    solver.poll();
    solver.stopped.retain(|query| demand.0.contains(query));
    let wanted: Vec<Query> = demand
        .0
        .drain(..)
        .filter(|query| !solver.is_answered(query) && !solver.is_stopped(query))
        .collect();
    if solver
        .job
        .as_ref()
        .is_some_and(|job| !wanted.contains(&job.query))
    {
        solver.cancel();
    }
    if solver.job.is_none()
        && let Some(query) = wanted.into_iter().next()
    {
        solver.start(query);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use taking_game::Builder;

    /// Runs each query to completion, one after the other.
    fn settle(solver: &mut Solver, queries: Vec<Query>) {
        for query in queries {
            if !solver.is_answered(&query) {
                solver.start(query.clone());
                while solver.job.is_some() {
                    std::thread::sleep(Duration::from_millis(2));
                    solver.poll();
                }
            }
            assert!(solver.is_answered(&query), "{query:?}");
        }
    }

    #[test]
    fn answers_queries_in_the_background() {
        let mut solver = Solver::default();
        let heaps = Builder::heap(3).sum(&Builder::heap(5)).build();
        let rect = Builder::rect(3, 3).build();
        settle(
            &mut solver,
            vec![
                Query::Analyse(heaps.clone()),
                Query::Nimber(rect.clone()),
                Query::BotMove(rect.clone()),
            ],
        );
        assert_eq!(solver.nimber(&heaps), Some(3 ^ 5));
        assert_eq!(solver.analysis(&heaps).unwrap().winning_moves().count(), 1);
        assert_eq!(solver.nimber(&rect), Some(0));
        assert_eq!(
            solver.bot_move(&rect).unwrap().map(u128::count_ones),
            Some(1)
        );
        // A bot move can also be read off an analysis.
        let take = solver.bot_move(&heaps).unwrap().unwrap();
        settle(&mut solver, vec![Query::Nimber(heaps.play(take))]);
        assert_eq!(solver.nimber(&heaps.play(take)), Some(0));
    }

    #[test]
    fn stopping_cancels_and_suppresses() {
        let mut solver = Solver::default();
        let big = Builder::rect(6, 7).build();
        let query = Query::Nimber(big);
        solver.start(query.clone());
        solver.stop();
        assert!(solver.running().is_none());
        assert!(solver.is_stopped(&query));
        let mut demand = Demand(vec![query.clone()]);
        run_solver_once(&mut solver, &mut demand);
        assert!(solver.running().is_none());
        solver.resume();
        let mut demand = Demand(vec![query]);
        run_solver_once(&mut solver, &mut demand);
        assert!(solver.running().is_some());
        solver.clear_cache();
        assert!(solver.running().is_none());
    }

    fn run_solver_once(solver: &mut Solver, demand: &mut Demand) {
        let mut world = World::new();
        world.insert_resource(std::mem::take(solver));
        world.insert_resource(std::mem::take(demand));
        world.run_system_cached(run_solver).unwrap();
        *solver = world.remove_resource().unwrap();
    }
}
