//! The maze board: live cells, and walls that split rows and columns into
//! corridors.

use std::{fmt, str::FromStr};

/// A cell of the maze. Cells order row-major.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Cell {
    pub row: usize,
    pub col: usize,
}

impl Cell {
    pub const fn new(row: usize, col: usize) -> Self {
        Self { row, col }
    }

    /// The neighbouring position after this cell along `axis`, which may lie
    /// outside the maze.
    fn after(self, axis: Axis) -> Self {
        match axis {
            Axis::Horizontal => Self::new(self.row, self.col + 1),
            Axis::Vertical => Self::new(self.row + 1, self.col),
        }
    }

    /// The neighbouring position before this cell along `axis`, if any.
    fn before(self, axis: Axis) -> Option<Self> {
        Some(match axis {
            Axis::Horizontal => Self::new(self.row, self.col.checked_sub(1)?),
            Axis::Vertical => Self::new(self.row.checked_sub(1)?, self.col),
        })
    }
}

/// The direction of a corridor. A wall after a cell along an axis splits the
/// corridors along it: a `Horizontal` wall position is the vertical wall right
/// of the cell, a `Vertical` one the horizontal wall below it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Axis {
    Horizontal,
    Vertical,
}

impl Axis {
    pub const BOTH: [Self; 2] = [Self::Horizontal, Self::Vertical];

    pub fn toggled(self) -> Self {
        match self {
            Self::Horizontal => Self::Vertical,
            Self::Vertical => Self::Horizontal,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Horizontal => "horizontal",
            Self::Vertical => "vertical",
        }
    }
}

/// A `rows × cols` maze.
///
/// A corridor is a maximal run of cells in one row or column that no wall
/// separates. A move takes one or more live cells from a single corridor;
/// taking cells never cuts a corridor, only walls do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Maze {
    rows: usize,
    cols: usize,
    /// Row-major, one entry per cell.
    alive: Vec<bool>,
    /// Per [`Axis`], whether a wall follows each cell along it: right of it
    /// for `Horizontal`, below it for `Vertical`. Entries on the far border are
    /// unused.
    walls: [Vec<bool>; 2],
}

impl Maze {
    /// A maze of live cells without walls.
    pub fn open(rows: usize, cols: usize) -> Self {
        assert!(rows > 0 && cols > 0, "a maze must contain a cell");
        let cells = rows * cols;
        Self {
            rows,
            cols,
            alive: vec![true; cells],
            walls: [vec![false; cells], vec![false; cells]],
        }
    }

    /// A small built-in board with corridors of varied lengths.
    pub fn demo() -> Self {
        // Demo position with nimber 20.
        let mut maze = Self::open(4, 5);
        for (row, col) in [(0, 1), (1, 3), (2, 0), (3, 2)] {
            maze.set_wall(Cell::new(row, col), Axis::Horizontal, true);
        }
        for (row, col) in [(1, 0), (1, 4), (2, 2), (2, 3)] {
            maze.set_wall(Cell::new(row, col), Axis::Vertical, true);
        }
        maze
    }

    /// A resized copy that keeps the overlapping cells and walls. New cells
    /// are alive and new wall positions are open, as in [`Maze::open`].
    pub fn resized(&self, rows: usize, cols: usize) -> Self {
        let mut resized = Self::open(rows, cols);
        for cell in self
            .cells()
            .filter(|cell| cell.row < rows && cell.col < cols)
        {
            let (from, to) = (self.index(cell), resized.index(cell));
            resized.alive[to] = self.alive[from];
            for axis in Axis::BOTH {
                resized.walls[axis as usize][to] =
                    self.walls[axis as usize][from] && resized.contains(cell.after(axis));
            }
        }
        resized
    }

    pub fn rows(&self) -> usize {
        self.rows
    }

    pub fn cols(&self) -> usize {
        self.cols
    }

