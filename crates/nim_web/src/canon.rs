//! Bindings for section 4: Same game, different drawing.
//!
//! The normal forms the engine gives a board, and the steps on the way to
//! them, from [`taking_game::explain::labelling`]: twin classes, colour
//! refinement, and the search tree of numberings.

use taking_game::{Fingerprint, Part, explain::labelling as explain, nodes_iter};
use wasm_bindgen::prelude::*;

use crate::board::{Board, fail, to_labels};

/// One part of a board's normal form.
#[wasm_bindgen(getter_with_clone)]
#[derive(Clone, Debug)]
pub struct NormalPart {
    /// `"heap"` (a single line), `"grid"` (a sorted bit matrix) or
    /// `"general"`.
    pub kind: String,
    /// The number of lines.
    #[wasm_bindgen(js_name = lineCount)]
    pub line_count: u32,
    /// The size of each twin class, in the part's order.
    pub counts: Vec<u32>,
    /// Which classes lie on which lines: entry `line * counts.length +
    /// class` is 1 if the class lies on the line.
    pub incidence: Vec<u8>,
    /// For grids, the eight rows of the sorted matrix (bit `c` of row `r`
    /// is the node in row `r`, column `c`); empty otherwise.
    pub matrix: Vec<u8>,
    /// The cache key, as 32 hexadecimal digits.
    pub fingerprint: String,
}

fn hex(fingerprint: Fingerprint) -> String {
    let [a, b] = fingerprint.0;
    format!("{a:016x}{b:016x}")
}

fn rows(matrix: u64) -> Vec<u8> {
    matrix.to_le_bytes().to_vec()
}

impl From<&Part> for NormalPart {
    fn from(part: &Part) -> Self {
        let classes = part.classes();
        let line_count = part.line_count();
        let grid = explain::grid_form(part);
        let kind = match (grid, line_count) {
            (Some(_), _) => "grid",
            (None, 1) => "heap",
            _ => "general",
        };
        Self {
            kind: kind.into(),
            line_count: line_count as u32,
            counts: classes.iter().map(|&(_, count)| count).collect(),
            incidence: (0..line_count)
                .flat_map(|line| {
                    classes
                        .iter()
                        .map(move |&(lines, _)| (lines >> line & 1) as u8)
                })
                .collect(),
            matrix: grid.map_or_else(Vec::new, rows),
            fingerprint: hex(part.fingerprint()),
        }
    }
}

/// The normal form of `board`: its parts as the solver's cache sees them.
/// Heaps are merged into one and equal parts cancel, as in the solver.
#[wasm_bindgen(js_name = normalForm)]
pub fn normal_form(board: &Board) -> Vec<NormalPart> {
    board
        .position()
        .parts()
        .iter()
        .map(NormalPart::from)
        .collect()
}

/// A class of twins: nodes on exactly the same lines.
#[wasm_bindgen(getter_with_clone)]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TwinClass {
    /// The labels of its nodes.
    pub nodes: Vec<u32>,
    /// How many lines pass through it.
    pub lines: u32,
}

/// The twin classes of `board`, as the engine forms them.
#[wasm_bindgen(js_name = twinClasses)]
pub fn twin_classes(board: &Board) -> Vec<TwinClass> {
    explain::twins(board.position())
        .into_iter()
        .map(|twins| TwinClass {
            nodes: to_labels(twins.nodes),
            lines: twins.lines.count_ones(),
        })
        .collect()
}

/// How many different sets of nodes a move on `board` could take. Throws for
/// lines of more than 20 nodes.
#[wasm_bindgen(js_name = rawMoveCount)]
pub fn raw_move_count(board: &Board) -> Result<u32, JsError> {
    if board
        .position()
        .lines()
        .iter()
        .any(|line| line.count_ones() > 20)
    {
        return Err(fail("rawMoveCount takes lines of at most 20 nodes"));
    }
    Ok(explain::raw_move_count(board.position()) as u32)
}

