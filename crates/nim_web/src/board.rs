//! Boards: a labelled position plus where to draw each node.

use taking_game::{Builder, MAX_NODES, Nodes, Position, nodes_iter};
use wasm_bindgen::prelude::*;

/// A taking-game position as a figure sees it.
///
/// Nodes are labelled `0..128`. A board remembers the lines it started with
/// and a position for every label, so a figure can draw taken nodes too.
/// Boards are values: [`Board::play`] returns a new board.
#[wasm_bindgen]
#[derive(Clone, Debug)]
pub struct Board {
    /// The lines as built, over all labels ever on the board, without lines
    /// contained in others.
    lines: Vec<Nodes>,
    /// `x, y` for every label below `labels`, `NaN` for unused labels.
    xy: Vec<f64>,
    /// What is left to play.
    position: Position,
}

/// A move: the nodes it takes and, after an analysis, the nimber it leaves.
#[wasm_bindgen(getter_with_clone)]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Move {
    /// The labels of the nodes taken.
    pub take: Vec<u32>,
    /// The nimber of the position after the move, if it was computed.
    pub nimber: Option<u32>,
}

/// Errors are thrown as JavaScript `Error`s. On native targets (tests) they
/// panic instead, since there is no JavaScript to throw to.
pub(crate) fn fail(message: &str) -> JsError {
    if cfg!(target_arch = "wasm32") {
        JsError::new(message)
    } else {
        panic!("{message}")
    }
}

pub(crate) fn to_nodes(labels: &[u32]) -> Result<Nodes, JsError> {
    labels.iter().try_fold(0, |nodes: Nodes, &label| {
        if (label as usize) < MAX_NODES {
            Ok(nodes | 1 << label)
        } else {
            Err(fail(&format!("node {label} is not below {MAX_NODES}")))
        }
    })
}

pub(crate) fn to_labels(nodes: Nodes) -> Vec<u32> {
    nodes_iter(nodes).map(|node| node as u32).collect()
}

impl Board {
    /// A board from lines over labels, laid out by `place(label)`.
    pub(crate) fn new(lines: Vec<Nodes>, place: impl Fn(usize) -> (f64, f64)) -> Self {
        // Drop lines inside other lines: they add no moves and no drawing.
        let position = Position::new(lines);
        let lines = position.lines().to_vec();
        let all = lines.iter().fold(0, |all: Nodes, line| all | line);
        let labels = (Nodes::BITS - all.leading_zeros()) as usize;
        let mut xy = vec![f64::NAN; 2 * labels];
        for node in nodes_iter(all) {
            (xy[2 * node], xy[2 * node + 1]) = place(node);
        }
        Self {
            position,
            lines,
            xy,
        }
    }

    fn from_builder(builder: &Builder, place: impl Fn(usize) -> (f64, f64)) -> Self {
        let lines = builder
            .lines()
            .iter()
            .map(|line| line.iter().fold(0, |nodes: Nodes, &n| nodes | 1 << n))
            .collect();
        Self::new(lines, place)
    }

    /// The position left to play, for bindings in other modules.
    pub(crate) fn position(&self) -> &Position {
        &self.position
    }

    /// A board with the same drawing but a different position.
    pub(crate) fn with_position(&self, position: Position) -> Self {
        Self {
            position,
            ..self.clone()
        }
    }
}

#[wasm_bindgen]
impl Board {
    /// Nim heaps, one row per heap: `Board.heaps([3, 4, 5])`.
    pub fn heaps(sizes: Vec<u32>) -> Result<Board, JsError> {
        let total: u32 = sizes.iter().sum();
        if total as usize > MAX_NODES {
            return Err(fail(&format!("at most {MAX_NODES} nodes")));
        }
        let mut lines = Vec::new();
        let mut place = Vec::new();
        for (row, &size) in sizes.iter().enumerate() {
            let first = place.len();
            place.extend((0..size).map(|i| (i as f64, row as f64)));
            if size > 0 {
                lines.push(Nodes::MAX >> (Nodes::BITS - size) << first);
            }
        }
        Ok(Self::new(lines, |node| place[node]))
    }