    fn index(&self, cell: Cell) -> usize {
        assert!(self.contains(cell), "{cell:?} is outside the maze");
        cell.row * self.cols + cell.col
    }

    pub fn contains(&self, cell: Cell) -> bool {
        cell.row < self.rows && cell.col < self.cols
    }

    /// All cells, row-major.
    pub fn cells(&self) -> impl Iterator<Item = Cell> + use<> {
        let cols = self.cols;
        (0..self.rows * cols).map(move |i| Cell::new(i / cols, i % cols))
    }

    /// The live cells, row-major.
    pub fn live_cells(&self) -> impl Iterator<Item = Cell> + '_ {
        self.cells().filter(|&cell| self.is_alive(cell))
    }

    pub fn alive_count(&self) -> usize {
        self.alive.iter().filter(|&&alive| alive).count()
    }

    pub fn is_alive(&self, cell: Cell) -> bool {
        self.contains(cell) && self.alive[self.index(cell)]
    }

    pub fn set_alive(&mut self, cell: Cell, alive: bool) {
        let index = self.index(cell);
        self.alive[index] = alive;
    }

    pub fn toggle_alive(&mut self, cell: Cell) {
        self.set_alive(cell, !self.is_alive(cell));
    }

    /// Places or removes the wall between `cell` and the next cell along
    /// `axis`.
    pub fn set_wall(&mut self, cell: Cell, axis: Axis, wall: bool) {
        assert!(
            self.contains(cell.after(axis)),
            "no cell after {cell:?} along {axis:?}"
        );
        let index = self.index(cell);
        self.walls[axis as usize][index] = wall;
    }

    pub fn toggle_wall(&mut self, cell: Cell, axis: Axis) {
        self.set_wall(cell, axis, self.connected(cell, axis));
    }

    /// Whether `cell` and the next cell along `axis` share a corridor.
    pub fn connected(&self, cell: Cell, axis: Axis) -> bool {
        self.contains(cell.after(axis)) && !self.walls[axis as usize][self.index(cell)]
    }

    /// The previous cell along `axis` in the same corridor.
    fn previous(&self, cell: Cell, axis: Axis) -> Option<Cell> {
        cell.before(axis)
            .filter(|&previous| self.connected(previous, axis))
    }

    /// The corridor through `cell` along `axis`, dead cells included.
    pub fn corridor(&self, cell: Cell, axis: Axis) -> Vec<Cell> {
        assert!(self.contains(cell), "{cell:?} is outside the maze");
        let mut first = cell;
        while let Some(previous) = self.previous(first, axis) {
            first = previous;
        }
        std::iter::successors(Some(first), |&cell| {
            self.connected(cell, axis).then(|| cell.after(axis))
        })
        .collect()
    }

    /// Every corridor of the maze along both axes, dead cells included.
    pub fn corridors(&self) -> impl Iterator<Item = (Axis, Vec<Cell>)> + '_ {
        Axis::BOTH.into_iter().flat_map(move |axis| {
            self.cells()
                .filter(move |&cell| self.previous(cell, axis).is_none())
                .map(move |first| (axis, self.corridor(first, axis)))
        })
    }

    /// Takes `selected` from the corridor through `anchor` along `axis`.
    pub fn apply_move(
        &mut self,
        axis: Axis,
        anchor: Cell,
        selected: &[Cell],
    ) -> Result<(), MoveError> {
        if selected.is_empty() {
            return Err(MoveError::Empty);
        }
        if !self.contains(anchor) {
            return Err(MoveError::OutsideBoard);
        }
        let corridor = self.corridor(anchor, axis);
        for (index, &cell) in selected.iter().enumerate() {
            if !self.contains(cell) {
                return Err(MoveError::OutsideBoard);
            }
            if !corridor.contains(&cell) {
                return Err(MoveError::DifferentCorridors);
            }
            if !self.is_alive(cell) {
                return Err(MoveError::AlreadyTaken);
            }
            if selected[..index].contains(&cell) {
                return Err(MoveError::DuplicateNode);
            }
        }
        for &cell in selected {
            self.set_alive(cell, false);
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MoveError {
    Empty,
    OutsideBoard,
    DifferentCorridors,
    AlreadyTaken,
    DuplicateNode,
    /// The game has already ended.
    GameOver,
}

impl fmt::Display for MoveError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Empty => "no node is selected",
            Self::OutsideBoard => "the move leaves the board",
            Self::DifferentCorridors => "all nodes of a move must share a corridor",
            Self::AlreadyTaken => "that node is already taken",
            Self::DuplicateNode => "a node is selected twice",
            Self::GameOver => "the game is over",
        })
    }
}

