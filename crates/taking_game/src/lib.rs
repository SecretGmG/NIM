//! Taking games on hypergraphs.
//!
//! A taking game is played on a set of nodes covered by *lines* (the
//! hyperedges of a hypergraph). A move removes any nonempty set of nodes that
//! lie together on one line; the player who takes the last node wins. Nim
//! heaps, Kayles-like rows, rectangular grids ("Nim21"), mazes and arbitrary
//! drawings are all taking games.
//!
//! * [`Position`] is a labelled position, as a user interface sees it.
//! * [`Part`] is a connected component of a position in normal form. In
//!   general it is canonical, with twin nodes (nodes on exactly the same
//!   lines) stored as counted classes; parts whose lines fall into rows and
//!   columns, as in rectangles and mazes, are bit matrices instead, which are
//!   much faster to play on. It implements [`impartial::Component`], so an
//!   [`impartial::Evaluator`] computes nimbers of positions through
//!   [`Position::parts`], or of games given directly by twin classes through
//!   [`weighted_parts`].
//! * [`analysis`] ranks the moves of a position for bots and hints.
//! * [`Builder`] constructs well-known families of games.
//! * [`explain`] reruns the labelling and the symmetry search step by step,
//!   for texts that teach them.

pub mod analysis;
mod builder;
mod canon;
pub mod explain;
mod grid;
mod label;
mod part;
mod position;
mod symmetry;

pub use builder::Builder;
pub use part::{Fingerprint, Part};
pub use position::Position;

/// A set of nodes, one bit per node. Positions have at most 128 nodes.
pub type Nodes = u128;

/// The largest number of nodes a position can have.
pub const MAX_NODES: usize = Nodes::BITS as usize;

/// A set of lines of a part, one bit per line.
pub type Lines = u128;

/// The largest number of lines a connected part can have.
pub const MAX_LINES: usize = Lines::BITS as usize;

/// The evaluator for taking games.
pub type Evaluator = impartial::Evaluator<Part>;

/// Iterates over the indices of the set bits of `nodes`, lowest first.
pub fn nodes_iter(mut nodes: Nodes) -> impl Iterator<Item = usize> + Clone {
    std::iter::from_fn(move || {
        (nodes != 0).then(|| {
            let node = nodes.trailing_zeros() as usize;
            nodes &= nodes - 1;
            node
        })
    })
}

/// The set of the given node indices.
pub fn nodes_from(indices: impl IntoIterator<Item = usize>) -> Nodes {
    indices.into_iter().fold(0, |nodes, i| {
        assert!(i < MAX_NODES, "node {i} exceeds the {MAX_NODES} node limit");
        nodes | 1 << i
    })
}

/// The canonical parts of a game given by classes of twin nodes: the lines
/// through each class (over lines `0..128`) and its number of nodes. Unlike
/// a [`Position`], this allows any number of nodes, so long heaps, stars and
/// sums with large heaps cost no more than small ones.
///
/// Classes on no line are ignored, lines contained in other lines are
/// dropped and classes on the same lines are merged. At most 128 distinct
/// classes are supported.
pub fn weighted_parts(classes: impl IntoIterator<Item = (Lines, u32)>) -> Vec<Part> {
    let classes: Vec<canon::Class> = classes
        .into_iter()
        .map(|(lines, count)| canon::Class { lines, count })
        .collect();
    canon::weighted_parts(&classes)
}

/// The lines `0..m`.
pub(crate) fn first_lines(m: usize) -> Lines {
    if m >= MAX_LINES {
        Lines::MAX
    } else {
        (1 << m) - 1
    }
}
