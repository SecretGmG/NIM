//! The maze board: live cells, and walls that split rows and columns into
//! corridors.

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
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Axis {
    Horizontal,
    Vertical,
}

impl Axis {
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
    /// Whether a wall is to the right of each cell (the last column is unused).
    right_walls: Vec<bool>,
    /// Whether a wall is below each cell (the last row is unused).
    down_walls: Vec<bool>,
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
            right_walls: vec![false; cells],
            down_walls: vec![false; cells],
        }
    }

    /// A small built-in board with corridors of varied lengths.
    pub fn demo() -> Self {
        let mut maze = Self::open(6, 8);
        for (row, left_col) in [
            (0, 1),
            (0, 5),
            (1, 3),
            (2, 0),
            (2, 4),
            (3, 2),
            (3, 6),
            (4, 1),
            (4, 5),
            (5, 3),
        ] {
            maze.set_vertical_wall(row, left_col, true);
        }
        for (top_row, col) in [
            (0, 2),
            (0, 6),
            (1, 0),
            (1, 4),
            (2, 2),
            (2, 3),
            (2, 7),
            (3, 1),
            (3, 5),
            (4, 3),
            (4, 6),
        ] {
            maze.set_horizontal_wall(top_row, col, true);
        }
        maze
    }

    /// A resized copy that keeps the overlapping cells and walls. New cells
    /// are alive and new wall positions are open, as in [`Maze::open`].
    pub fn resized(&self, rows: usize, cols: usize) -> Self {
        let mut resized = Self::open(rows, cols);
        for row in 0..self.rows.min(rows) {
            for col in 0..self.cols.min(cols) {
                let (from, to) = (
                    self.index(Cell::new(row, col)),
                    resized.index(Cell::new(row, col)),
                );
                resized.alive[to] = self.alive[from];
                resized.right_walls[to] = self.right_walls[from] && col + 1 < cols;
                resized.down_walls[to] = self.down_walls[from] && row + 1 < rows;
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

    /// Places or removes the wall between `(row, left_col)` and its right
    /// neighbour.
    pub fn set_vertical_wall(&mut self, row: usize, left_col: usize, wall: bool) {
        assert!(
            left_col + 1 < self.cols,
            "no cell right of column {left_col}"
        );
        let index = self.index(Cell::new(row, left_col));
        self.right_walls[index] = wall;
    }

    pub fn toggle_vertical_wall(&mut self, row: usize, left_col: usize) {
        self.set_vertical_wall(row, left_col, self.connected_right(row, left_col));
    }

    /// Places or removes the wall between `(top_row, col)` and the cell below.
    pub fn set_horizontal_wall(&mut self, top_row: usize, col: usize, wall: bool) {
        assert!(top_row + 1 < self.rows, "no cell below row {top_row}");
        let index = self.index(Cell::new(top_row, col));
        self.down_walls[index] = wall;
    }

    pub fn toggle_horizontal_wall(&mut self, top_row: usize, col: usize) {
        self.set_horizontal_wall(top_row, col, self.connected_down(top_row, col));
    }

    /// Whether `(row, left_col)` and its right neighbour share a corridor.
    pub fn connected_right(&self, row: usize, left_col: usize) -> bool {
        left_col + 1 < self.cols && !self.right_walls[self.index(Cell::new(row, left_col))]
    }

    /// Whether `(top_row, col)` and the cell below share a corridor.
    pub fn connected_down(&self, top_row: usize, col: usize) -> bool {
        top_row + 1 < self.rows && !self.down_walls[self.index(Cell::new(top_row, col))]
    }

    /// The next cell along `axis` in the same corridor.
    fn next(&self, cell: Cell, axis: Axis) -> Option<Cell> {
        match axis {
            Axis::Horizontal => self
                .connected_right(cell.row, cell.col)
                .then(|| Cell::new(cell.row, cell.col + 1)),
            Axis::Vertical => self
                .connected_down(cell.row, cell.col)
                .then(|| Cell::new(cell.row + 1, cell.col)),
        }
    }

    /// The previous cell along `axis` in the same corridor.
    fn previous(&self, cell: Cell, axis: Axis) -> Option<Cell> {
        match axis {
            Axis::Horizontal => (cell.col > 0 && self.connected_right(cell.row, cell.col - 1))
                .then(|| Cell::new(cell.row, cell.col - 1)),
            Axis::Vertical => (cell.row > 0 && self.connected_down(cell.row - 1, cell.col))
                .then(|| Cell::new(cell.row - 1, cell.col)),
        }
    }

    /// The corridor through `cell` along `axis`, dead cells included.
    pub fn corridor(&self, cell: Cell, axis: Axis) -> Vec<Cell> {
        assert!(self.contains(cell), "{cell:?} is outside the maze");
        let mut first = cell;
        while let Some(previous) = self.previous(first, axis) {
            first = previous;
        }
        std::iter::successors(Some(first), |&cell| self.next(cell, axis)).collect()
    }

    /// Every corridor of the maze along both axes, dead cells included.
    pub fn corridors(&self) -> impl Iterator<Item = (Axis, Vec<Cell>)> + '_ {
        [Axis::Horizontal, Axis::Vertical]
            .into_iter()
            .flat_map(move |axis| {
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
        maze.set_vertical_wall(1, 0, true);
        maze.set_horizontal_wall(0, 2, true);

        let grown = maze.resized(3, 4);
        assert_eq!((grown.rows(), grown.cols()), (3, 4));
        assert!(!grown.is_alive(Cell::new(1, 2)));
        assert!(grown.is_alive(Cell::new(2, 3)));
        assert!(!grown.connected_right(1, 0));
        assert!(!grown.connected_down(0, 2));
        assert!(grown.connected_right(2, 2));

        let shrunk = grown.resized(2, 2);
        assert_eq!((shrunk.rows(), shrunk.cols()), (2, 2));
        assert!(!shrunk.connected_right(1, 0));
        assert!(shrunk.connected_down(0, 1));

        // Walls on the new border are dropped, not resurrected by growing.
        let mut walled = Maze::open(1, 3);
        walled.set_vertical_wall(0, 1, true);
        assert_eq!(walled.resized(1, 2).resized(1, 3), Maze::open(1, 3));
    }

    #[test]
    fn walls_split_corridors() {
        let mut maze = Maze::open(3, 4);
        maze.set_vertical_wall(1, 1, true);
        maze.set_horizontal_wall(0, 2, true);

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
}
