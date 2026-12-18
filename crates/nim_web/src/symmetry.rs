//! Bindings for section 5, Mirror strategies: the engine's search for a
//! pairing of the dots ([`taking_game::explain::mirror`]), and a check of
//! the three conditions such a pairing must meet.

use taking_game::explain::mirror::{self, Reason, Step, Verdict};
use wasm_bindgen::prelude::*;

use crate::board::{Board, to_nodes};

/// What the mirror search makes of a board.
#[wasm_bindgen(getter_with_clone)]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MirrorSearch {
    /// Whether a pairing was found.
    pub found: bool,
    /// The pairing, `[a0, b0, a1, b1, …]` with `a < b`, by smallest label.
    pub pairs: Vec<u32>,
    /// Why there is none: `odd-dots`, `odd-lines`, `odd-classes`,
    /// `odd-line-colour`, `odd-class-colour`, `not-found` or `gave-up`;
    /// empty if a pairing was found.
    pub reason: String,
    /// For every label, the index of its twin class in the order the search
    /// visits them, or -1 if the dot is not in play.
    #[wasm_bindgen(js_name = classOf)]
    pub class_of: Vec<i32>,
    /// The colour of every twin class (section 4's refinement), numbered
    /// from 0 in order of first appearance.
    #[wasm_bindgen(js_name = classColours)]
    pub class_colours: Vec<u32>,
    /// The colour of every line of the board as built (`board.line(i)`),
    /// numbered like the classes' (a separate numbering), or -1 if the line
    /// no longer counts.
    #[wasm_bindgen(js_name = lineColours)]
    pub line_colours: Vec<i32>,
    /// The search, as triples `[kind, class, partner]`: kind 0 tries the
    /// pair, 1 finds that it sends a line onto a non-line, 2 undoes it
    /// after the rest of the search failed.
    pub steps: Vec<u32>,
}

/// Runs the engine's mirror search on `board` (a pairing of two separate
/// pieces counts too).
#[wasm_bindgen(js_name = findMirror)]
pub fn find_mirror(board: &Board) -> MirrorSearch {
    let position = board.position();
    let result = mirror::mirror(position);
    let labels = board.labels().last().map_or(0, |&l| l as usize + 1);
    let mut class_of = vec![-1; labels];
    for (i, &class) in result.classes.iter().enumerate() {
        for node in taking_game::nodes_iter(class) {
            class_of[node] = i as i32;
        }
    }
    let line_colours = (0..board.line_count())
        .map(|i| {
            let live = to_nodes(&board.line(i)).unwrap_or(0) & position.nodes();
            position
                .lines()
                .iter()
                .position(|&line| line == live)
                .map_or(-1, |j| result.line_colours[j] as i32)
        })
        .collect();
    let (found, pairs, reason) = match result.verdict {
        Verdict::Pairing(pairs) => (
            true,
            pairs
                .iter()
                .flat_map(|&(a, b)| [a as u32, b as u32])
                .collect(),
            "",
        ),
        Verdict::Refused(reason) => (
            false,
            Vec::new(),
            match reason {
                Reason::OddDots => "odd-dots",
                Reason::OddLines => "odd-lines",
                Reason::OddClasses => "odd-classes",
                Reason::OddLineColour => "odd-line-colour",
                Reason::OddClassColour => "odd-class-colour",
                Reason::NotFound => "not-found",
                Reason::GaveUp => "gave-up",
            },
        ),
    };
    MirrorSearch {
        found,
        pairs,
        reason: reason.to_string(),
        class_of,
        class_colours: result.class_colours.iter().map(|&c| c as u32).collect(),
        line_colours,
        steps: result
            .steps
            .iter()
            .flat_map(|step| match *step {
                Step::Try { class, partner } => [0, class as u32, partner as u32],
                Step::Clash { class, partner } => [1, class as u32, partner as u32],
                Step::Undo { class, partner } => [2, class as u32, partner as u32],
            })
            .collect(),
    }
}

/// Which of the three conditions of a mirror strategy a pairing meets.
#[wasm_bindgen]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MirrorConditions {
    /// Every dot has another dot as partner, whose partner it is.
    #[wasm_bindgen(js_name = pairsUp)]
    pub pairs_up: bool,
    /// Every line goes onto a line.
    #[wasm_bindgen(js_name = linesToLines)]
    pub lines_to_lines: bool,
    /// No line shares a dot with its image.
    #[wasm_bindgen(js_name = offOwnImage)]
    pub off_own_image: bool,
}