/// The lines of a board as the engine numbers them on input, and the twin
/// class of every label.
#[wasm_bindgen(getter_with_clone)]
#[derive(Clone, Debug)]
pub struct Drawing {
    /// For every label of the board, the index of its twin class, or -1
    /// for labels not in play.
    #[wasm_bindgen(js_name = classOf)]
    pub class_of: Vec<i32>,
    /// The size of each twin class.
    #[wasm_bindgen(js_name = classSizes)]
    pub class_sizes: Vec<u32>,
    /// How many lines pass through each twin class.
    #[wasm_bindgen(js_name = classLines)]
    pub class_lines: Vec<u32>,
    /// The lines: their labels one after another; `lineSizes` splits them.
    pub lines: Vec<u32>,
    #[wasm_bindgen(js_name = lineSizes)]
    pub line_sizes: Vec<u32>,
}

fn drawing(board: &Board, twins: &[explain::Twins]) -> Drawing {
    let mut class_of = vec![-1; board.labels().last().map_or(0, |&l| l as usize + 1)];
    for (i, twins) in twins.iter().enumerate() {
        for node in nodes_iter(twins.nodes) {
            class_of[node] = i as i32;
        }
    }
    let lines = board.position().lines();
    Drawing {
        class_of,
        class_sizes: twins.iter().map(|t| t.nodes.count_ones()).collect(),
        class_lines: twins.iter().map(|t| t.lines.count_ones()).collect(),
        lines: lines.iter().flat_map(|&line| to_labels(line)).collect(),
        line_sizes: lines.iter().map(|line| line.count_ones()).collect(),
    }
}

/// How a line or a twin class got its colour in one round: its old colour
/// and the colours it was combined with.
#[wasm_bindgen(getter_with_clone)]
#[derive(Clone, Debug)]
pub struct RecipeView {
    /// The colour before the round.
    pub old: u32,
    /// For a line, the new colours of its classes; for a class, the old
    /// colours of its lines. Sorted, with repeats.
    pub with: Vec<u32>,
}

/// The colours after one step of refinement. Colours are numbered from 0; a
/// colour that splits keeps its number for one piece.
#[wasm_bindgen(getter_with_clone)]
#[derive(Clone, Debug)]
pub struct ColouringView {
    /// The colour of every twin class.
    #[wasm_bindgen(js_name = classColours)]
    pub class_colours: Vec<u32>,
    /// The colour of every line.
    #[wasm_bindgen(js_name = lineColours)]
    pub line_colours: Vec<u32>,
    /// How many groups of tied lines there are.
    pub cells: u32,
    /// How each class got its colour, one per class; empty if this step
    /// did not recolour the classes.
    #[wasm_bindgen(js_name = classRecipes)]
    pub class_recipes: Vec<RecipeView>,
    /// How each line got its colour, one per line; empty if this step is
    /// not a round of refinement.
    #[wasm_bindgen(js_name = lineRecipes)]
    pub line_recipes: Vec<RecipeView>,
}

fn recipes(recipes: Option<&Vec<explain::Recipe>>) -> Vec<RecipeView> {
    recipes.map_or_else(Vec::new, |recipes| {
        recipes
            .iter()
            .map(|r| RecipeView {
                old: r.old,
                with: r.with.clone(),
            })
            .collect()
    })
}

impl From<&explain::Colouring> for ColouringView {
    fn from(colouring: &explain::Colouring) -> Self {
        Self {
            class_colours: colouring.classes.clone(),
            line_colours: colouring.lines.clone(),
            cells: colouring.cells as u32,
            class_recipes: recipes(colouring.class_recipes.as_ref()),
            line_recipes: recipes(colouring.line_recipes.as_ref()),
        }
    }
}

