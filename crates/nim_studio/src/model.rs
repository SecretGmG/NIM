//! Boards and games as plain data, independent of Bevy's ECS.
//!
//! A [`Board`] is what the editor draws: positioned nodes and lines (sets of
//! nodes). A [`Game`] is a sequence of moves played on a board. Both convert
//! to a [`taking_game::Position`] for the solver through [`Indexed`], which
//! maps the live nodes to compact bit indices.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::fmt;
use std::sync::atomic::{AtomicU64, Ordering};

use bevy::math::Vec2;
use serde::{Deserialize, Serialize};
use taking_game::{MAX_NODES, Nodes, Position, nodes_iter};

/// A process-wide unique revision number. A value carries the revision of its
/// last mutation, so equal revisions mean equal contents, even after undo
/// restores an older snapshot.
fn fresh_revision() -> u64 {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

/// A stable node identifier; survives deleting other nodes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct NodeId(pub u32);

#[derive(Clone, Debug, PartialEq)]
pub struct Node {
    pub id: NodeId,
    pub pos: Vec2,
}

/// A line: a sorted set of at least two distinct nodes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Line {
    nodes: Vec<NodeId>,
}

impl Line {
    pub fn nodes(&self) -> &[NodeId] {
        &self.nodes
    }

    pub fn contains(&self, id: NodeId) -> bool {
        self.nodes.binary_search(&id).is_ok()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LineError {
    TooFewNodes,
    UnknownNode,
    Duplicate,
}

impl fmt::Display for LineError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            LineError::TooFewNodes => "a line needs at least two nodes",
            LineError::UnknownNode => "the line refers to a deleted node",
            LineError::Duplicate => "this line already exists",
        })
    }
}

/// Positioned nodes and the lines through them.
#[derive(Clone, Debug, Default)]
pub struct Board {
    nodes: Vec<Node>,
    lines: Vec<Line>,
    next_id: u32,
    /// Changes whenever nodes or lines are added or removed (not moved).
    topology: u64,
}

impl PartialEq for Board {
    fn eq(&self, other: &Self) -> bool {
        self.nodes == other.nodes && self.lines == other.lines
    }
}

impl Board {
    /// Identifies the board's nodes and lines: boards with the same topology
    /// revision have the same game, wherever their nodes are drawn.
    pub fn topology(&self) -> u64 {
        self.topology
    }

    fn touch(&mut self) {
        self.topology = fresh_revision();
    }

    pub fn nodes(&self) -> &[Node] {
        &self.nodes
    }

