//! What the studio wants to know from the solver, and what it learned.
//!
//! The studio never solves anything while it handles input. It says what it
//! would like to know as a list of [`Query`]s (plain data: a position and a
//! question) and accepts [`Answer`]s whenever they come back, in any order,
//! late or never. Whoever runs the solver (a Web Worker in the browser, a
//! loop in tests) calls [`solve`] for one query at a time.
//!
//! Queries and answers cross to the worker as JSON ([`Query::to_json`],
//! [`Answer::from_json`]): positions as lists of lines, each a list of dot
//! indices `0..128`.

use std::collections::HashMap;
use std::sync::atomic::AtomicBool;

use impartial::Cancelled;
use serde::{Deserialize, Serialize};
use taking_game::analysis;
use taking_game::{Evaluator, MAX_NODES, Nodes, Position, nodes_iter};

/// How many answers are kept before the oldest knowledge is dropped.
const ANSWER_LIMIT: usize = 4000;

/// A question about a position.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Query {
    /// The nimber of the position.
    Nimber(Position),
    /// A winning move, or that there is none. Cheaper than a nimber: it only
    /// asks which positions are zero.
    Winning(Position),
    /// Every winning move, one per class of interchangeable moves. One "is
    /// this zero?" per move, usually much cheaper than every move's nimber.
    WinningMoves(Position),
    /// The independent pieces of the position, each with its nimber.
    Parts(Position),
}

/// The answer to a [`Query`] of the same kind.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Answer {
    Nimber(usize),
    Winning(Option<Labels>),
    WinningMoves(Vec<Labels>),
    /// Each piece's dots and nimber, ordered by their smallest dot.
    Parts(Vec<(Labels, usize)>),
}

/// A set of dots as their indices, the way it travels as JSON.
pub type Labels = Vec<u8>;

fn labels(nodes: Nodes) -> Labels {
    nodes_iter(nodes).map(|i| i as u8).collect()
}

fn nodes(labels: &[u8]) -> Option<Nodes> {
    labels.iter().try_fold(0, |nodes: Nodes, &i| {
        ((i as usize) < MAX_NODES).then(|| nodes | (1 as Nodes) << i)
    })
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
enum WireQuery {
    Nimber(Vec<Labels>),
    Winning(Vec<Labels>),
    WinningMoves(Vec<Labels>),
    Parts(Vec<Labels>),
}

impl Query {
    pub fn position(&self) -> &Position {
        match self {
            Query::Nimber(p) | Query::Winning(p) | Query::WinningMoves(p) | Query::Parts(p) => p,
        }
    }

    /// What the solver is doing while it answers this, as a phrase.
    pub fn describe(&self) -> &'static str {
        match self {
            Query::Nimber(_) => "working out a nimber",
            Query::Winning(_) => "looking for a winning move",
            Query::WinningMoves(_) => "looking for every winning move",
            Query::Parts(_) => "working out the nimbers of the pieces",
        }
    }

    pub fn to_json(&self) -> String {
        let lines = self.position().lines().iter().map(|&l| labels(l)).collect();
        let wire = match self {
            Query::Nimber(_) => WireQuery::Nimber(lines),
            Query::Winning(_) => WireQuery::Winning(lines),
            Query::WinningMoves(_) => WireQuery::WinningMoves(lines),
            Query::Parts(_) => WireQuery::Parts(lines),
        };
        serde_json::to_string(&wire).expect("queries serialise")
    }

    pub fn from_json(json: &str) -> Result<Query, String> {
        let wire: WireQuery = serde_json::from_str(json).map_err(|e| e.to_string())?;
        let position = |lines: Vec<Labels>| -> Result<Position, String> {
            let lines: Option<Vec<Nodes>> = lines.iter().map(|l| nodes(l)).collect();
            Ok(Position::new(lines.ok_or("a dot index is not below 128")?))
        };
        Ok(match wire {
            WireQuery::Nimber(l) => Query::Nimber(position(l)?),
            WireQuery::Winning(l) => Query::Winning(position(l)?),
            WireQuery::WinningMoves(l) => Query::WinningMoves(position(l)?),
            WireQuery::Parts(l) => Query::Parts(position(l)?),
        })
    }
}

impl Answer {
    pub fn to_json(&self) -> String {
        serde_json::to_string(self).expect("answers serialise")
    }

    pub fn from_json(json: &str) -> Result<Answer, String> {
        serde_json::from_str(json).map_err(|e| e.to_string())
    }

    /// Whether this answers a query of `query`'s kind.
    fn fits(&self, query: &Query) -> bool {
        matches!(
            (query, self),
            (Query::Nimber(_), Answer::Nimber(_))
                | (Query::Winning(_), Answer::Winning(_))
                | (Query::WinningMoves(_), Answer::WinningMoves(_))
                | (Query::Parts(_), Answer::Parts(_))
        )
    }
}