/// The colour refinement of a connected board, round by round.
#[wasm_bindgen(getter_with_clone)]
#[derive(Clone, Debug)]
pub struct LabellingView {
    pub drawing: Drawing,
    /// The colours at the start (classes by size and number of lines, all
    /// lines alike), then after every round until a round splits nothing
    /// or every line has a colour of its own.
    pub rounds: Vec<ColouringView>,
    /// The cache key of the general form, as 32 hexadecimal digits.
    pub fingerprint: String,
}

/// Reruns the engine's colour refinement of `board`. Throws unless the board
/// is connected with at least two lines. (The solver would store a grid as
/// a matrix instead; this is the general form all the same.)
#[wasm_bindgen]
pub fn labelling(board: &Board) -> Result<LabellingView, JsError> {
    let labelling = explain::labelling(board.position())
        .ok_or_else(|| fail("labelling takes a connected board with at least two lines"))?;
    Ok(LabellingView {
        drawing: drawing(board, &labelling.twins),
        rounds: labelling.rounds.iter().map(ColouringView::from).collect(),
        fingerprint: hex(labelling.part.fingerprint()),
    })
}

/// A write-up as a string of hexadecimal digits. Two write-ups of one board
/// compare as strings the way the engine compares them.
fn writeup(words: &[u64]) -> String {
    words.iter().map(|w| format!("{w:016x}")).collect()
}

/// A complete numbering of the lines and the write-up it gives.
#[wasm_bindgen(getter_with_clone)]
#[derive(Clone, Debug)]
pub struct NumberingView {
    /// Line `order[i]` gets number `i`.
    pub order: Vec<u32>,
    /// The write-up, as hexadecimal digits: compare as strings.
    pub writeup: String,
    /// The write-up as a part: its table and fingerprint.
    pub part: NormalPart,
    /// Lines still tied that swap freely, group after group; `tieSizes`
    /// splits them.
    pub ties: Vec<u32>,
    #[wasm_bindgen(js_name = tieSizes)]
    pub tie_sizes: Vec<u32>,
}

/// One level of the search tree: a line chosen, then refinement.
#[wasm_bindgen(getter_with_clone)]
#[derive(Clone, Debug)]
pub struct LevelView {
    /// The line chosen to get here, or -1 at the root.
    pub chosen: i32,
    /// How many rounds refinement took here.
    pub rounds: u32,
    /// The stable colours this level ends with.
    pub stable: ColouringView,
}

/// A node of the engine's search tree.
#[wasm_bindgen(getter_with_clone)]
#[derive(Clone, Debug)]
pub struct ChoiceView {
    pub drawing: Drawing,
    /// The root, then one level per chosen line.
    pub levels: Vec<LevelView>,
    /// The group of tied lines the engine branches on here, in the order
    /// it tries them; empty at the end of a path.
    pub branch: Vec<u32>,
    /// At the end of a path, the numbering it gives.
    pub end: Option<NumberingView>,
}

/// Follows the engine's search tree on `board` along `path`: refine, then
/// for each line of `path` give it a colour of its own and refine again.
/// Each line must be in the group the engine branches on at that point.
#[wasm_bindgen(js_name = chooseLines)]
pub fn choose_lines(board: &Board, path: Vec<u32>) -> Result<ChoiceView, JsError> {
    let path: Vec<usize> = path.iter().map(|&l| l as usize).collect();
    let node = explain::choose(board.position(), &path).map_err(|error| match error {
        explain::PathError::NotLabelled => {
            fail("chooseLines takes a connected board with at least two lines")
        }
        explain::PathError::Ended(at) => fail(&format!("the path ends before choice {at}")),
        explain::PathError::NotInBranch(at) => {
            fail(&format!("choice {at} is not in the group of tied lines"))
        }
    })?;
    Ok(ChoiceView {
        drawing: drawing(board, &node.twins),
        levels: node
            .levels
            .iter()
            .map(|level| LevelView {
                chosen: level.chosen.map_or(-1, |l| l as i32),
                rounds: level.rounds.len() as u32 - 1,
                stable: level.stable().into(),
            })
            .collect(),
        branch: node
            .branch
            .unwrap_or_default()
            .iter()
            .map(|&l| l as u32)
            .collect(),
        end: node.end.map(|end| NumberingView {
            order: end.order.iter().map(|&l| l as u32).collect(),
            writeup: writeup(&end.writeup),
            part: NormalPart::from(&end.part),
            ties: end.ties.iter().flatten().map(|&l| l as u32).collect(),
            tie_sizes: end.ties.iter().map(|t| t.len() as u32).collect(),
        }),
    })
}