    /// A `rows × cols` grid whose rows and columns are lines. The node in row
    /// `r` and column `c` has label `c * rows + r`.
    pub fn rect(rows: u32, cols: u32) -> Result<Board, JsError> {
        let (rows, cols) = (rows as usize, cols as usize);
        if rows * cols > MAX_NODES {
            return Err(fail(&format!("at most {MAX_NODES} nodes")));
        }
        Ok(Self::from_builder(&Builder::rect(rows, cols), |node| {
            ((node / rows) as f64, (node % rows) as f64)
        }))
    }

    /// A triangle of side `side` with lines in all three directions. The node
    /// `x` steps along row `y` (counted from the bottom) has label
    /// `y * side + x`.
    pub fn triangle(side: u32) -> Result<Board, JsError> {
        let side = side as usize;
        if side * side > MAX_NODES {
            return Err(fail("a triangle has a side of at most 11"));
        }
        let height = 3f64.sqrt() / 2.0;
        Ok(Self::from_builder(&Builder::triangle(side), |node| {
            let (x, y) = ((node % side) as f64, (node / side) as f64);
            (x + y / 2.0, (side as f64 - 1.0 - y) * height)
        }))
    }

    /// Kayles: a row of `size` pins; a move takes one pin or two neighbours.
    pub fn kayles(size: u32) -> Result<Board, JsError> {
        if size as usize > MAX_NODES {
            return Err(fail(&format!("at most {MAX_NODES} nodes")));
        }
        Ok(Self::from_builder(
            &Builder::kayles(size as usize),
            |node| (node as f64, 0.0),
        ))
    }

    /// Any board: `lines` is an array of arrays of labels below 128, and `xy`
    /// optionally gives `x, y` for every label (`[x0, y0, x1, y1, …]`).
    /// Without it the nodes are placed on a circle.
    #[wasm_bindgen(js_name = fromLines)]
    pub fn from_lines(lines: js_sys::Array, xy: Option<Vec<f64>>) -> Result<Board, JsError> {
        let lines = lines
            .iter()
            .map(|line| {
                let labels: Vec<u32> = js_sys::Array::from(&line)
                    .iter()
                    .map(|label| label.as_f64().unwrap_or(f64::NAN) as u32)
                    .collect();
                to_nodes(&labels)
            })
            .collect::<Result<Vec<_>, _>>()?;
        Self::from_node_lines(lines, xy)
    }

    /// The labels of the nodes still in play, in increasing order.
    pub fn nodes(&self) -> Vec<u32> {
        to_labels(self.position.nodes())
    }

    /// The labels of all nodes the board started with.
    pub fn labels(&self) -> Vec<u32> {
        to_labels(self.lines.iter().fold(0, |all, line| all | line))
    }

    /// `[x0, y0, x1, y1, …]` for every label, `NaN` where a label is unused.
    pub fn layout(&self) -> Vec<f64> {
        self.xy.clone()
    }

    /// How many lines the board started with.
    #[wasm_bindgen(js_name = lineCount)]
    pub fn line_count(&self) -> usize {
        self.lines.len()
    }

    /// The labels on line `i` as built (taken nodes included).
    pub fn line(&self, i: usize) -> Vec<u32> {
        self.lines
            .get(i)
            .map_or_else(Vec::new, |&line| to_labels(line))
    }

    /// Whether the game is over: no node is left.
    #[wasm_bindgen(js_name = isOver)]
    pub fn is_over(&self) -> bool {
        self.position.is_empty()
    }

    /// Whether taking `take` (labels) is a legal move.
    #[wasm_bindgen(js_name = isMove)]
    pub fn is_move(&self, take: Vec<u32>) -> bool {
        to_nodes(&take).is_ok_and(|take| self.position.is_move(take))
    }

    /// Whether `selection` can still grow into a move: some line holds all
    /// of it. Unlike [`Board::is_move`], the empty selection is fine.
    #[wasm_bindgen(js_name = canExtend)]
    pub fn can_extend(&self, selection: Vec<u32>) -> bool {
        to_nodes(&selection).is_ok_and(|selection| {
            self.position
                .lines()
                .iter()
                .any(|&line| selection & !line == 0)
        })
    }

