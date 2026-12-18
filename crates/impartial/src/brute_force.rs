//! Randomised tests of the search against brute force, including what the
//! cache records about values a component does not have.

use std::{
    ops::ControlFlow,
    panic::{AssertUnwindSafe, catch_unwind},
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
};

use crate::{Component, Evaluator, cache::Known};

/// A random acyclic game: every option of node `i` is a sum of nodes below
/// `i`, so the nimbers can be computed directly.
struct Game {
    options: Vec<Vec<Vec<u32>>>,
    nimbers: Vec<usize>,
    /// Nodes whose nimber is "known" (like a heap) or certified zero.
    known: Vec<bool>,
    mirror: Vec<bool>,
    /// A true upper bound on each nimber: tight, loose or none.
    bounds: Vec<usize>,
    /// Option generations left before `cancel` is set.
    budget: AtomicUsize,
    cancel: Arc<AtomicBool>,
    /// Option generations left before one panics.
    panic_in: AtomicUsize,
    /// Every call of `visit_options` and `visit_options_where`.
    builds: AtomicUsize,
}

/// A tiny deterministic generator (SplitMix64).
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ z >> 30).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ z >> 27).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ z >> 31
    }

    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
}

impl Game {
    fn random(seed: u64, nodes: usize, max_options: u64) -> Arc<Self> {
        let mut rng = Rng(seed);
        let mut options = Vec::with_capacity(nodes);
        let mut nimbers = Vec::with_capacity(nodes);
        for i in 0..nodes {
            let count = if i == 0 {
                0
            } else {
                1 + rng.below(max_options)
            };
            let node_options: Vec<Vec<u32>> = (0..count)
                .map(|_| {
                    // Mostly single components, sometimes sums of two or three.
                    let parts = [1, 1, 1, 2, 2, 3][rng.below(6) as usize];
                    (0..parts).map(|_| rng.below(i as u64) as u32).collect()
                })
                .collect();
            let mut reachable = vec![false; node_options.len() + 1];
            for option in &node_options {
                let value = option.iter().fold(0, |a, &p| a ^ nimbers[p as usize]);
                if value < reachable.len() {
                    reachable[value] = true;
                }
            }
            nimbers.push(reachable.iter().position(|&r| !r).unwrap());
            options.push(node_options);
        }
        let known = (0..nodes).map(|_| rng.below(10) == 0).collect();
        let mirror = (0..nodes)
            .map(|i| nimbers[i] == 0 && rng.below(3) == 0)
            .collect();
        let bounds = (0..nodes)
            .map(|i| match rng.below(3) {
                0 => nimbers[i],
                1 => nimbers[i] + 1 + rng.below(3) as usize,
                _ => usize::MAX,
            })
            .collect();
        Arc::new(Self {
            options,
            nimbers,
            known,
            mirror,
            bounds,
            budget: AtomicUsize::new(usize::MAX),
            cancel: Arc::new(AtomicBool::new(false)),
            panic_in: AtomicUsize::new(usize::MAX),
            builds: AtomicUsize::new(0),
        })
    }

    fn node(self: &Arc<Self>, id: usize) -> Node {
        Node {
            game: self.clone(),
            id: id as u32,
        }
    }

    fn value(&self, parts: &[Node]) -> usize {
        parts.iter().fold(0, |a, p| a ^ self.nimbers[p.id as usize])
    }

    fn build(&self) {
        self.builds.fetch_add(1, Ordering::Relaxed);
        if self.budget.fetch_sub(1, Ordering::Relaxed) == 1 {
            self.cancel.store(true, Ordering::Relaxed);
        }
        if self.panic_in.fetch_sub(1, Ordering::Relaxed) == 1 {
            panic!("injected failure");
        }
    }
}

#[derive(Clone)]
struct Node {
    game: Arc<Game>,
    id: u32,
}

/// Spreads keys over invariants: several nodes share one.
fn invariant(id: u32) -> u64 {
    u64::from(id % 13)
}

impl Component for Node {
    type Key = u32;

    fn key(&self) -> u32 {
        self.id
    }