/// One thing the engine did during its search.
#[wasm_bindgen(getter_with_clone)]
#[derive(Clone, Debug)]
pub struct RunEvent {
    /// `"numbering"`, `"swap"` or `"skip"`.
    pub kind: String,
    /// The choices that led here.
    pub path: Vec<u32>,
    /// For a numbering: line `order[i]` gets number `i`.
    pub order: Vec<u32>,
    /// For a numbering: its write-up, compare as strings.
    pub writeup: String,
    /// For a numbering: `"first"`, `"like first"`, `"better"`, `"like
    /// best"` or `"worse"`.
    pub verdict: String,
    /// A symmetry, if the event shows or uses one: line `l` goes to line
    /// `symmetry[l]`. Empty otherwise.
    pub symmetry: Vec<u32>,
    /// For a numbering: the branches skipped because of its symmetry, as
    /// paths one after another; `skippedSizes` splits them.
    pub skipped: Vec<u32>,
    #[wasm_bindgen(js_name = skippedSizes)]
    pub skipped_sizes: Vec<u32>,
    /// For a skip: the line not tried, and the line already tried that the
    /// symmetry takes it to; -1 otherwise.
    pub line: i32,
    pub onto: i32,
}

/// The engine's own search on a board.
#[wasm_bindgen(getter_with_clone)]
#[derive(Clone, Debug)]
pub struct RunView {
    pub events: Vec<RunEvent>,
    /// How many numberings the engine reached.
    pub leaves: u32,
    /// How many numberings the whole tree has.
    pub tree: u32,
    /// The write-up it kept, and its fingerprint.
    pub writeup: String,
    pub fingerprint: String,
}

fn indices(lines: &[usize]) -> Vec<u32> {
    lines.iter().map(|&l| l as u32).collect()
}

/// Reruns the engine's search for the smallest write-up of `board` and
/// reports what it did. Throws unless the board is connected with at least
/// two lines.
#[wasm_bindgen(js_name = engineRun)]
pub fn engine_run(board: &Board) -> Result<RunView, JsError> {
    let run = explain::engine_run(board.position())
        .ok_or_else(|| fail("engineRun takes a connected board with at least two lines"))?;
    let empty = || RunEvent {
        kind: String::new(),
        path: Vec::new(),
        order: Vec::new(),
        writeup: String::new(),
        verdict: String::new(),
        symmetry: Vec::new(),
        skipped: Vec::new(),
        skipped_sizes: Vec::new(),
        line: -1,
        onto: -1,
    };
    let events = run
        .events
        .iter()
        .map(|event| match event {
            explain::Event::Numbering {
                path,
                order,
                writeup: words,
                verdict,
                symmetry,
                skipped,
            } => RunEvent {
                kind: "numbering".into(),
                path: indices(path),
                order: indices(order),
                writeup: writeup(words),
                verdict: match verdict {
                    explain::Verdict::First => "first",
                    explain::Verdict::LikeFirst => "like first",
                    explain::Verdict::Better => "better",
                    explain::Verdict::LikeBest => "like best",
                    explain::Verdict::Worse => "worse",
                }
                .into(),
                symmetry: symmetry.as_deref().map_or_else(Vec::new, indices),
                skipped: skipped.iter().flatten().map(|&l| l as u32).collect(),
                skipped_sizes: skipped.iter().map(|p| p.len() as u32).collect(),
                ..empty()
            },
            explain::Event::Swap { symmetry } => RunEvent {
                kind: "swap".into(),
                symmetry: indices(symmetry),
                ..empty()
            },
            explain::Event::Skip {
                path,
                line,
                onto,
                symmetry,
            } => RunEvent {
                kind: "skip".into(),
                path: indices(path),
                symmetry: indices(symmetry),
                line: *line as i32,
                onto: *onto as i32,
                ..empty()
            },
        })
        .collect();
    let best = NormalPart::from(&run.part);
    Ok(RunView {
        events,
        leaves: run.leaves as u32,
        tree: run.tree as u32,
        writeup: writeup(&run.writeup),
        fingerprint: best.fingerprint,
    })
}