    /// The board after taking `take`; throws if it is not a move.
    pub fn play(&self, take: Vec<u32>) -> Result<Board, JsError> {
        let nodes = to_nodes(&take)?;
        if !self.position.is_move(nodes) {
            return Err(fail(&format!("{take:?} is not a move")));
        }
        Ok(self.with_position(self.position.play(nodes)))
    }

    /// One move per class of interchangeable moves (nodes on exactly the
    /// same lines are interchangeable), without nimbers.
    pub fn moves(&self) -> Vec<Move> {
        self.position
            .moves()
            .into_iter()
            .map(|take| Move {
                take: to_labels(take),
                nimber: None,
            })
            .collect()
    }

    /// The board as the engine sees it: its reduced lines.
    #[wasm_bindgen(js_name = toString)]
    pub fn to_string_js(&self) -> String {
        format!("{:?}", self.position)
    }
}

impl Board {
    /// Like [`Board::from_lines`], for lines as node sets.
    pub(crate) fn from_node_lines(
        lines: Vec<Nodes>,
        xy: Option<Vec<f64>>,
    ) -> Result<Self, JsError> {
        let all = lines.iter().fold(0, |all: Nodes, line| all | line);
        let labels = (Nodes::BITS - all.leading_zeros()) as usize;
        match xy {
            Some(xy) if xy.len() < 2 * labels => Err(fail(&format!(
                "xy has {} numbers; {} labels need {}",
                xy.len(),
                labels,
                2 * labels
            ))),
            Some(xy) => Ok(Self::new(lines, |node| (xy[2 * node], xy[2 * node + 1]))),
            None => {
                let count = all.count_ones() as f64;
                let rank = |node: usize| (all & ((1 << node) - 1)).count_ones() as f64;
                Ok(Self::new(lines, |node| {
                    let angle = std::f64::consts::TAU * rank(node) / count;
                    (angle.sin() * count / 4.0, -angle.cos() * count / 4.0)
                }))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rect_labels_and_layout() {
        let board = Board::rect(2, 3).unwrap();
        assert_eq!(board.nodes(), vec![0, 1, 2, 3, 4, 5]);
        assert_eq!(board.line_count(), 5);
        // Label 3 is row 1, column 1.
        assert_eq!(&board.layout()[6..8], &[1.0, 1.0]);
        assert!(board.is_move(vec![0, 2, 4]));
        assert!(!board.is_move(vec![0, 3]));
        assert!(board.can_extend(vec![]));
        assert!(!board.can_extend(vec![0, 3]));
    }

    #[test]
    fn heaps_play_out() {
        let mut board = Board::heaps(vec![1, 2, 3]).unwrap();
        assert_eq!(board.labels(), vec![0, 1, 2, 3, 4, 5]);
        assert_eq!(&board.layout()[2 * 3..2 * 3 + 2], &[0.0, 2.0]);
        board = board.play(vec![3, 4, 5]).unwrap();
        board = board.play(vec![1]).unwrap();
        assert_eq!(board.nodes(), vec![0, 2]);
        assert_eq!(board.labels().len(), 6);
        assert_eq!(board.moves().len(), 2);
        board = board.play(vec![0]).unwrap().play(vec![2]).unwrap();
        assert!(board.is_over());
    }

    #[test]
    fn triangle_layout() {
        let board = Board::triangle(3).unwrap();
        assert_eq!(board.nodes().len(), 6);
        // The bottom row is the longest; the apex (label 6) is above it.
        let xy = board.layout();
        assert_eq!(xy[1], 2.0 * 3f64.sqrt() / 2.0);
        assert!(xy[13] < 1e-9 && xy[12] == 1.0);
        assert!(xy[2 * 5].is_nan()); // x = 2, y = 1 is outside
    }

    #[test]
    fn custom_layout() {
        let board = Board::from_node_lines(vec![0b011, 0b110], None).unwrap();
        assert_eq!(board.layout().len(), 6);
        assert!(board.layout().iter().all(|v| v.is_finite()));
    }
}