    fn options(&self) -> Vec<Vec<Self>> {
        let mut options = Vec::new();
        self.visit_options(&mut |option| {
            options.push(option);
            ControlFlow::Continue(())
        });
        options
    }

    fn visit_options(&self, visit: &mut dyn FnMut(Vec<Self>) -> ControlFlow<()>) {
        self.game.build();
        for option in &self.game.options[self.id as usize] {
            let option = option
                .iter()
                .map(|&id| self.game.node(id as usize))
                .collect();
            if visit(option).is_break() {
                return;
            }
        }
    }

    fn visit_options_where(
        &self,
        wanted: &dyn Fn(u64) -> bool,
        visit: &mut dyn FnMut(Vec<Self>) -> ControlFlow<()>,
    ) {
        self.game.build();
        for option in &self.game.options[self.id as usize] {
            if option.iter().all(|&id| wanted(invariant(id))) {
                let option = option
                    .iter()
                    .map(|&id| self.game.node(id as usize))
                    .collect();
                if visit(option).is_break() {
                    return;
                }
            }
        }
    }

    fn invariant(&self) -> Option<u64> {
        Some(invariant(self.id))
    }

    fn known_nimber(&self) -> Option<usize> {
        let id = self.id as usize;
        self.game.known[id].then(|| self.game.nimbers[id])
    }

    fn weight(&self) -> usize {
        self.id as usize
    }

    fn nimber_bound(&self) -> usize {
        self.game.bounds[self.id as usize]
    }

    fn is_zero_by_symmetry(&self) -> bool {
        self.game.mirror[self.id as usize]
    }
}

/// The game in which node `i` has every node below it as an option, so that
/// its nimber is `i`; `bounds` gives the bound of each node.
fn ladder(nodes: usize, bounds: impl Fn(usize) -> usize) -> Arc<Game> {
    let mut game = Game::random(0, 1, 1);
    let game_mut = Arc::get_mut(&mut game).unwrap();
    game_mut.options = (0..nodes as u32)
        .map(|i| (0..i).map(|j| vec![j]).collect())
        .collect();
    game_mut.nimbers = (0..nodes).collect();
    game_mut.known = vec![false; nodes];
    game_mut.mirror = vec![false; nodes];
    game_mut.bounds = (0..nodes).map(bounds).collect();
    game
}

/// Every evaluator configuration worth testing.
fn evaluators() -> Vec<Evaluator<Node>> {
    let mut list = vec![Evaluator::with_threads(1), Evaluator::with_threads(4)];
    let mut shallow = Evaluator::with_threads(4);
    shallow.set_parallel_depth(1);
    list.push(shallow);
    let mut sequential = Evaluator::with_threads(3);
    sequential.set_parallel_depth(0);
    list.push(sequential);
    list
}

/// Everything the cache claims about the game is true, and no worker still
/// claims a component.
fn assert_consistent(evaluator: &Evaluator<Node>, game: &Game) {
    for id in 0..game.nimbers.len() as u32 {
        let nimber = game.nimbers[id as usize];
        match evaluator.cache.known(&id) {
            None => {}
            Some(Known::Nimber(value)) => assert_eq!(value, nimber, "node {id}"),
            Some(Known::Excluded(mask)) => {
                assert!(mask != 0, "empty exclusion for node {id}");
                assert!(
                    Known::Excluded(mask).is(nimber).is_none(),
                    "node {id} with nimber {nimber} excluded by {mask:#b}"
                );
            }
        }
        assert!(!evaluator.active.contains(&id), "node {id} still claimed");
    }
    for (key, value) in evaluator.entries() {
        assert_eq!(value, game.nimbers[key as usize]);
    }
}