/// Checks a pairing of the dots in play: `pairs` is `[a0, b0, a1, b1, …]`.
#[wasm_bindgen(js_name = checkMirror)]
pub fn check_mirror(board: &Board, pairs: Vec<u32>) -> MirrorConditions {
    let mut partner = vec![usize::MAX; taking_game::MAX_NODES];
    for &[a, b] in pairs.as_chunks::<2>().0 {
        let (a, b) = (a as usize, b as usize);
        if a < partner.len() && b < partner.len() {
            partner[a] = b;
            partner[b] = a;
        }
    }
    let c = mirror::check(board.position(), &partner);
    MirrorConditions {
        pairs_up: c.pairs_up,
        lines_to_lines: c.lines_to_lines,
        off_own_image: c.off_own_image,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::solver::nimber;

    fn all_hold(c: MirrorConditions) -> bool {
        c.pairs_up && c.lines_to_lines && c.off_own_image
    }

    fn from_lines(lines: &[&[u32]]) -> Board {
        let lines = lines.iter().map(|l| to_nodes(l).unwrap()).collect();
        Board::from_node_lines(lines, None).unwrap()
    }

    /// The boards of the copycat figure have pairings that meet all three
    /// conditions, and nimber 0.
    #[test]
    fn copycat_boards() {
        for board in [
            Board::heaps(vec![3, 3]).unwrap(),
            Board::rect(2, 4).unwrap(),
            Board::rect(4, 4).unwrap(),
        ] {
            let search = find_mirror(&board);
            assert!(search.found, "{board:?}");
            assert_eq!(search.pairs.len(), board.nodes().len());
            assert!(all_hold(check_mirror(&board, search.pairs.clone())));
            assert_eq!(nimber(&board), 0);
        }
    }

    /// The broken mirrors: the swap of two dots on a line, and the half turn
    /// of the 2×3 grid, which fixes the middle column.
    #[test]
    fn broken_mirrors() {
        let two = Board::heaps(vec![2]).unwrap();
        let c = check_mirror(&two, vec![0, 1]);
        assert!(c.pairs_up && c.lines_to_lines && !c.off_own_image);
        assert_eq!(nimber(&two), 2);
        assert_eq!(find_mirror(&two).reason, "odd-lines");

        let grid = Board::rect(2, 3).unwrap();
        let c = check_mirror(&grid, vec![0, 5, 1, 4, 2, 3]);
        assert!(c.pairs_up && c.lines_to_lines && !c.off_own_image);
        assert_eq!(nimber(&grid), 1);
        assert_eq!(find_mirror(&grid).reason, "odd-lines");
        // Not a pairing at all: a dot left without a partner.
        assert!(!check_mirror(&grid, vec![0, 5, 1, 4]).pairs_up);
    }

    /// The finder's boards: a pairing or the reason, and the nimbers the
    /// text quotes.
    #[test]
    fn finder_boards() {
        let hexagon = from_lines(&[&[5, 0], &[0, 4], &[4, 2], &[2, 3], &[3, 1], &[1, 5]]);
        let cross = from_lines(&[&[0, 1, 2], &[2, 3, 4, 5]]);
        let stairs = from_lines(&[&[0, 1, 2], &[3, 4], &[1, 3], &[2, 4, 5]]);
        let cases = [
            (Board::rect(2, 4).unwrap(), "", 0),
            (hexagon, "", 0),
            (Board::rect(3, 3).unwrap(), "odd-dots", 0),
            (Board::rect(2, 3).unwrap(), "odd-lines", 1),
            (cross, "odd-classes", 6),
            (Board::triangle(3).unwrap(), "odd-line-colour", 2),
            (stairs, "odd-class-colour", 0),
            (
                Board::rect(3, 3).unwrap().play(vec![0]).unwrap(),
                "not-found",
                3,
            ),
        ];
        for (board, reason, value) in cases {
            let search = find_mirror(&board);
            assert_eq!(search.reason, reason, "{board:?}");
            assert_eq!(search.found, reason.is_empty());
            assert_eq!(nimber(&board), value, "{board:?}");
            if search.found {
                assert!(all_hold(check_mirror(&board, search.pairs.clone())));
            }
        }
    }

    /// The hexagon of the step-by-step figure: the search backs up once.
    #[test]
    fn hexagon_steps() {
        let hexagon = from_lines(&[&[5, 0], &[0, 4], &[4, 2], &[2, 3], &[3, 1], &[1, 5]]);
        let search = find_mirror(&hexagon);
        let kinds: Vec<u32> = search.steps.chunks(3).map(|s| s[0]).collect();
        assert_eq!(kinds.len(), 13);
        assert_eq!(kinds.iter().filter(|&&k| k == 1).count(), 4);
        assert_eq!(kinds.iter().filter(|&&k| k == 2).count(), 1);
        // Every dot is its own class, visited in the order 5, 0, 4, 2, 1, 3
        // (around the hexagon: A B C D F E).
        let order: Vec<i32> = (0..6).map(|label| search.class_of[label]).collect();
        assert_eq!(order, vec![1, 4, 3, 5, 2, 0]);
    }

    /// Line colours are reported per line as built, -1 once a line is gone.
    #[test]
    fn line_colours() {
        let triangle = Board::triangle(3).unwrap();
        let search = find_mirror(&triangle);
        assert_eq!(search.line_colours.len(), triangle.line_count());
        let long = search
            .line_colours
            .iter()
            .filter(|&&c| c == search.line_colours[0])
            .count();
        assert_eq!(long, 3);
        let played = Board::rect(2, 2).unwrap().play(vec![0]).unwrap();
        assert!(find_mirror(&played).line_colours.contains(&-1));
    }
}