/// Answers one query. This is the solver's whole job; it runs wherever
/// solving may take long (a Web Worker in the browser).
pub fn solve(
    evaluator: &Evaluator,
    query: &Query,
    cancel: &AtomicBool,
) -> Result<Answer, Cancelled> {
    Ok(match query {
        Query::Nimber(position) => Answer::Nimber(analysis::nimber(evaluator, position, cancel)?),
        Query::Winning(position) => {
            Answer::Winning(analysis::winning_move(evaluator, position, cancel)?.map(labels))
        }
        Query::WinningMoves(position) => {
            let mut moves = Vec::new();
            if !evaluator.try_has_nimber(&position.parts(), 0, cancel)? {
                for take in position.moves() {
                    if evaluator.try_has_nimber(&position.play(take).parts(), 0, cancel)? {
                        moves.push(take);
                    }
                }
            }
            moves.sort_by_key(|&take| (take.count_ones(), take));
            Answer::WinningMoves(moves.into_iter().map(labels).collect())
        }
        Query::Parts(position) => {
            let mut parts = Vec::new();
            for lines in components(position.lines()) {
                let part = Position::new(lines);
                let nimber = analysis::nimber(evaluator, &part, cancel)?;
                parts.push((part.nodes(), nimber));
            }
            parts.sort_by_key(|&(nodes, _)| nodes.trailing_zeros());
            Answer::Parts(
                parts
                    .into_iter()
                    .map(|(nodes, nimber)| (labels(nodes), nimber))
                    .collect(),
            )
        }
    })
}

/// Answers every query at once and records the answers: what the worker
/// does over time, for tests and tools that can wait.
pub fn answer_all(evaluator: &Evaluator, queries: &[Query], answers: &mut Answers) {
    let run = AtomicBool::new(false);
    for query in queries {
        let answer = solve(evaluator, query, &run).expect("never cancelled");
        answers.insert(query, answer);
    }
}

/// Groups lines into connected components.
fn components(lines: &[Nodes]) -> Vec<Vec<Nodes>> {
    let mut left = lines.to_vec();
    let mut components = Vec::new();
    while let Some(first) = left.pop() {
        let (mut nodes, mut component) = (first, vec![first]);
        loop {
            let before = component.len();
            left.retain(|&line| {
                let touches = line & nodes != 0;
                if touches {
                    nodes |= line;
                    component.push(line);
                }
                !touches
            });
            if component.len() == before {
                break;
            }
        }
        components.push(component);
    }
    components
}

/// Everything learned from answers, by position. Several kinds of answer
/// say something about the same question (a list of pieces gives the
/// nimber too), and the lookups use whatever is known.
#[derive(Clone, Debug, Default)]
pub struct Answers {
    nimbers: HashMap<Position, usize>,
    winning: HashMap<Position, Option<Nodes>>,
    moves: HashMap<Position, Vec<Nodes>>,
    parts: HashMap<Position, Vec<(Nodes, usize)>>,
}

impl Answers {
    /// Records the answer to `query`; refuses an answer of another kind or
    /// one that names dots outside the position.
    pub fn insert(&mut self, query: &Query, answer: Answer) -> bool {
        if !answer.fits(query) {
            return false;
        }
        let position = query.position().clone();
        let all = position.nodes();
        let inside = |l: &Labels| nodes(l).filter(|&n| n & !all == 0);
        if self.len() >= ANSWER_LIMIT {
            *self = Answers::default();
        }
        match answer {
            Answer::Nimber(nimber) => {
                self.nimbers.insert(position, nimber);
            }
            Answer::Winning(take) => {
                let take = match take {
                    Some(take) => match inside(&take).filter(|&t| position.is_move(t)) {
                        Some(take) => Some(take),
                        None => return false,
                    },
                    None => None,
                };
                self.winning.insert(position, take);
            }
            Answer::WinningMoves(moves) => {
                let Some(moves) = moves
                    .iter()
                    .map(|m| inside(m).filter(|&t| position.is_move(t)))
                    .collect::<Option<Vec<_>>>()
                else {
                    return false;
                };
                self.moves.insert(position, moves);
            }
            Answer::Parts(parts) => {
                let Some(parts) = parts
                    .iter()
                    .map(|(l, n)| inside(l).map(|nodes| (nodes, *n)))
                    .collect::<Option<Vec<_>>>()
                else {
                    return false;
                };
                self.parts.insert(position, parts);
            }
        }
        true
    }

    fn len(&self) -> usize {
        self.nimbers.len() + self.winning.len() + self.moves.len() + self.parts.len()
    }

