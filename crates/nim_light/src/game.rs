//! Players and turns, and the bridge from mazes to the taking-game engine.

use std::{
    fmt,
    sync::atomic::AtomicBool,
    time::{SystemTime, UNIX_EPOCH},
};

use impartial::Cancelled;
use taking_game::{Evaluator, MAX_NODES, Nodes, Position, analysis, nodes_iter};

use crate::board::{Axis, Cell, Maze, MoveError};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlayerKind {
    Human,
    SolverCpu,
}

#[derive(Clone, Debug)]
pub struct Player {
    pub name: String,
    pub kind: PlayerKind,
}

/// Live cells taken from the corridor through `anchor` along `axis`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Move {
    pub axis: Axis,
    pub anchor: Cell,
    pub cells: Vec<Cell>,
}

pub struct Game {
    pub maze: Maze,
    pub players: [Player; 2],
    pub turn: usize,
    pub winner: Option<usize>,
    pub last_move: Option<(usize, Move)>,
}

impl Game {
    pub fn human_vs_human_on(maze: Maze) -> Self {
        Self::new(
            maze,
            [
                ("Player 1", PlayerKind::Human),
                ("Player 2", PlayerKind::Human),
            ],
        )
    }

    pub fn human_vs_cpu_on(maze: Maze) -> Self {
        Self::new(
            maze,
            [("Human", PlayerKind::Human), ("CPU", PlayerKind::SolverCpu)],
        )
    }

    fn new(maze: Maze, players: [(&str, PlayerKind); 2]) -> Self {
        Self {
            maze,
            players: players.map(|(name, kind)| Player {
                name: name.into(),
                kind,
            }),
            turn: 0,
            winner: None,
            last_move: None,
        }
    }

    pub fn current_player(&self) -> &Player {
        &self.players[self.turn]
    }

    pub fn play(&mut self, movement: Move) -> Result<(), MoveError> {
        self.maze
            .apply_move(movement.axis, movement.anchor, &movement.cells)?;
        let player = self.turn;
        self.last_move = Some((player, movement));
        if self.maze.alive_count() == 0 {
            self.winner = Some(player);
        } else {
            self.turn = 1 - self.turn;
        }
        Ok(())
    }
}

/// A maze with more live cells than the engine supports.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TooManyCells(pub usize);

impl fmt::Display for TooManyCells {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "too many live cells for the solver ({} > {MAX_NODES})",
            self.0
        )
    }
}

/// A maze compiled into a taking-game [`Position`]: live cells are the nodes,
/// numbered row-major, and every corridor is a line through its live cells.
pub struct Compiled {
    pub position: Position,
    cells: Vec<Cell>,
    /// Each corridor's axis, first cell and live cells as nodes.
    corridors: Vec<(Axis, Cell, Nodes)>,
}

impl Compiled {
    pub fn new(maze: &Maze) -> Result<Self, TooManyCells> {
        let cells: Vec<Cell> = maze.live_cells().collect();
        if cells.len() > MAX_NODES {
            return Err(TooManyCells(cells.len()));
        }
        let corridors: Vec<_> = maze
            .corridors()
            .map(|(axis, corridor)| {
                let line = corridor
                    .iter()
                    .filter_map(|cell| cells.binary_search(cell).ok())
                    .fold(0, |line, node| line | 1 << node);
                (axis, corridor[0], line)
            })
            .filter(|&(_, _, line)| line != 0)
            .collect();
        let position = Position::new(corridors.iter().map(|&(_, _, line)| line));
        Ok(Self {
            position,
            cells,
            corridors,
        })
    }

    /// The maze move taking the nodes `take`, a move of [`Self::position`].
    pub fn to_move(&self, take: Nodes) -> Move {
        let &(axis, anchor, _) = self
            .corridors
            .iter()
            .find(|&&(_, _, line)| take & !line == 0)
            .expect("an engine move lies within one corridor");
        Move {
            axis,
            anchor,
            cells: nodes_iter(take).map(|node| self.cells[node]).collect(),
        }
    }

    /// The solver CPU's move: a winning move if there is one, otherwise the
    /// smallest move. `None` once the maze is empty.
    pub fn bot_move(
        &self,
        evaluator: &Evaluator,
        cancel: &AtomicBool,
    ) -> Result<Option<Move>, Cancelled> {
        Ok(analysis::bot_move(evaluator, &self.position, cancel)?.map(|take| self.to_move(take)))
    }
}