impl std::error::Error for MoveError {}

/// The text format of a maze, as written by [`Maze`]'s `Display`:
///
/// ```text
/// +---+---+---+
/// | o | o   x |
/// +   +---+   +
/// | o   o   o |
/// +---+---+---+
/// ```
///
/// `o` is a live cell and `x` a taken one; `|` and `---` are walls, spaces
/// open passages. Trailing whitespace and trailing blank lines are ignored.
impl fmt::Display for Maze {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let boundary = |f: &mut fmt::Formatter<'_>, row: Option<usize>| {
            f.write_str("+")?;
            for col in 0..self.cols {
                let open =
                    row.is_some_and(|row| self.connected(Cell::new(row, col), Axis::Vertical));
                f.write_str(if open { "   +" } else { "---+" })?;
            }
            f.write_str("\n")
        };
        boundary(f, None)?;
        for row in 0..self.rows {
            f.write_str("|")?;
            for col in 0..self.cols {
                let cell = Cell::new(row, col);
                let glyph = if self.is_alive(cell) { 'o' } else { 'x' };
                let wall = if self.connected(cell, Axis::Horizontal) {
                    ' '
                } else {
                    '|'
                };
                write!(f, " {glyph} {wall}")?;
            }
            f.write_str("\n")?;
            boundary(f, Some(row))?;
        }
        Ok(())
    }
}

/// Why a maze file could not be read; `line` counts from one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParseMazeError {
    pub line: usize,
    pub message: String,
}

impl fmt::Display for ParseMazeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "line {}: {}", self.line, self.message)
    }
}

impl std::error::Error for ParseMazeError {}