#[cfg(test)]
mod tests {
    use taking_game::{Builder, explain::labelling::count_forms};

    use super::*;

    #[test]
    fn renamed_boards_share_a_normal_form() {
        // A triangle without two corner-adjacent dots, and the same board
        // with its labels reversed.
        let board = Board::triangle(4).unwrap().play(vec![0]).unwrap();
        let lines: Vec<_> = board.position().lines().to_vec();
        let renamed: Vec<_> = lines
            .iter()
            .map(|&line| nodes_iter(line).fold(0u128, |set, n| set | 1 << (20 - n)))
            .collect();
        let renamed = Board::from_node_lines(renamed, None).unwrap();
        let a = normal_form(&board);
        let b = normal_form(&renamed);
        assert_eq!(a.len(), 1);
        assert_eq!(a[0].fingerprint, b[0].fingerprint);
        assert_eq!(a[0].kind, "general");
        assert_eq!(normal_form(&Board::rect(3, 4).unwrap())[0].kind, "grid");
        assert_eq!(normal_form(&Board::heaps(vec![5]).unwrap())[0].kind, "heap");
    }

    #[test]
    fn labelling_of_a_triangle() {
        let board = Board::triangle(4).unwrap();
        let view = labelling(&board).unwrap();
        assert_eq!(view.drawing.class_sizes.len(), 10);
        assert_eq!(view.drawing.line_sizes.len(), 9);
        assert!(view.rounds[0].line_recipes.is_empty());
        assert_eq!(view.rounds[1].line_recipes.len(), 9);
        // A triangle is no grid, so the solver keeps the general form.
        assert_eq!(view.fingerprint, normal_form(&board)[0].fingerprint);
    }

    /// Walking the tree by hand on the whole triangle ends in the engine's
    /// write-up, and the engine's run agrees.
    #[test]
    fn choosing_on_a_triangle() {
        let board = Board::triangle(4).unwrap();
        let run = engine_run(&board).unwrap();
        let mut path = Vec::new();
        loop {
            let node = choose_lines(&board, path.clone()).unwrap();
            if let Some(end) = node.end {
                assert_eq!(end.writeup, run.writeup);
                assert_eq!(end.part.fingerprint, normal_form(&board)[0].fingerprint);
                break;
            }
            path.push(node.branch[0]);
        }
        assert_eq!(run.fingerprint, normal_form(&board)[0].fingerprint);
        assert!(run.leaves <= run.tree);
    }

    /// The numbers the section's text gives.
    #[test]
    fn facts_on_the_page() {
        let count = count_forms(&Builder::rect(4, 4).build());
        assert_eq!(count.positions, 65_536);
        assert_eq!(count.pieces, 55_829);
        assert_eq!(count.parts, 153);
        assert_eq!(count.games, 149);
        let count = count_forms(&Builder::triangle(5).build());
        assert_eq!(count.positions, 32_768);
        assert_eq!(count.pieces, 31_708);
        assert_eq!(count.parts, 2_593);
        assert_eq!(count.games, 2_593);
    }
}
