//! Background solving.
//!
//! Each frame the app states what it would like to know as a list of
//! [`Query`]s, most important first, and passes it to [`Solver::update`].
//! The solver keeps at most one query running on a worker thread, cancels it
//! as soon as nobody wants it any more, and keeps every answer. All queries
//! share one evaluator, so its cache makes repeated and related questions
//! cheap.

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
    /// Only the nimber of a position.
    Nimber(Position),
    /// A winning move of a position, or that there is none. Cheaper than a
    /// nimber: it only asks which positions are zero.
    Winning(Position),
    /// The nimber of a position and of every move from it.
    Analyse(Position),
}

impl Query {
    pub fn describe(&self) -> &'static str {
        match self {
            Query::Nimber(_) => "Computing the nimber",
            Query::Winning(_) => "Looking for a winning move",
            Query::Analyse(_) => "Analysing every move",
        }
    }
}

/// A finished query's answer, with the position it is about.
enum Answer {
    Nimber(Position, usize),
    Winning(Position, Option<Nodes>),
    Analysis(Position, Analysis),
}

struct Job {
    query: Query,
    cancel: Arc<AtomicBool>,
    handle: JoinHandle<Result<Answer, Cancelled>>,
    started: Instant,
}

#[derive(Resource)]
pub struct Solver {
    evaluator: Arc<Evaluator>,
    nimbers: HashMap<Position, usize>,
    winning: HashMap<Position, Option<Nodes>>,
    analyses: HashMap<Position, Analysis>,
    job: Option<Job>,
    /// The unanswered queries of the last update.
    wanted: Vec<Query>,
    /// Queries the user stopped; not restarted while they stay wanted.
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
            nimbers: HashMap::new(),
            winning: HashMap::new(),
            analyses: HashMap::new(),
            job: None,
            wanted: Vec::new(),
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

    /// A winning move (`Some(Some(take))`) or that there is none
    /// (`Some(None)`), once known.
    pub fn winning(&self, position: &Position) -> Option<Option<Nodes>> {
        if let Some(&take) = self.winning.get(position) {
            return Some(take);
        }
        if let Some(analysis) = self.analyses.get(position) {
            return Some(analysis.winning_moves().next());
        }
        (self.nimber(position)? == 0).then_some(None)
    }