impl FromStr for Maze {
    type Err = ParseMazeError;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let mut lines: Vec<&[u8]> = text
            .lines()
            .map(|line| line.trim_end().as_bytes())
            .collect();
        while lines.last().is_some_and(|line| line.is_empty()) {
            lines.pop();
        }
        let error = |line: usize, message: &str| ParseMazeError {
            line: line + 1,
            message: message.to_owned(),
        };
        let width = lines.first().map_or(0, |line| line.len());
        if lines.len() < 3 || lines.len().is_multiple_of(2) || width < 5 || width % 4 != 1 {
            return Err(error(
                0,
                "expected a maze drawn as in nim_light's maze files",
            ));
        }
        let (rows, cols) = (lines.len() / 2, width / 4);
        let mut maze = Self::open(rows, cols);
        // Rows may lose trailing spaces of open passages, so pad them back.
        let at = |line: usize, column: usize| lines[line].get(column).copied().unwrap_or(b' ');
        for (index, line) in lines.iter().enumerate() {
            if line.len() > width {
                return Err(error(index, "line is longer than the top border"));
            }
        }
        for line in (0..lines.len()).step_by(2) {
            let outer = line == 0 || line + 1 == lines.len();
            for col in 0..=cols {
                if at(line, 4 * col) != b'+' {
                    return Err(error(line, "expected '+' at each corner"));
                }
            }
            for col in 0..cols {
                let segment = [1, 2, 3].map(|offset| at(line, 4 * col + offset));
                let wall = match &segment {
                    b"---" => true,
                    b"   " if !outer => false,
                    _ if outer => return Err(error(line, "the outer border must be closed")),
                    _ => return Err(error(line, "expected '---' or spaces between corners")),
                };
                if !outer {
                    maze.set_wall(Cell::new(line / 2 - 1, col), Axis::Vertical, wall);
                }
            }
        }
        for row in 0..rows {
            let line = 2 * row + 1;
            for col in 0..cols {
                let cell = Cell::new(row, col);
                if at(line, 4 * col) != b'|' && col == 0 {
                    return Err(error(line, "the outer border must be closed"));
                }
                if at(line, 4 * col + 1) != b' ' || at(line, 4 * col + 3) != b' ' {
                    return Err(error(line, "expected a space around each cell"));
                }
                match at(line, 4 * col + 2) {
                    b'o' => {}
                    b'x' => maze.set_alive(cell, false),
                    _ => return Err(error(line, "expected 'o' (live) or 'x' (taken) cells")),
                }
                let wall = match at(line, 4 * col + 4) {
                    b'|' => true,
                    b' ' if col + 1 < cols => false,
                    _ if col + 1 == cols => {
                        return Err(error(line, "the outer border must be closed"));
                    }
                    _ => return Err(error(line, "expected '|' or a space between cells")),
                };
                if col + 1 < cols {
                    maze.set_wall(cell, Axis::Horizontal, wall);
                }
            }
        }
        Ok(maze)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn open_mazes_have_full_rows_and_columns() {
        let maze = Maze::open(2, 3);
        assert_eq!(maze.alive_count(), 6);
        let corridors: Vec<_> = maze.corridors().collect();
        assert_eq!(corridors.len(), 2 + 3);
        assert_eq!(
            corridors[0],
            (
                Axis::Horizontal,
                vec![Cell::new(0, 0), Cell::new(0, 1), Cell::new(0, 2)]
            )
        );
        assert_eq!(
            corridors[4],
            (Axis::Vertical, vec![Cell::new(0, 2), Cell::new(1, 2)])
        );
    }

    #[test]
    fn resizing_preserves_overlapping_nodes_and_walls() {
        let mut maze = Maze::open(2, 3);
        maze.set_alive(Cell::new(1, 2), false);
        maze.set_wall(Cell::new(1, 0), Axis::Horizontal, true);
        maze.set_wall(Cell::new(0, 2), Axis::Vertical, true);

        let grown = maze.resized(3, 4);
        assert_eq!((grown.rows(), grown.cols()), (3, 4));
        assert!(!grown.is_alive(Cell::new(1, 2)));
        assert!(grown.is_alive(Cell::new(2, 3)));
        assert!(!grown.connected(Cell::new(1, 0), Axis::Horizontal));
        assert!(!grown.connected(Cell::new(0, 2), Axis::Vertical));
        assert!(grown.connected(Cell::new(2, 2), Axis::Horizontal));

        let shrunk = grown.resized(2, 2);
        assert_eq!((shrunk.rows(), shrunk.cols()), (2, 2));
        assert!(!shrunk.connected(Cell::new(1, 0), Axis::Horizontal));
        assert!(shrunk.connected(Cell::new(0, 1), Axis::Vertical));

        // Walls on the new border are dropped, not resurrected by growing.
        let mut walled = Maze::open(1, 3);
        walled.set_wall(Cell::new(0, 1), Axis::Horizontal, true);
        assert_eq!(walled.resized(1, 2).resized(1, 3), Maze::open(1, 3));
    }

    #[test]
    fn walls_split_corridors() {
        let mut maze = Maze::open(3, 4);
        maze.set_wall(Cell::new(1, 1), Axis::Horizontal, true);
        maze.set_wall(Cell::new(0, 2), Axis::Vertical, true);

        assert_eq!(
            maze.corridor(Cell::new(1, 0), Axis::Horizontal),
            vec![Cell::new(1, 0), Cell::new(1, 1)]
        );
        assert_eq!(
            maze.corridor(Cell::new(2, 2), Axis::Vertical),
            vec![Cell::new(1, 2), Cell::new(2, 2)]
        );
        assert_eq!(maze.corridors().count(), 4 + 5);
    }