    pub fn lines(&self) -> &[Line] {
        &self.lines
    }

    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }

    pub fn node(&self, id: NodeId) -> Option<&Node> {
        self.nodes.iter().find(|node| node.id == id)
    }

    pub fn pos(&self, id: NodeId) -> Option<Vec2> {
        self.node(id).map(|node| node.pos)
    }

    pub fn add_node(&mut self, pos: Vec2) -> NodeId {
        let id = NodeId(self.next_id);
        self.next_id += 1;
        self.nodes.push(Node { id, pos });
        self.touch();
        id
    }

    pub fn move_node(&mut self, id: NodeId, pos: Vec2) {
        if let Some(node) = self.nodes.iter_mut().find(|node| node.id == id) {
            node.pos = pos;
        }
    }

    /// Adds a line through `nodes`, returning its index.
    pub fn add_line(
        &mut self,
        nodes: impl IntoIterator<Item = NodeId>,
    ) -> Result<usize, LineError> {
        let nodes: Vec<NodeId> = nodes
            .into_iter()
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        if nodes.len() < 2 {
            return Err(LineError::TooFewNodes);
        }
        if nodes.iter().any(|&id| self.node(id).is_none()) {
            return Err(LineError::UnknownNode);
        }
        if self.lines.iter().any(|line| line.nodes == nodes) {
            return Err(LineError::Duplicate);
        }
        self.lines.push(Line { nodes });
        self.touch();
        Ok(self.lines.len() - 1)
    }

    pub fn remove_line(&mut self, index: usize) {
        if index < self.lines.len() {
            self.lines.remove(index);
            self.touch();
        }
    }

    /// Removes nodes and shrinks the lines through them. Lines left with
    /// fewer than two nodes, or equal to an earlier line, disappear.
    pub fn remove_nodes(&mut self, ids: &[NodeId]) {
        let ids: HashSet<NodeId> = ids.iter().copied().collect();
        self.nodes.retain(|node| !ids.contains(&node.id));
        let mut kept: Vec<Line> = Vec::with_capacity(self.lines.len());
        for mut line in std::mem::take(&mut self.lines) {
            line.nodes.retain(|id| !ids.contains(id));
            if line.nodes.len() >= 2 && !kept.contains(&line) {
                kept.push(line);
            }
        }
        self.lines = kept;
        self.touch();
    }

    /// The node accepted by `live` whose disc of `radius` contains `pos`,
    /// preferring the closest.
    pub fn node_at(&self, pos: Vec2, radius: f32, live: impl Fn(NodeId) -> bool) -> Option<NodeId> {
        self.nodes
            .iter()
            .filter(|node| live(node.id))
            .map(|node| (node.pos.distance_squared(pos), node.id))
            .filter(|&(d2, _)| d2 <= radius * radius)
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, id)| id)
    }

    /// The line drawn closest to `pos`, within `tolerance`. Only `live`
    /// nodes count (as in play, where taken nodes vanish). With `interior`,
    /// the inside of a two-dimensional line counts as on it; otherwise only
    /// its outline does, leaving room to add nodes inside.
    pub fn line_at(
        &self,
        pos: Vec2,
        tolerance: f32,
        live: impl Fn(NodeId) -> bool,
        interior: bool,
    ) -> Option<usize> {
        self.lines
            .iter()
            .enumerate()
            .filter_map(|(i, line)| {
                let points: Vec<Vec2> = self.line_points(line, &live);
                let shape = LineShape::of(&points)?;
                let d = if interior {
                    shape.distance(pos)
                } else {
                    shape.outline_distance(pos)
                };
                (d <= tolerance).then_some((d, i))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, i)| i)
    }

    /// The positions of the line's nodes accepted by `live`.
    pub fn line_points(&self, line: &Line, live: impl Fn(NodeId) -> bool) -> Vec<Vec2> {
        line.nodes
            .iter()
            .filter(|&&id| live(id))
            .filter_map(|&id| self.pos(id))
            .collect()
    }

    /// The bounding box of all nodes.
    pub fn bounds(&self) -> Option<(Vec2, Vec2)> {
        let first = self.nodes.first()?.pos;
        Some(self.nodes.iter().fold((first, first), |(min, max), node| {
            (min.min(node.pos), max.max(node.pos))
        }))
    }

    /// The nodes accepted by `live` inside the rectangle spanned by `a` and `b`.
    pub fn nodes_in_rect(&self, a: Vec2, b: Vec2, live: impl Fn(NodeId) -> bool) -> Vec<NodeId> {
        let (min, max) = (a.min(b), a.max(b));
        self.nodes
            .iter()
            .filter(|node| live(node.id) && node.pos.cmpge(min).all() && node.pos.cmple(max).all())
            .map(|node| node.id)
            .collect()
    }

    /// All lines containing the whole selection, including overlapping lines.
    pub fn lines_covering(&self, nodes: &[NodeId]) -> impl Iterator<Item = &Line> {
        self.lines
            .iter()
            .filter(move |line| nodes.iter().all(|&id| line.contains(id)))
    }

    /// Whether taking `take` is a legal move when only `live` nodes remain:
    /// a nonempty set of live nodes that lie together on one line. A node on
    /// no line forms a line on its own.
    pub fn check_move(
        &self,
        take: &[NodeId],
        live: impl Fn(NodeId) -> bool,
    ) -> Result<(), MoveError> {
        let Some(&first) = take.first() else {
            return Err(MoveError::Empty);
        };
        if take.iter().any(|&id| self.node(id).is_none() || !live(id)) {
            return Err(MoveError::NotLive);
        }
        if take.iter().all(|&id| id == first) || self.lines_covering(take).next().is_some() {
            Ok(())
        } else {
            Err(MoveError::NotOnOneLine)
        }
    }

    /// The game position on the live nodes, for the solver.
    pub fn indexed(&self, live: impl Fn(NodeId) -> bool) -> Result<Indexed, TooManyNodes> {
        let ids: Vec<NodeId> = self
            .nodes
            .iter()
            .map(|node| node.id)
            .filter(|&id| live(id))
            .collect();
        if ids.len() > MAX_NODES {
            return Err(TooManyNodes(ids.len()));
        }
        let indexed = Indexed {
            ids,
            position: Position::default(),
        };
        let mut covered: Nodes = 0;
        let mut lines: Vec<Nodes> = self
            .lines
            .iter()
            .map(|line| indexed.nodes_of(line.nodes.iter().copied()))
            .filter(|&line| line != 0)
            .inspect(|&line| covered |= line)
            .collect();
        // A node on no line can still be taken on its own.
        let all = indexed.nodes_of(indexed.ids.iter().copied());
        lines.extend(nodes_iter(all & !covered).map(|i| 1 << i));
        Ok(Indexed {
            position: Position::new(lines),
            ..indexed
        })
    }

    pub fn to_file(&self) -> BoardFile {
        let index = |id: NodeId| {
            self.nodes
                .iter()
                .position(|node| node.id == id)
                .expect("line node exists")
        };
        BoardFile {
            nodes: self
                .nodes
                .iter()
                .map(|node| [node.pos.x, node.pos.y])
                .collect(),
            lines: self
                .lines
                .iter()
                .map(|line| line.nodes.iter().map(|&id| index(id)).collect())
                .collect(),
        }
    }

    /// A board from a file; invalid or duplicate lines are skipped.
    pub fn from_file(file: &BoardFile) -> Self {
        let mut board = Board::default();
        let ids: Vec<NodeId> = file
            .nodes
            .iter()
            .map(|&[x, y]| board.add_node(Vec2::new(x, y)))
            .collect();
        for line in &file.lines {
            let nodes = line.iter().filter_map(|&i| ids.get(i).copied());
            let _ = board.add_line(nodes);
        }
        board
    }
}

