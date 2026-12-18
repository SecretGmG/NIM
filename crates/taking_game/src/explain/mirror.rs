//! How a mirror strategy is found: the search of
//! [`symmetry`](crate::symmetry), run on a labelled position so that a figure
//! can draw the pairing it finds, the reason it finds none, and the pairs it
//! tries on the way.
//!
//! The solver runs the same search on the normal form of a part, where the
//! classes may come in another order; whether a pairing exists does not
//! depend on the order (unless the search runs out of budget, which small
//! boards never do).

use crate::{
    Nodes, Position,
    canon::{Class, Shape, merge_twins},
    label::stable_colours,
    nodes_iter,
    symmetry::{self, Refusal, Trace},
};

/// What the search makes of a position.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Mirror {
    /// The twin classes (dots on exactly the same lines), in the order the
    /// search visits them.
    pub classes: Vec<Nodes>,
    /// The stable colour of each class, numbered from 0 in the order the
    /// colours first appear among the classes.
    pub class_colours: Vec<usize>,
    /// The stable colour of each line of [`Position::lines`], numbered from
    /// 0 in the order they first appear.
    pub line_colours: Vec<usize>,
    /// The pairing found, or why there is none.
    pub verdict: Verdict,
    /// The pairs of classes the search tried, in order.
    pub steps: Vec<Step>,
}

/// The outcome of the search.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// A mirror strategy: pairs of dot labels, each dot in exactly one pair,
    /// ordered by their smaller label.
    Pairing(Vec<(usize, usize)>),
    /// No mirror strategy was found.
    Refused(Reason),
}

/// Why no mirror strategy was found, in the order the checks are made.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reason {
    /// An odd number of dots ([`Part`](crate::Part) checks this first).
    OddDots,
    OddLines,
    OddClasses,
    /// Some colour of lines has an odd number of lines.
    OddLineColour,
    /// Some colour of classes has an odd number of classes.
    OddClassColour,
    /// The search tried everything and found no pairing.
    NotFound,
    /// The search gave up after its fixed number of steps.
    GaveUp,
}

/// One step of the search, on classes (indices into [`Mirror::classes`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// `class` is paired with `partner`.
    Try { class: usize, partner: usize },
    /// The pair just tried sends a line onto something that is not a line.
    Clash { class: usize, partner: usize },
    /// The rest of the search failed with this pair, so it is undone.
    Undo { class: usize, partner: usize },
}

#[derive(Default)]
struct Steps(Vec<Step>);

impl Trace for Steps {
    fn tried(&mut self, class: usize, partner: usize) {
        self.0.push(Step::Try { class, partner });
    }
    fn clash(&mut self, class: usize, partner: usize) {
        self.0.push(Step::Clash { class, partner });
    }
    fn undone(&mut self, class: usize, partner: usize) {
        self.0.push(Step::Undo { class, partner });
    }
}

/// Runs the engine's mirror search on `position`, which need not be
/// connected (the solver only asks about connected parts, but a pairing of
/// two separate pieces is a mirror strategy all the same).
pub fn mirror(position: &Position) -> Mirror {
    let lines = position.lines();
    // The lines through every dot, merged into twin classes as the engine
    // does (sorted by their lines).
    let mut through = [0u128; crate::MAX_NODES];
    for (i, &line) in lines.iter().enumerate() {
        nodes_iter(line).for_each(|node| through[node] |= 1 << i);
    }
    let mut classes: Vec<Class> = nodes_iter(position.nodes())
        .map(|node| Class {
            lines: through[node],
            count: 1,
        })
        .collect();
    merge_twins(&mut classes);
    let members: Vec<Nodes> = classes
        .iter()
        .map(|class| {
            nodes_iter(position.nodes())
                .filter(|&node| through[node] == class.lines)
                .fold(0, |set, node| set | 1 << node)
        })
        .collect();
    let shape = Shape {
        lines: lines.len(),
        classes,
    };

    let (line_hashes, class_hashes, _) = stable_colours(shape.lines, &shape.classes);
    let mut steps = Steps::default();
    let verdict = if position.nodes().count_ones() % 2 == 1 {
        Verdict::Refused(Reason::OddDots)
    } else {
        match symmetry::find_mirror(&shape, &mut steps) {
            Ok(map) => {
                // Partner classes have equal sizes; pair their dots in order.
                let mut pairs = Vec::new();
                for (class, &partner) in map.iter().enumerate() {
                    let partner = partner as usize;
                    if class < partner {
                        pairs.extend(nodes_iter(members[class]).zip(nodes_iter(members[partner])));
                    }
                }
                for pair in &mut pairs {
                    *pair = (pair.0.min(pair.1), pair.0.max(pair.1));
                }
                pairs.sort_unstable();
                Verdict::Pairing(pairs)
            }
            Err(refusal) => Verdict::Refused(match refusal {
                Refusal::OddLines => Reason::OddLines,
                Refusal::OddClasses => Reason::OddClasses,
                Refusal::OddLineColour => Reason::OddLineColour,
                Refusal::OddClassColour => Reason::OddClassColour,
                Refusal::NotFound => Reason::NotFound,
                Refusal::GaveUp => Reason::GaveUp,
            }),
        }
    };
    Mirror {
        classes: members,
        class_colours: numbered(&class_hashes),
        line_colours: numbered(&line_hashes),
        verdict,
        steps: steps.0,
    }
}