    pub fn nimber(&self, position: &Position) -> Option<usize> {
        if position.is_empty() {
            return Some(0);
        }
        self.nimbers.get(position).copied().or_else(|| {
            self.parts
                .get(position)
                .map(|parts| parts.iter().fold(0, |x, &(_, n)| x ^ n))
        })
    }

    /// A winning move (`Some(Some(take))`) or that there is none
    /// (`Some(None)`), once known.
    pub fn winning(&self, position: &Position) -> Option<Option<Nodes>> {
        if let Some(&take) = self.winning.get(position) {
            return Some(take);
        }
        if let Some(moves) = self.moves.get(position) {
            return Some(moves.first().copied());
        }
        (self.nimber(position)? == 0).then_some(None)
    }

    /// Every winning move, once known.
    pub fn winning_moves(&self, position: &Position) -> Option<&[Nodes]> {
        if position.is_empty() {
            return Some(&[]);
        }
        self.moves.get(position).map(Vec::as_slice)
    }

    /// The pieces with their nimbers, once known.
    pub fn parts(&self, position: &Position) -> Option<&[(Nodes, usize)]> {
        if position.is_empty() {
            return Some(&[]);
        }
        self.parts.get(position).map(Vec::as_slice)
    }

    pub fn is_answered(&self, query: &Query) -> bool {
        match query {
            Query::Nimber(p) => self.nimber(p).is_some(),
            Query::Winning(p) => self.winning(p).is_some(),
            Query::WinningMoves(p) => self.winning_moves(p).is_some(),
            Query::Parts(p) => self.parts(p).is_some(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use taking_game::Builder;

    fn answer(evaluator: &Evaluator, query: &Query) -> Answer {
        solve(evaluator, query, &AtomicBool::new(false)).unwrap()
    }

    #[test]
    fn answers_agree_with_each_other() {
        let evaluator = Evaluator::with_threads(1);
        let heaps = Builder::heap(3).sum(&Builder::heap(5)).build();
        let rect = Builder::rect(3, 3).build();
        let mut answers = Answers::default();
        for query in [
            Query::Parts(heaps.clone()),
            Query::WinningMoves(heaps.clone()),
            Query::Winning(rect.clone()),
        ] {
            assert!(!answers.is_answered(&query));
            assert!(answers.insert(&query, answer(&evaluator, &query)));
            assert!(answers.is_answered(&query));
        }
        // Pieces give the nimber; winning moves give a winning move.
        assert_eq!(answers.nimber(&heaps), Some(3 ^ 5));
        assert_eq!(answers.parts(&heaps).unwrap().len(), 2);
        assert_eq!(answers.winning_moves(&heaps).unwrap().len(), 1);
        let take = answers.winning(&heaps).unwrap().unwrap();
        assert_eq!(
            answer(&evaluator, &Query::Nimber(heaps.play(take))),
            Answer::Nimber(0)
        );
        assert_eq!(answers.winning(&rect), Some(None));
        // The empty position needs no solver.
        assert!(answers.is_answered(&Query::Parts(Position::default())));
    }

    #[test]
    fn answers_of_the_wrong_kind_or_with_strange_dots_are_refused() {
        let heap = Builder::heap(3).build();
        let mut answers = Answers::default();
        assert!(!answers.insert(&Query::Nimber(heap.clone()), Answer::Winning(None)));
        assert!(!answers.insert(
            &Query::Winning(heap.clone()),
            Answer::Winning(Some(vec![7]))
        ));
        assert!(!answers.insert(
            &Query::Parts(heap.clone()),
            Answer::Parts(vec![(vec![200], 1)])
        ));
        assert!(!answers.is_answered(&Query::Winning(heap.clone())));
        assert!(answers.insert(
            &Query::Winning(heap.clone()),
            Answer::Winning(Some(vec![0, 2]))
        ));
    }

    #[test]
    fn queries_and_answers_survive_json() {
        let evaluator = Evaluator::with_threads(1);
        let position = Builder::rect(3, 4).build();
        for query in [
            Query::Nimber(position.clone()),
            Query::Winning(position.clone()),
            Query::WinningMoves(position.clone()),
            Query::Parts(position.clone()),
        ] {
            let json = query.to_json();
            assert_eq!(Query::from_json(&json), Ok(query.clone()), "{json}");
            let answer = answer(&evaluator, &query);
            assert_eq!(Answer::from_json(&answer.to_json()), Ok(answer));
        }
        assert_eq!(
            Query::Winning(Builder::heap(2).build()).to_json(),
            r#"{"winning":[[0,1]]}"#
        );
        assert!(Query::from_json(r#"{"nimber":[[0,200]]}"#).is_err());
        assert!(Query::from_json("{}").is_err());
        assert!(Answer::from_json(r#"{"nimber":"three"}"#).is_err());
    }
}