#[test]
fn questions_match_brute_force() {
    for seed in 0..12 {
        let game = Game::random(seed, 120, 8);
        for evaluator in evaluators() {
            // Ask questions in a scrambled order so that they start from
            // differently filled caches.
            let mut rng = Rng(seed + 1000);
            for _ in 0..150 {
                let parts: Vec<Node> = (0..1 + rng.below(3))
                    .map(|_| game.node(rng.below(120) as usize))
                    .collect();
                let nimber = game.value(&parts);
                let target = match rng.below(3) {
                    0 => nimber,
                    1 => rng.below(8) as usize,
                    _ => nimber ^ 1,
                };
                assert_eq!(
                    evaluator.has_nimber(&parts, target),
                    nimber == target,
                    "seed {seed}, target {target}"
                );
                if rng.below(4) == 0 {
                    assert_eq!(evaluator.nimber(&parts), nimber, "seed {seed}");
                    assert_eq!(evaluator.cached_nimber(&parts), Some(nimber));
                }
            }
            assert_consistent(&evaluator, &game);
        }
    }
}

#[test]
fn exact_nimbers_match_brute_force() {
    for seed in 100..106 {
        // Many options give large nimbers.
        let game = Game::random(seed, 200, 40);
        for evaluator in evaluators() {
            for id in (0..200).rev().step_by(7) {
                assert_eq!(evaluator.nimber(&[game.node(id)]), game.nimbers[id]);
            }
            assert_consistent(&evaluator, &game);
        }
    }
}

#[test]
fn nimbers_beyond_the_exclusion_masks() {
    // Without bounds, with tight ones and with loose ones.
    let bounds: [fn(usize) -> usize; 3] = [|_| usize::MAX, |i| i, |i| i + 2];
    for bounds in bounds {
        let game = ladder(150, bounds);
        for evaluator in evaluators() {
            assert!(!evaluator.has_nimber(&[game.node(140)], 139));
            assert!(!evaluator.has_nimber(&[game.node(140)], 141));
            assert!(evaluator.has_nimber(&[game.node(140)], 140));
            assert!(evaluator.has_nimber(&[game.node(130), game.node(70)], 130 ^ 70));
            assert_eq!(evaluator.nimber(&[game.node(149)]), 149);
            assert_consistent(&evaluator, &game);
        }
    }
}

#[test]
fn bounds_answer_without_searching() {
    let game = ladder(40, |i| i);
    let evaluator = Evaluator::with_threads(1);
    // Above the bound: no option is built.
    assert!(!evaluator.has_nimber(&[game.node(30)], 31));
    assert!(!evaluator.has_nimber(&[game.node(30)], 500));
    assert_eq!(game.builds.load(Ordering::Relaxed), 0);
    assert_eq!(evaluator.stats().searched, 0);

    // At the bound, the options need not be shown not to have the value: of
    // node 3 with bound 3, only the nodes below it are ever searched.
    assert!(evaluator.has_nimber(&[game.node(3)], 3));
    assert_eq!(evaluator.stats().searched, 1 + 3);
    assert_consistent(&evaluator, &game);

    // Bound 2 and the values 0 and 1 excluded leave only 2.
    let game = ladder(40, |i| if i == 2 { 2 } else { usize::MAX });
    let evaluator = Evaluator::with_threads(1);
    assert!(!evaluator.has_nimber(&[game.node(2)], 0));
    assert_eq!(evaluator.cached_nimber(&[game.node(2)]), None);
    assert!(!evaluator.has_nimber(&[game.node(2)], 1));
    assert_eq!(evaluator.cached_nimber(&[game.node(2)]), Some(2));
    assert_consistent(&evaluator, &game);
}

#[test]
fn options_of_undecided_components_are_kept() {
    let game = ladder(10, |_| usize::MAX);
    let evaluator = Evaluator::with_threads(1);
    // Node 3 is the witness; all options were built and stay open or cached.
    assert!(!evaluator.has_nimber(&[game.node(5)], 3));
    assert_eq!(evaluator.cached_nimber(&[game.node(5)]), None);
    let (builds, expanded) = (
        game.builds.load(Ordering::Relaxed),
        evaluator.stats().expanded,
    );
    // Nodes 0 to 3 are cached by now, so the kept options answer this
    // question without building anything.
    assert!(!evaluator.has_nimber(&[game.node(5)], 2));
    assert_eq!(game.builds.load(Ordering::Relaxed), builds);
    // The exact nimber only needs node 4, which builds its own options.
    assert_eq!(evaluator.nimber(&[game.node(5)]), 5);
    assert_eq!(evaluator.stats().expanded, expanded + 1);
    assert_consistent(&evaluator, &game);

    // Clearing forgets kept options too.
    assert!(!evaluator.has_nimber(&[game.node(7)], 3));
    evaluator.clear();
    let builds = game.builds.load(Ordering::Relaxed);
    assert!(!evaluator.has_nimber(&[game.node(7)], 3));
    assert!(game.builds.load(Ordering::Relaxed) > builds);
}