/// Numbers distinct values from 0 in the order they first appear.
fn numbered(values: &[u64]) -> Vec<usize> {
    let mut seen = Vec::new();
    values
        .iter()
        .map(|value| {
            seen.iter().position(|v| v == value).unwrap_or_else(|| {
                seen.push(*value);
                seen.len() - 1
            })
        })
        .collect()
}

/// Which of the three conditions of a mirror strategy a map of the dots
/// meets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Conditions {
    /// Every dot's partner is another dot in play, whose partner is the dot
    /// itself.
    pub pairs_up: bool,
    /// The partners of the dots of every line are the dots of a line.
    pub lines_to_lines: bool,
    /// No line shares a dot with its image.
    pub off_own_image: bool,
}

/// Checks `partner` (indexed by label; only dots in play are read) against
/// the three conditions on `position`.
pub fn check(position: &Position, partner: &[usize]) -> Conditions {
    let nodes = position.nodes();
    let image = |set: Nodes| -> Option<Nodes> {
        nodes_iter(set).try_fold(0, |image: Nodes, node| {
            let p = *partner.get(node)?;
            (p < crate::MAX_NODES).then(|| image | 1 << p)
        })
    };
    let pairs_up = nodes_iter(nodes).all(|node| {
        partner
            .get(node)
            .is_some_and(|&p| p != node && nodes >> p & 1 == 1 && partner.get(p) == Some(&node))
    });
    let images: Vec<Option<Nodes>> = position.lines().iter().map(|&l| image(l)).collect();
    let lines_to_lines = images
        .iter()
        .all(|i| i.is_some_and(|i| position.lines().contains(&i)));
    let off_own_image = position
        .lines()
        .iter()
        .zip(&images)
        .all(|(&line, i)| i.is_some_and(|i| line & i == 0));
    Conditions {
        pairs_up,
        lines_to_lines,
        off_own_image,
    }
}

#[cfg(test)]
mod tests {
    use impartial::Component;

    use super::*;
    use crate::{Builder, Evaluator};

    fn partners(pairs: &[(usize, usize)]) -> Vec<usize> {
        let mut partner = vec![usize::MAX; crate::MAX_NODES];
        for &(a, b) in pairs {
            partner[a] = b;
            partner[b] = a;
        }
        partner
    }

    fn connected(position: &Position) -> bool {
        let lines = position.lines();
        let Some(&first) = lines.first() else {
            return false;
        };
        let mut reached = first;
        loop {
            let grown = lines
                .iter()
                .filter(|&&l| l & reached != 0)
                .fold(reached, |r, l| r | l);
            if grown == reached {
                return reached == position.nodes();
            }
            reached = grown;
        }
    }

    /// The pairing meets the three conditions, and one is found exactly when
    /// the solver's own check finds one.
    #[test]
    fn agrees_with_the_solver() {
        let mut found = 0;
        let mut refused = 0;
        for builder in [
            Builder::rect(3, 4),
            Builder::rect(2, 5),
            Builder::triangle(4),
            Builder::rect(4, 4),
        ] {
            let board = builder.build();
            let all = board.nodes();
            // Every subset for small boards, a sample of the 4×4.
            let step = if all.count_ones() > 12 { 37 } else { 1 };
            let mut take: Nodes = 0;
            while take < 1 << all.count_ones() {
                let position = board.play(take);
                take += step;
                if !connected(&position) {
                    continue;
                }
                let parts = position.parts();
                let engine = parts.len() == 1 && parts[0].is_zero_by_symmetry();
                let mirror = mirror(&position);
                match &mirror.verdict {
                    Verdict::Pairing(pairs) => {
                        found += 1;
                        assert!(engine, "{position:?}");
                        assert_eq!(2 * pairs.len(), position.nodes().count_ones() as usize);
                        let c = check(&position, &partners(pairs));
                        assert!(c.pairs_up && c.lines_to_lines && c.off_own_image);
                    }
                    Verdict::Refused(reason) => {
                        refused += 1;
                        assert!(!engine, "{position:?} {reason:?}");
                        assert_ne!(*reason, Reason::GaveUp);
                    }
                }
            }
        }
        assert!(
            found > 100 && refused > 100,
            "{found} found, {refused} refused"
        );
    }

    fn rect(rows: usize, cols: usize) -> Position {
        Builder::rect(rows, cols).build()
    }

    /// The facts the blog states.
    #[test]
    fn facts_on_the_page() {
        let evaluator = Evaluator::with_threads(1);
        let nimber = |p: &Position| {
            crate::analysis::nimber(&evaluator, p, &Default::default()).expect("not cancelled")
        };
        for (rows, cols) in [(2, 2), (2, 4), (4, 4)] {
            assert!(matches!(
                mirror(&rect(rows, cols)).verdict,
                Verdict::Pairing(_)
            ));
        }
        // 3×3: nimber 0, but an odd number of dots.
        assert_eq!(nimber(&rect(3, 3)), 0);
        assert_eq!(
            mirror(&rect(3, 3)).verdict,
            Verdict::Refused(Reason::OddDots)
        );
        // A line of two dots: swapping them maps the line onto itself.
        let pair = Position::from_lines([[0, 1]]);
        let c = check(&pair, &[1, 0]);
        assert!(c.pairs_up && c.lines_to_lines && !c.off_own_image);
        assert_eq!(nimber(&pair), 2);
    }
}
