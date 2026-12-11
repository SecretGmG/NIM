//! Taking games on hypergraphs.
//!
//! A taking game is played on a set of nodes covered by *lines* (the
//! hyperedges of a hypergraph). A move removes any nonempty set of nodes that
//! lie together on one line; the player who takes the last node wins. Nim
//! heaps, Kayles-like rows, rectangular grids ("Nim21"), mazes and arbitrary
//! drawings are all taking games.
//!
//! * [`Position`] is a labelled position, as a user interface sees it.
//! * [`Part`] is a canonical, connected component of a position. It
//!   implements [`impartial::Component`], so an [`impartial::Evaluator`]
//!   computes nimbers of positions through [`Position::parts`].
//! * [`analysis`] ranks the moves of a position for bots and hints.
//! * [`Builder`] constructs well-known families of games.

pub mod analysis;
mod builder;
mod canon;
mod part;
mod position;
mod symmetry;

pub use builder::Builder;
pub use part::Part;
pub use position::Position;

/// A set of nodes, one bit per node. Positions have at most 128 nodes.
pub type Nodes = u128;

/// The largest number of nodes a position can have.
pub const MAX_NODES: usize = Nodes::BITS as usize;

/// The evaluator for taking games.
pub type Evaluator = impartial::Evaluator<Part>;

/// Iterates over the indices of the set bits of `nodes`, lowest first.
pub fn nodes_iter(mut nodes: Nodes) -> impl Iterator<Item = usize> {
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

/// The nodes `0..n`.
pub(crate) fn first_nodes(n: usize) -> Nodes {
    if n >= MAX_NODES {
        Nodes::MAX
    } else {
        (1 << n) - 1
    }
}