/// The on-disk format of a board: node coordinates and lines as node indices.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct BoardFile {
    pub nodes: Vec<[f32; 2]>,
    pub lines: Vec<Vec<usize>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TooManyNodes(pub usize);

impl fmt::Display for TooManyNodes {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{} nodes are in play; the solver handles at most {MAX_NODES}",
            self.0
        )
    }
}

/// A position over compact indices `0..n` of a board's live nodes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Indexed {
    /// The node with bit index `i` is `ids[i]`.
    pub ids: Vec<NodeId>,
    pub position: Position,
}

impl Indexed {
    pub fn index_of(&self, id: NodeId) -> Option<usize> {
        self.ids.iter().position(|&other| other == id)
    }

    /// The bit set of the given nodes; nodes not in play are ignored.
    pub fn nodes_of(&self, ids: impl IntoIterator<Item = NodeId>) -> Nodes {
        ids.into_iter()
            .filter_map(|id| self.index_of(id))
            .fold(0, |nodes, i| nodes | 1 << i)
    }

    pub fn ids_of(&self, nodes: Nodes) -> Vec<NodeId> {
        nodes_iter(nodes)
            .filter_map(|i| self.ids.get(i).copied())
            .collect()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MoveError {
    Empty,
    NotLive,
    NotOnOneLine,
}

impl fmt::Display for MoveError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            MoveError::Empty => "select at least one node",
            MoveError::NotLive => "some selected nodes are already taken",
            MoveError::NotOnOneLine => "the selected nodes do not lie on one common line",
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Player {
    First,
    Second,
}

impl Player {
    pub fn other(self) -> Self {
        match self {
            Player::First => Player::Second,
            Player::Second => Player::First,
        }
    }
}

/// The moves played on a board, with redo.
#[derive(Clone, Debug, Default)]
pub struct Game {
    history: Vec<Vec<NodeId>>,
    undone: Vec<Vec<NodeId>>,
    taken: HashSet<NodeId>,
    /// Changes whenever the taken nodes change.
    revision: u64,
}

impl PartialEq for Game {
    fn eq(&self, other: &Self) -> bool {
        self.history == other.history && self.undone == other.undone
    }
}

impl Eq for Game {}

impl Game {
    /// Identifies the set of taken nodes, like [`Board::topology`].
    pub fn revision(&self) -> u64 {
        self.revision
    }

    pub fn is_taken(&self, id: NodeId) -> bool {
        self.taken.contains(&id)
    }

    pub fn history(&self) -> &[Vec<NodeId>] {
        &self.history
    }

    pub fn to_move(&self) -> Player {
        if self.history.len().is_multiple_of(2) {
            Player::First
        } else {
            Player::Second
        }
    }

    /// The winner once every node of `board` is taken (normal play: whoever
    /// took the last node).
    pub fn winner(&self, board: &Board) -> Option<Player> {
        let over =
            !self.history.is_empty() && board.nodes().iter().all(|node| self.is_taken(node.id));
        over.then(|| self.to_move().other())
    }

    /// Plays `take` if it is legal; clears the redo stack.
    pub fn play(&mut self, board: &Board, take: &[NodeId]) -> Result<(), MoveError> {
        board.check_move(take, |id| !self.is_taken(id))?;
        let take: Vec<NodeId> = take
            .iter()
            .copied()
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        self.taken.extend(&take);
        self.history.push(take);
        self.undone.clear();
        self.revision = fresh_revision();
        Ok(())
    }

    pub fn can_undo(&self) -> bool {
        !self.history.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.undone.is_empty()
    }

    pub fn undo(&mut self) -> bool {
        let Some(take) = self.history.pop() else {
            return false;
        };
        for id in &take {
            self.taken.remove(id);
        }
        self.undone.push(take);
        self.revision = fresh_revision();
        true
    }

    pub fn redo(&mut self) -> bool {
        let Some(take) = self.undone.pop() else {
            return false;
        };
        self.taken.extend(&take);
        self.history.push(take);
        self.revision = fresh_revision();
        true
    }
}

/// The classes of interchangeable nodes of `position`: nodes on exactly the
/// same lines ("twins").
///
/// The solver reports one move per class of equivalent moves, since taking
/// some number of twins is the same move whichever ones are taken.
pub fn twin_classes(position: &Position) -> Vec<Nodes> {
    let mut classes: HashMap<Vec<usize>, Nodes> = HashMap::new();
    for node in nodes_iter(position.nodes()) {
        let lines = position
            .lines()
            .iter()
            .enumerate()
            .filter(|(_, line)| *line >> node & 1 == 1)
            .map(|(i, _)| i)
            .collect();
        *classes.entry(lines).or_default() |= 1 << node;
    }
    classes.into_values().collect()
}

/// The move equivalent to `take` that shares the most nodes with `prefer`,
/// found by swapping twins (see [`twin_classes`]).
pub fn align_move(classes: &[Nodes], take: Nodes, prefer: Nodes) -> Nodes {
    let mut aligned: Nodes = 0;
    for &class in classes {
        let mut count = (take & class).count_ones();
        // Preferred nodes first, then the move's own, then the rest.
        for pool in [
            class & prefer,
            class & take & !prefer,
            class & !take & !prefer,
        ] {
            for node in nodes_iter(pool).take(count as usize) {
                aligned |= 1 << node;
                count -= 1;
            }
        }
    }
    aligned
}

/// How a line is drawn through its node positions.
#[derive(Clone, Debug, PartialEq)]
pub enum LineShape {
    /// Nodes roughly in a row: a path through them in order.
    Path(Vec<Vec2>),
    /// Nodes spread out in two dimensions: their convex hull, anticlockwise.
    Hull(Vec<Vec2>),
}

impl LineShape {
    /// The shape through `points`; `None` for fewer than two points.
    pub fn of(points: &[Vec2]) -> Option<Self> {
        if points.len() < 2 {
            return None;
        }
        let order = order_along_principal_axis(points);
        let path: Vec<Vec2> = order.iter().map(|&i| points[i]).collect();
        if points.len() == 2 || is_roughly_straight(&path) {
            return Some(LineShape::Path(path));
        }
        Some(LineShape::Hull(convex_hull(points)))
    }

    /// The segments drawn for this shape (a hull's outline is closed).
    pub fn segments(&self) -> Vec<(Vec2, Vec2)> {
        match self {
            LineShape::Path(path) => path.windows(2).map(|w| (w[0], w[1])).collect(),
            LineShape::Hull(hull) => (0..hull.len())
                .map(|i| (hull[i], hull[(i + 1) % hull.len()]))
                .collect(),
        }
    }

    /// The distance from `pos` to the drawn shape (zero inside a hull).
    pub fn distance(&self, pos: Vec2) -> f32 {
        if let LineShape::Hull(hull) = self
            && hull.len() >= 3
            && (0..hull.len())
                .all(|i| cross(hull[(i + 1) % hull.len()] - hull[i], pos - hull[i]) >= 0.0)
        {
            return 0.0;
        }
        self.outline_distance(pos)
    }

    /// The distance from `pos` to the drawn path or outline.
    pub fn outline_distance(&self, pos: Vec2) -> f32 {
        self.segments()
            .into_iter()
            .map(|(a, b)| segment_distance(pos, a, b))
            .fold(f32::INFINITY, f32::min)
    }
}

/// The order of `points` by their projection onto the direction of greatest
/// spread, so that a path through them in this order follows the line.
pub fn order_along_principal_axis(points: &[Vec2]) -> Vec<usize> {
    let axis = principal_axis(points);
    let mut order: Vec<usize> = (0..points.len()).collect();
    let key = |i: usize| (points[i].dot(axis), points[i].perp_dot(axis));
    order.sort_by(|&a, &b| {
        let (ka, kb) = (key(a), key(b));
        ka.0.total_cmp(&kb.0)
            .then(ka.1.total_cmp(&kb.1))
            .then(a.cmp(&b))
    });
    order
}

/// The unit direction of greatest spread of `points` (x for degenerate input).
fn principal_axis(points: &[Vec2]) -> Vec2 {
    let n = points.len().max(1) as f32;
    let mean = points.iter().copied().sum::<Vec2>() / n;
    let (mut xx, mut xy, mut yy) = (0.0, 0.0, 0.0);
    for p in points {
        let d = *p - mean;
        xx += d.x * d.x;
        xy += d.x * d.y;
        yy += d.y * d.y;
    }
    if xx + yy <= f32::EPSILON {
        return Vec2::X;
    }
    let angle = 0.5 * (2.0 * xy).atan2(xx - yy);
    let axis = Vec2::from_angle(angle);
    // Prefer left-to-right, then bottom-to-top, for a stable orientation.
    if axis.x < -1e-6 || (axis.x.abs() <= 1e-6 && axis.y < 0.0) {
        -axis
    } else {
        axis
    }
}

/// Whether a path deviates little from the straight segment between its ends.
fn is_roughly_straight(path: &[Vec2]) -> bool {
    let (a, b) = (path[0], path[path.len() - 1]);
    let length = a.distance(b);
    path.iter()
        .all(|&p| segment_distance(p, a, b) <= 0.15 * length + 1.0)
}

fn cross(a: Vec2, b: Vec2) -> f32 {
    a.perp_dot(b)
}

pub(crate) fn segment_distance(p: Vec2, a: Vec2, b: Vec2) -> f32 {
    let ab = b - a;
    let t = if ab.length_squared() > 0.0 {
        ((p - a).dot(ab) / ab.length_squared()).clamp(0.0, 1.0)
    } else {
        0.0
    };
    p.distance(a + t * ab)
}

/// The convex hull of `points` in anticlockwise order (Andrew's monotone chain).
pub fn convex_hull(points: &[Vec2]) -> Vec<Vec2> {
    let mut sorted = points.to_vec();
    sorted.sort_by(|a, b| a.x.total_cmp(&b.x).then(a.y.total_cmp(&b.y)));
    sorted.dedup();
    if sorted.len() < 3 {
        return sorted;
    }
    let mut hull: Vec<Vec2> = Vec::with_capacity(2 * sorted.len());
    for pass in [sorted.clone(), sorted.into_iter().rev().collect()] {
        let start = hull.len();
        for p in pass {
            while hull.len() >= start + 2
                && cross(
                    hull[hull.len() - 1] - hull[hull.len() - 2],
                    p - hull[hull.len() - 2],
                ) <= 0.0
            {
                hull.pop();
            }
            hull.push(p);
        }
        hull.pop();
    }
    hull
}

#[cfg(test)]
mod tests {
    use super::*;
    use taking_game::nodes_from;

    fn row(board: &mut Board, n: usize) -> Vec<NodeId> {
        (0..n)
            .map(|i| board.add_node(Vec2::new(i as f32, 0.0)))
            .collect()
    }

    #[test]
    fn lines_are_deduplicated_and_validated() {
        let mut board = Board::default();
        let ids = row(&mut board, 3);
        assert_eq!(board.add_line([ids[0]]), Err(LineError::TooFewNodes));
        assert_eq!(
            board.add_line([ids[0], ids[0]]),
            Err(LineError::TooFewNodes)
        );
        assert_eq!(board.add_line([ids[1], ids[0]]), Ok(0));
        assert_eq!(board.add_line([ids[0], ids[1]]), Err(LineError::Duplicate));
        assert_eq!(
            board.add_line([ids[0], NodeId(99)]),
            Err(LineError::UnknownNode)
        );
    }

    #[test]
    fn removing_nodes_shrinks_lines() {
        let mut board = Board::default();
        let ids = row(&mut board, 4);
        board.add_line([ids[0], ids[1], ids[2]]).unwrap();
        board.add_line([ids[0], ids[1], ids[3]]).unwrap();
        board.add_line([ids[2], ids[3]]).unwrap();
        board.remove_nodes(&[ids[2]]);
        // {0,1,2} and {0,1,3} become {0,1} and {0,1,3}; {2,3} dies.
        assert_eq!(board.lines().len(), 2);
        board.remove_nodes(&[ids[3]]);
        // Both become {0,1}: the duplicate disappears.
        assert_eq!(board.lines().len(), 1);
        assert_eq!(board.lines()[0].nodes(), &[ids[0], ids[1]]);
    }

    #[test]
    fn conversion_adds_singleton_lines_and_compacts_indices() {
        let mut board = Board::default();
        let ids = row(&mut board, 5);
        board.add_line([ids[0], ids[1]]).unwrap();
        board.add_line([ids[3], ids[4]]).unwrap();
        // Node 2 is on no line.
        let all = board.indexed(|_| true).unwrap();
        assert_eq!(
            all.position,
            Position::from_lines([vec![0, 1], vec![2], vec![3, 4]])
        );
        assert_eq!(all.position.nodes().count_ones(), 5);

        // Without node 0, the live nodes are re-indexed 0..4.
        let indexed = board.indexed(|id| id != ids[0]).unwrap();
        assert_eq!(indexed.ids, &ids[1..]);
        assert_eq!(
            indexed.position,
            Position::from_lines([vec![0], vec![1], vec![2, 3]])
        );
        assert_eq!(indexed.nodes_of([ids[3], ids[4]]), 0b1100);
        assert_eq!(indexed.ids_of(0b1100), vec![ids[3], ids[4]]);
    }

    #[test]
    fn conversion_refuses_huge_boards() {
        let mut board = Board::default();
        row(&mut board, MAX_NODES + 1);
        assert_eq!(board.indexed(|_| true), Err(TooManyNodes(MAX_NODES + 1)));
        assert!(board.indexed(|id| id != NodeId(0)).is_ok());
    }

    #[test]
    fn move_legality_matches_the_engine() {
        let mut board = Board::default();
        let ids = row(&mut board, 5);
        board.add_line([ids[0], ids[1], ids[2]]).unwrap();
        board.add_line([ids[2], ids[3]]).unwrap();
        let mut game = Game::default();
        game.play(&board, &[ids[1]]).unwrap();
        let live = |id: NodeId| !game.is_taken(id);
        let indexed = board.indexed(live).unwrap();
        // Every subset of the live nodes is judged alike by both.
        for mask in 0u32..1 << 5 {
            let take: Vec<NodeId> = (0..5)
                .filter(|i| mask >> i & 1 == 1)
                .map(|i| ids[i])
                .collect();
            let ours = board.check_move(&take, live).is_ok();
            let all_live = take.iter().all(|&id| live(id));
            let engine = all_live
                && indexed
                    .position
                    .is_move(indexed.nodes_of(take.iter().copied()));
            assert_eq!(ours, engine, "move {take:?}");
        }
        assert_eq!(board.check_move(&[], live), Err(MoveError::Empty));
        assert_eq!(board.check_move(&[ids[1]], live), Err(MoveError::NotLive));
        assert_eq!(
            board.check_move(&[ids[0], ids[3]], live),
            Err(MoveError::NotOnOneLine)
        );
        assert_eq!(board.check_move(&[ids[4]], live), Ok(()));
        assert_eq!(board.check_move(&[ids[0], ids[2]], live), Ok(()));
    }

    #[test]
    fn undo_redo_and_winner() {
        let mut board = Board::default();
        let ids = row(&mut board, 3);
        board.add_line([ids[0], ids[1]]).unwrap();
        let mut game = Game::default();
        assert_eq!(
            game.play(&board, &[ids[0], ids[2]]),
            Err(MoveError::NotOnOneLine)
        );
        assert!(game.history().is_empty());

        game.play(&board, &[ids[1], ids[0]]).unwrap();
        assert_eq!(game.to_move(), Player::Second);
        assert!(game.is_taken(ids[0]) && game.is_taken(ids[1]));
        assert_eq!(game.winner(&board), None);
        game.play(&board, &[ids[2]]).unwrap();
        assert_eq!(game.winner(&board), Some(Player::Second));

        assert!(game.undo());
        assert!(!game.is_taken(ids[2]));
        assert_eq!(game.winner(&board), None);
        assert!(game.undo());
        assert!(!game.undo());
        assert_eq!(
            game,
            Game {
                undone: game.undone.clone(),
                ..Game::default()
            }
        );
        assert!(game.redo());
        assert_eq!(game.history(), &[vec![ids[0], ids[1]]]);

        // A new move discards the redo stack.
        game.play(&board, &[ids[2]]).unwrap();
        assert!(!game.can_redo());
        assert_eq!(
            board.indexed(|id| !game.is_taken(id)).unwrap().position,
            Position::default()
        );
    }

    #[test]
    fn principal_axis_ordering() {
        // A diagonal line given in shuffled order.
        let points: Vec<Vec2> = [3.0, 0.0, 2.0, 1.0]
            .iter()
            .map(|&t| Vec2::new(t, 2.0 * t))
            .collect();
        assert_eq!(order_along_principal_axis(&points), vec![1, 3, 2, 0]);
        // A vertical line runs bottom to top.
        let points = [
            Vec2::new(5.0, 9.0),
            Vec2::new(5.0, -1.0),
            Vec2::new(5.0, 4.0),
        ];
        assert_eq!(order_along_principal_axis(&points), vec![1, 2, 0]);
        // A slightly wobbly row keeps its left-to-right order.
        let points = [
            Vec2::new(2.0, 0.1),
            Vec2::new(0.0, 0.0),
            Vec2::new(1.0, -0.1),
            Vec2::new(3.0, 0.0),
        ];
        assert_eq!(order_along_principal_axis(&points), vec![1, 2, 0, 3]);
        // Coincident points do not panic.
        assert_eq!(
            order_along_principal_axis(&[Vec2::ZERO, Vec2::ZERO]).len(),
            2
        );
    }

    #[test]
    fn line_shapes() {
        let row = [
            Vec2::new(2.0, 0.0),
            Vec2::new(0.0, 0.0),
            Vec2::new(1.0, 0.0),
        ];
        let path = vec![
            Vec2::new(0.0, 0.0),
            Vec2::new(1.0, 0.0),
            Vec2::new(2.0, 0.0),
        ];
        assert_eq!(LineShape::of(&row), Some(LineShape::Path(path)));
        assert_eq!(LineShape::of(&row[..1]), None);

        let square = [
            Vec2::new(0.0, 0.0),
            Vec2::new(10.0, 10.0),
            Vec2::new(5.0, 5.0),
            Vec2::new(10.0, 0.0),
            Vec2::new(0.0, 10.0),
        ];
        let shape = LineShape::of(&square).unwrap();
        let LineShape::Hull(hull) = &shape else {
            panic!("expected a hull")
        };
        assert_eq!(hull.len(), 4);
        assert_eq!(shape.distance(Vec2::new(5.0, 5.0)), 0.0);
        assert!((shape.distance(Vec2::new(15.0, 5.0)) - 5.0).abs() < 1e-4);
    }

    #[test]
    fn files_round_trip() {
        let mut board = Board::default();
        let ids = row(&mut board, 4);
        board.add_line([ids[0], ids[1], ids[2]]).unwrap();
        board.remove_nodes(&[ids[1]]);
        let file = board.to_file();
        assert_eq!(file.lines, vec![vec![0, 1]]);
        let json = serde_json::to_string(&file).unwrap();
        let loaded = Board::from_file(&serde_json::from_str(&json).unwrap());
        assert_eq!(loaded.to_file(), file);
        assert_eq!(
            loaded.indexed(|_| true).unwrap().position,
            Position::new([nodes_from([0, 1]), nodes_from([2])])
        );
    }
    #[test]
    fn revisions_identify_contents_across_undo() {
        let mut board = Board::default();
        let ids = row(&mut board, 2);
        let before = board.clone();
        board.move_node(ids[0], Vec2::new(5.0, 5.0));
        assert_eq!(board.topology(), before.topology(), "moving keeps the game");
        board.add_line(ids.clone()).unwrap();
        assert_ne!(board.topology(), before.topology());
        // Restoring a snapshot restores its revision; a new edit never
        // reuses an old one.
        let edited = board.topology();
        board = before.clone();
        board.add_node(Vec2::ZERO);
        assert!(![before.topology(), edited].contains(&board.topology()));

        let mut game = Game::default();
        let start = game.revision();
        game.play(&board, &[ids[0]]).unwrap();
        let played = game.revision();
        game.undo();
        assert!(![start, played].contains(&game.revision()));
        assert_eq!(
            game,
            Game {
                undone: vec![vec![ids[0]]],
                ..Game::default()
            }
        );
    }

    #[test]
    fn hits_respect_live_nodes_and_line_interiors() {
        let mut board = Board::default();
        let ids: Vec<NodeId> = [(0.0, 0.0), (100.0, 0.0), (50.0, 100.0), (2.0, 0.0)]
            .into_iter()
            .map(|(x, y)| board.add_node(Vec2::new(x, y)))
            .collect();
        board.add_line(ids[..3].iter().copied()).unwrap();
        // The closest live node wins, skipping taken ones.
        assert_eq!(
            board.node_at(Vec2::new(1.5, 0.0), 10.0, |_| true),
            Some(ids[3])
        );
        assert_eq!(
            board.node_at(Vec2::new(1.5, 0.0), 10.0, |id| id != ids[3]),
            Some(ids[0])
        );
        let inside = Vec2::new(50.0, 40.0);
        assert_eq!(board.line_at(inside, 3.0, |_| true, true), Some(0));
        assert_eq!(board.line_at(inside, 3.0, |_| true, false), None);
        assert_eq!(
            board.line_at(Vec2::new(50.0, 1.0), 3.0, |_| true, false),
            Some(0)
        );
        // Without its third node the line is a segment, with no inside.
        assert_eq!(board.line_at(inside, 3.0, |id| id != ids[2], true), None);
        assert_eq!(
            board.nodes_in_rect(Vec2::new(120.0, 10.0), Vec2::new(-1.0, -1.0), |_| true),
            vec![ids[0], ids[1], ids[3]]
        );
    }

    #[test]
    fn aligned_moves_are_equivalent_and_prefer_the_selection() {
        // A heap of three (nodes 0-2), and nodes 3 and 4 on a line with 2.
        let position = Position::from_lines([vec![0, 1, 2], vec![2, 3, 4]]);
        let mut classes = twin_classes(&position);
        classes.sort_unstable();
        assert_eq!(classes, vec![0b00011, 0b00100, 0b11000]);
        // Taking one twin of {0, 1}: whichever the player picked.
        assert_eq!(align_move(&classes, 0b00001, 0b00010), 0b00010);
        assert_eq!(align_move(&classes, 0b00001, 0), 0b00001);
        // Counts per class are kept, so the move stays equivalent.
        assert_eq!(align_move(&classes, 0b01100, 0b10000), 0b10100);
        assert_eq!(align_move(&classes, 0b00111, 0b11000), 0b00111);
    }
}