    /// A winning move that the evaluator's cache already proves, without
    /// any new search. Used when the bot is told to move at once.
    pub fn cached_winning_move(&self, position: &Position) -> Option<Nodes> {
        if let Some(Some(take)) = self.winning(position) {
            return Some(take);
        }
        position
            .moves()
            .into_iter()
            .find(|&take| self.evaluator.cached_nimber(&position.play(take).parts()) == Some(0))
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

    /// Whether wanted work is waiting because the user stopped it.
    pub fn is_paused(&self) -> bool {
        self.job.is_none() && !self.stopped.is_empty()
    }

    /// Cancels the running query and keeps everything currently wanted
    /// from starting until it is resumed or no longer wanted.
    pub fn stop(&mut self) {
        self.cancel();
        self.stopped.extend(self.wanted.iter().cloned());
    }

    /// Allows all stopped queries to run again.
    pub fn resume(&mut self) {
        self.stopped.clear();
    }

    /// Forgets everything computed so far.
    pub fn clear_cache(&mut self) {
        self.cancel();
        self.evaluator.clear();
        self.nimbers.clear();
        self.winning.clear();
        self.analyses.clear();
        self.last = None;
    }

    /// Collects finished work, then runs the most important of `wanted`
    /// (most important first) that is neither answered nor stopped.
    pub fn update(&mut self, wanted: Vec<Query>) {
        self.poll();
        self.stopped.retain(|query| wanted.contains(query));
        self.wanted = wanted
            .into_iter()
            .filter(|query| !self.is_answered(query))
            .collect();
        let next = self
            .wanted
            .iter()
            .find(|query| !self.stopped.contains(query))
            .cloned();
        if self.job.as_ref().map(|job| &job.query) != next.as_ref() {
            self.cancel();
            if let Some(query) = next {
                self.start(query);
            }
        }
    }

    fn cancel(&mut self) {
        if let Some(job) = self.job.take() {
            // The thread notices soon and exits; work it finished stays cached.
            job.cancel.store(true, Ordering::Relaxed);
        }
    }

    fn is_answered(&self, query: &Query) -> bool {
        match query {
            Query::Nimber(position) => self.nimber(position).is_some(),
            Query::Winning(position) => self.winning(position).is_some(),
            Query::Analyse(position) => self.analyses.contains_key(position),
        }
    }

    fn start(&mut self, query: Query) {
        let cancel = Arc::new(AtomicBool::new(false));
        let evaluator = Arc::clone(&self.evaluator);
        let (task, flag) = (query.clone(), Arc::clone(&cancel));
        let handle = std::thread::Builder::new()
            .name("solver".into())
            .spawn(move || match task {
                Query::Nimber(position) => analysis::nimber(&evaluator, &position, &flag)
                    .map(|nimber| Answer::Nimber(position, nimber)),
                Query::Winning(position) => analysis::winning_move(&evaluator, &position, &flag)
                    .map(|take| Answer::Winning(position, take)),
                Query::Analyse(position) => analysis::analyse(&evaluator, &position, &flag)
                    .map(|analysis| Answer::Analysis(position, analysis)),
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
                match answer {
                    Answer::Nimber(position, nimber) => {
                        self.nimbers.insert(position, nimber);
                    }
                    Answer::Winning(position, take) => {
                        self.winning.insert(position, take);
                    }
                    Answer::Analysis(position, analysis) => {
                        self.analyses.insert(position, analysis);
                    }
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

#[cfg(test)]
mod tests {
    use super::*;
    use taking_game::Builder;

    /// Updates with `wanted` until all of it is answered.
    fn settle(solver: &mut Solver, wanted: Vec<Query>) {
        let deadline = Instant::now() + Duration::from_secs(30);
        while wanted.iter().any(|query| !solver.is_answered(query)) {
            assert!(Instant::now() < deadline, "solver timed out");
            solver.update(wanted.clone());
            std::thread::sleep(Duration::from_millis(1));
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
                Query::Winning(rect.clone()),
            ],
        );
        assert_eq!(solver.nimber(&heaps), Some(3 ^ 5));
        assert_eq!(solver.analysis(&heaps).unwrap().winning_moves().count(), 1);
        assert_eq!(solver.nimber(&rect), Some(0));
        assert_eq!(solver.winning(&rect), Some(None));
        // A winning move can also be read off an analysis, and is then cached.
        let take = solver.winning(&heaps).unwrap().unwrap();
        assert_eq!(solver.cached_winning_move(&heaps), Some(take));
        settle(&mut solver, vec![Query::Nimber(heaps.play(take))]);
        assert_eq!(solver.nimber(&heaps.play(take)), Some(0));
        // Nothing left to do.
        solver.update(vec![Query::Nimber(rect)]);
        assert!(solver.running().is_none());
    }

    #[test]
    fn the_most_important_unanswered_query_runs() {
        let mut solver = Solver::default();
        let big = Builder::rect(6, 7).build();
        let other = Builder::rect(5, 7).build();
        solver.update(vec![
            Query::Nimber(big.clone()),
            Query::Nimber(other.clone()),
        ]);
        assert_eq!(solver.running().unwrap().0, &Query::Nimber(big.clone()));
        // A more important query preempts it.
        solver.update(vec![
            Query::Nimber(other.clone()),
            Query::Nimber(big.clone()),
        ]);
        assert_eq!(solver.running().unwrap().0, &Query::Nimber(other));
        // Nobody wants anything: the job is cancelled.
        solver.update(Vec::new());
        assert!(solver.running().is_none());
    }

    #[test]
    fn stopping_pauses_everything_wanted_until_resumed() {
        let mut solver = Solver::default();
        let big = Builder::rect(6, 7).build();
        let wanted = vec![Query::Nimber(big.clone()), Query::Analyse(big.clone())];
        solver.update(wanted.clone());
        assert!(solver.running().is_some());
        solver.stop();
        assert!(solver.running().is_none());
        solver.update(wanted.clone());
        // Neither the stopped query nor the next one starts.
        assert!(solver.running().is_none());
        assert!(solver.is_paused());
        assert!(solver.is_stopped(&Query::Analyse(big.clone())));
        solver.resume();
        solver.update(wanted.clone());
        assert!(solver.running().is_some());
        solver.stop();
        // Once no longer wanted, a stopped query is forgotten.
        solver.update(Vec::new());
        assert!(!solver.is_paused());
        solver.update(wanted);
        assert!(solver.running().is_some());
        solver.clear_cache();
        assert!(solver.running().is_none());
    }
}