/// A tiny PRNG is enough for an intentionally non-strategic CPU.
pub struct Random {
    state: u64,
}

impl Random {
    pub fn seeded_from_clock() -> Self {
        let seed = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|duration| duration.as_nanos() as u64)
            .unwrap_or(0x9e37_79b9_7f4a_7c15);
        Self { state: seed.max(1) }
    }

    fn next(&mut self) -> u64 {
        let mut value = self.state;
        value ^= value << 13;
        value ^= value >> 7;
        value ^= value << 17;
        self.state = value;
        value
    }

    fn index(&mut self, upper: usize) -> usize {
        (self.next() as usize) % upper
    }

    fn coin_flip(&mut self) -> bool {
        self.next() & 1 == 1
    }
}

/// A random legal move, used when the maze is too large for the solver.
pub fn random_move(maze: &Maze, random: &mut Random) -> Option<Move> {
    let alive: Vec<Cell> = maze.live_cells().collect();
    if alive.is_empty() {
        return None;
    }
    let anchor = alive[random.index(alive.len())];
    let axis = if random.coin_flip() {
        Axis::Horizontal
    } else {
        Axis::Vertical
    };
    let candidates: Vec<Cell> = maze
        .corridor(anchor, axis)
        .into_iter()
        .filter(|&cell| maze.is_alive(cell))
        .collect();
    let mut cells: Vec<Cell> = candidates
        .iter()
        .copied()
        .filter(|_| random.coin_flip())
        .collect();
    if cells.is_empty() {
        cells.push(candidates[random.index(candidates.len())]);
    }
    Some(Move {
        axis,
        anchor,
        cells,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use taking_game::Builder;

    fn no_cancel() -> AtomicBool {
        AtomicBool::new(false)
    }

    fn nimber(evaluator: &Evaluator, maze: &Maze) -> usize {
        evaluator.nimber(&Compiled::new(maze).unwrap().position.parts())
    }

    #[test]
    fn open_grid_compiles_to_its_rows_and_columns() {
        let compiled = Compiled::new(&Maze::open(2, 3)).unwrap();
        let expected = Position::from_lines([
            vec![0, 1, 2],
            vec![3, 4, 5],
            vec![0, 3],
            vec![1, 4],
            vec![2, 5],
        ]);
        assert_eq!(compiled.position, expected);
        assert_eq!(
            compiled.position.parts(),
            Builder::rect(2, 3).build().parts()
        );
    }

    #[test]
    fn walls_split_lines_and_dead_cells_leave_them() {
        let mut maze = Maze::open(2, 3);
        maze.set_vertical_wall(0, 0, true);
        // The single cell (0, 0) lies on the column {0, 3}, so it adds no line.
        let expected = Position::from_lines([
            vec![1, 2],
            vec![3, 4, 5],
            vec![0, 3],
            vec![1, 4],
            vec![2, 5],
        ]);
        assert_eq!(Compiled::new(&maze).unwrap().position, expected);

        let mut maze = Maze::open(2, 3);
        maze.set_alive(Cell::new(1, 1), false);
        maze.set_horizontal_wall(0, 2, true);
        // Cells renumber to (0,0) (0,1) (0,2) (1,0) (1,2); the dead cell keeps
        // its row connected.
        let expected = Position::from_lines([vec![0, 1, 2], vec![3, 4], vec![0, 3]]);
        assert_eq!(Compiled::new(&maze).unwrap().position, expected);
    }

    #[test]
    fn large_mazes_are_refused() {
        assert!(Compiled::new(&Maze::open(8, 16)).is_ok());
        assert_eq!(
            Compiled::new(&Maze::open(12, 11)).err(),
            Some(TooManyCells(132))
        );
    }

    #[test]
    fn engine_moves_map_to_legal_maze_moves() {
        let maze = Maze::demo();
        let compiled = Compiled::new(&maze).unwrap();
        for take in compiled.position.moves() {
            let movement = compiled.to_move(take);
            assert_eq!(movement.cells.len(), take.count_ones() as usize);
            let mut after = maze.clone();
            after
                .apply_move(movement.axis, movement.anchor, &movement.cells)
                .unwrap();
        }
    }

    #[test]
    fn maze_moves_and_engine_moves_agree_on_nimbers() {
        let evaluator = Evaluator::with_threads(2);
        let mut maze = Maze::open(3, 3);
        maze.set_vertical_wall(1, 0, true);
        maze.set_horizontal_wall(0, 2, true);
        let compiled = Compiled::new(&maze).unwrap();
        for take in compiled.position.moves() {
            let movement = compiled.to_move(take);
            let mut after = maze.clone();
            after
                .apply_move(movement.axis, movement.anchor, &movement.cells)
                .unwrap();
            assert_eq!(
                nimber(&evaluator, &after),
                evaluator.nimber(&compiled.position.play(take).parts())
            );
        }
    }

    #[test]
    fn bot_takes_a_winning_move_when_there_is_one() {
        let evaluator = Evaluator::with_threads(2);
        let maze = Maze::open(3, 4);
        assert_eq!(nimber(&evaluator, &maze), 4);
        let movement = Compiled::new(&maze)
            .unwrap()
            .bot_move(&evaluator, &no_cancel())
            .unwrap()
            .unwrap();
        let mut after = maze.clone();
        after
            .apply_move(movement.axis, movement.anchor, &movement.cells)
            .unwrap();
        assert_eq!(nimber(&evaluator, &after), 0);
    }

    #[test]
    fn bot_in_a_lost_position_takes_a_single_cell() {
        let evaluator = Evaluator::with_threads(2);
        let maze = Maze::open(3, 3);
        assert_eq!(nimber(&evaluator, &maze), 0);
        let movement = Compiled::new(&maze)
            .unwrap()
            .bot_move(&evaluator, &no_cancel())
            .unwrap()
            .unwrap();
        assert_eq!(movement.cells.len(), 1);
        assert!(
            maze.clone()
                .apply_move(movement.axis, movement.anchor, &movement.cells)
                .is_ok()
        );
    }

    #[test]
    fn solver_cpu_wins_from_a_winning_position() {
        // The open 1 × 3 maze is a single heap: the CPU takes it all.
        let evaluator = Evaluator::with_threads(1);
        let mut game = Game::human_vs_cpu_on(Maze::open(1, 3));
        game.turn = 1;
        let movement = Compiled::new(&game.maze)
            .unwrap()
            .bot_move(&evaluator, &no_cancel())
            .unwrap()
            .unwrap();
        assert_eq!(movement.cells.len(), 3);
        game.play(movement).unwrap();
        assert_eq!(game.winner, Some(1));
    }

    #[test]
    fn solver_cpus_play_legal_moves_until_the_end() {
        let evaluator = Evaluator::with_threads(2);
        let mut maze = Maze::open(3, 4);
        maze.set_vertical_wall(1, 1, true);
        maze.set_horizontal_wall(0, 3, true);
        let mut game = Game::human_vs_cpu_on(maze);
        while game.winner.is_none() {
            let before = game.maze.alive_count();
            let movement = Compiled::new(&game.maze)
                .unwrap()
                .bot_move(&evaluator, &no_cancel())
                .unwrap()
                .unwrap();
            game.play(movement).unwrap();
            assert!(game.maze.alive_count() < before);
        }
        assert_eq!(game.maze.alive_count(), 0);
    }

    #[test]
    fn cancelled_bots_report_it() {
        let evaluator = Evaluator::with_threads(1);
        let compiled = Compiled::new(&Maze::open(4, 4)).unwrap();
        assert_eq!(
            compiled.bot_move(&evaluator, &AtomicBool::new(true)),
            Err(Cancelled)
        );
    }

    #[test]
    fn random_cpu_always_produces_a_legal_nonempty_move() {
        let mut maze = Maze::demo();
        let mut random = Random { state: 42 };
        while maze.alive_count() > 0 {
            let before = maze.alive_count();
            let movement = random_move(&maze, &mut random).unwrap();
            maze.apply_move(movement.axis, movement.anchor, &movement.cells)
                .unwrap();
            assert!(maze.alive_count() < before);
        }
        assert_eq!(random_move(&maze, &mut random), None);
    }
}