#[test]
fn mirror_strategies_are_found_before_searching() {
    // Node 5 has the options 2, 3 and 4, of which only the heaviest, node 4,
    // has nimber zero, by a mirror strategy.
    let mut game = Game::random(0, 1, 1);
    let game_mut = Arc::get_mut(&mut game).unwrap();
    game_mut.options = vec![
        vec![],
        vec![vec![0]],
        vec![vec![0], vec![1]],
        vec![vec![0], vec![1], vec![2]],
        vec![vec![1], vec![2], vec![3]],
        vec![vec![2], vec![3], vec![4]],
    ];
    game_mut.nimbers = vec![0, 1, 2, 3, 0, 1];
    game_mut.known = vec![false; 6];
    game_mut.mirror = vec![false, false, false, false, true, false];
    game_mut.bounds = vec![usize::MAX; 6];
    let evaluator = Evaluator::with_threads(1);
    assert!(!evaluator.has_nimber(&[game.node(5)], 0));
    // Only node 5 was built (once filtered, once in full): node 4 is the
    // heaviest option, yet nodes 2 and 3 were never searched.
    assert_eq!(game.builds.load(Ordering::Relaxed), 2);
    assert_eq!(evaluator.stats().symmetric, 1);
    assert_eq!(evaluator.cached_nimber(&[game.node(4)]), Some(0));
    assert_eq!(evaluator.cached_nimber(&[game.node(2)]), None);
    assert_consistent(&evaluator, &game);
}

#[test]
fn cancellation_at_every_point_leaves_a_true_cache() {
    let game = Game::random(7, 80, 6);
    let root = [game.node(79), game.node(64)];
    let nimber = game.value(&root);
    let (mut cancelled, mut finished) = (0, 0);
    for threads in [1, 4] {
        for budget in (1..400).step_by(3) {
            let evaluator = Evaluator::with_threads(threads);
            game.cancel.store(false, Ordering::Relaxed);
            game.budget.store(budget, Ordering::Relaxed);
            let result = if budget % 2 == 0 {
                evaluator.try_nimber(&root, &game.cancel)
            } else {
                evaluator
                    .try_has_nimber(&root, nimber, &game.cancel)
                    .map(|yes| if yes { nimber } else { usize::MAX })
            };
            match result {
                Ok(value) => {
                    assert_eq!(value, nimber, "budget {budget}");
                    finished += 1;
                }
                Err(_) => cancelled += 1,
            }
            assert_consistent(&evaluator, &game);
            // Continue from what was kept.
            game.budget.store(usize::MAX, Ordering::Relaxed);
            game.cancel.store(false, Ordering::Relaxed);
            assert_eq!(evaluator.nimber(&root), nimber);
            assert_consistent(&evaluator, &game);
        }
    }
    // Both outcomes were exercised.
    assert!(cancelled > 0 && finished > 0, "{cancelled} {finished}");
}

#[test]
fn panics_release_claims() {
    let game = Game::random(3, 60, 5);
    // The node that takes the longest search, to panic halfway through it.
    let search = |id: usize| {
        let before = game.builds.load(Ordering::Relaxed);
        Evaluator::with_threads(1).nimber(&[game.node(id)]);
        game.builds.load(Ordering::Relaxed) - before
    };
    let root = (0..60).max_by_key(|&id| search(id)).unwrap();
    let builds = search(root);
    assert!(builds >= 10, "{builds}");
    for threads in [1, 4] {
        let evaluator = Evaluator::with_threads(threads);
        game.panic_in.store(builds / 2, Ordering::Relaxed);
        let result = catch_unwind(AssertUnwindSafe(|| evaluator.nimber(&[game.node(root)])));
        assert!(result.is_err());
        assert_consistent(&evaluator, &game);
        game.panic_in.store(usize::MAX, Ordering::Relaxed);
        assert_eq!(evaluator.nimber(&[game.node(root)]), game.nimbers[root]);
        assert_consistent(&evaluator, &game);
    }
}