    #[test]
    fn taking_a_node_does_not_cut_the_corridor() {
        let mut maze = Maze::open(1, 3);
        maze.apply_move(Axis::Horizontal, Cell::new(0, 1), &[Cell::new(0, 1)])
            .unwrap();
        assert_eq!(
            maze.corridor(Cell::new(0, 0), Axis::Horizontal),
            vec![Cell::new(0, 0), Cell::new(0, 1), Cell::new(0, 2)]
        );
        assert!(!maze.is_alive(Cell::new(0, 1)));
    }

    #[test]
    fn illegal_moves_are_rejected() {
        let mut maze = Maze::open(2, 2);
        let take = |maze: &mut Maze, cells: &[Cell]| {
            maze.apply_move(Axis::Horizontal, Cell::new(0, 0), cells)
        };
        assert_eq!(take(&mut maze, &[]), Err(MoveError::Empty));
        assert_eq!(
            take(&mut maze, &[Cell::new(0, 0), Cell::new(1, 0)]),
            Err(MoveError::DifferentCorridors)
        );
        assert_eq!(
            take(&mut maze, &[Cell::new(0, 1), Cell::new(0, 1)]),
            Err(MoveError::DuplicateNode)
        );
        assert_eq!(maze.alive_count(), 4);
        take(&mut maze, &[Cell::new(0, 1)]).unwrap();
        assert_eq!(
            take(&mut maze, &[Cell::new(0, 1)]),
            Err(MoveError::AlreadyTaken)
        );
    }

    #[test]
    fn text_format_round_trips() {
        let mut maze = Maze::demo();
        maze.set_alive(Cell::new(2, 3), false);
        let text = maze.to_string();
        assert_eq!(text.parse::<Maze>(), Ok(maze.clone()));
        // Editors may strip trailing spaces and add a final blank line.
        let trimmed: String = text
            .lines()
            .map(|line| format!("{}  \n", line.trim_end()))
            .collect();
        assert_eq!((trimmed + "\n").parse::<Maze>(), Ok(maze));

        let single = Maze::open(1, 1);
        assert_eq!(single.to_string(), "+---+\n| o |\n+---+\n");
        assert_eq!(single.to_string().parse::<Maze>(), Ok(single));
    }

    #[test]
    fn text_format_documented_example() {
        let maze: Maze =
            "+---+---+---+\n| o | o   x |\n+   +---+   +\n| o   o   o |\n+---+---+---+\n"
                .parse()
                .unwrap();
        assert_eq!((maze.rows(), maze.cols()), (2, 3));
        assert!(!maze.is_alive(Cell::new(0, 2)));
        assert_eq!(maze.alive_count(), 5);
        assert!(!maze.connected(Cell::new(0, 0), Axis::Horizontal));
        assert!(maze.connected(Cell::new(0, 1), Axis::Horizontal));
        assert!(maze.connected(Cell::new(0, 0), Axis::Vertical));
        assert!(!maze.connected(Cell::new(0, 1), Axis::Vertical));
        assert!(maze.connected(Cell::new(0, 2), Axis::Vertical));
    }

    #[test]
    fn malformed_text_is_rejected() {
        for (text, line) in [
            ("", 1),
            ("+---+\n| o |\n", 1),
            ("+---+\n| o  \n+---+\n", 2),
            ("+---+\n| ? |\n+---+\n", 2),
            ("+   +\n| o |\n+---+\n", 1),
            ("+---+---+\n| o - o |\n+---+---+\n", 2),
            ("+---+---+\n| o | o |\n+---+---+---\n", 3),
            ("+---+---+\n| o | o |\n+-- +---+\n", 3),
        ] {
            assert_eq!(
                text.parse::<Maze>().map_err(|error| error.line),
                Err(line),
                "{text:?}"
            );
        }
    }
}