#[test]
fn concurrent_callers_share_one_evaluator() {
    let game = Game::random(11, 150, 8);
    let evaluator = Arc::new(Evaluator::with_threads(4));
    std::thread::scope(|scope| {
        for caller in 0..6u64 {
            let (game, evaluator) = (&game, &evaluator);
            scope.spawn(move || {
                let mut rng = Rng(caller);
                for _ in 0..60 {
                    let parts = [game.node(rng.below(150) as usize)];
                    let nimber = game.value(&parts);
                    if rng.below(2) == 0 {
                        assert_eq!(evaluator.nimber(&parts), nimber);
                    } else {
                        assert!(evaluator.has_nimber(&parts, nimber));
                        assert!(!evaluator.has_nimber(&parts, nimber + 1));
                    }
                }
            });
        }
    });
    assert_consistent(&evaluator, &game);
}

#[test]
fn cached_witnesses_are_found_without_building_options() {
    // Node 2 has node 1 among its options; once node 1 is cached, asking
    // whether node 2 is the nimber of node 1 needs no full expansion.
    let game = Game::random(5, 100, 6);
    let parent = (1..100)
        .find(|&i| {
            !game.known[i]
                && game.options[i]
                    .iter()
                    .any(|o| o.len() == 1 && !game.known[o[0] as usize])
        })
        .unwrap();
    let child = game.options[parent]
        .iter()
        .find(|o| o.len() == 1 && !game.known[o[0] as usize])
        .unwrap()[0] as usize;
    let value = game.nimbers[child];

    let evaluator = Evaluator::with_threads(1);
    evaluator.insert_component(&game.node(child), value);
    let builds = game.builds.load(Ordering::Relaxed);
    assert!(!evaluator.has_nimber(&[game.node(parent)], value));
    assert_eq!(game.builds.load(Ordering::Relaxed), builds + 1);
    assert_eq!(evaluator.stats().expanded, 0);

    // A bare key has no invariant, so the witness is only found among all
    // options, which are built but not searched.
    let evaluator = Evaluator::with_threads(1);
    evaluator.insert(child as u32, value);
    assert!(!evaluator.has_nimber(&[game.node(parent)], value));
    assert_eq!(evaluator.stats().expanded, 0);
    assert_consistent(&evaluator, &game);
}

#[test]
fn exclusions_answer_later_questions() {
    let game = Game::random(9, 100, 6);
    let id = (50..100)
        .find(|&i| game.nimbers[i] >= 2 && !game.known[i] && game.bounds[i] == usize::MAX)
        .unwrap();
    let evaluator = Evaluator::with_threads(1);
    let wrong = game.nimbers[id] + 1;
    assert!(!evaluator.has_nimber(&[game.node(id)], wrong));
    assert_eq!(
        evaluator
            .cache
            .known(&(id as u32))
            .and_then(|k| k.is(wrong)),
        Some(false)
    );
    let searched = evaluator.stats().searched;
    assert!(!evaluator.has_nimber(&[game.node(id)], wrong));
    assert_eq!(evaluator.stats().searched, searched);
    assert_eq!(evaluator.nimber(&[game.node(id)]), game.nimbers[id]);
    assert_consistent(&evaluator, &game);
}

#[test]
fn clear_forgets_everything() {
    let game = Game::random(2, 60, 5);
    let evaluator = Evaluator::with_threads(2);
    evaluator.nimber(&[game.node(59)]);
    assert!(evaluator.stats().cached > 0);
    evaluator.clear();
    assert_eq!(evaluator.stats(), crate::Stats::default());
    assert!(evaluator.entries().is_empty());
    assert_eq!(evaluator.nimber(&[game.node(59)]), game.nimbers[59]);
}
