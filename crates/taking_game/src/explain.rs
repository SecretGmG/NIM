//! The algorithms of this crate, one step at a time.
//!
//! The engine only ever needs the result of a labelling or a symmetry
//! search. A text that explains them needs the steps in between. These
//! functions rerun the same code and report what happened on the way, for
//! front ends that teach (the blog). Nothing here is used when solving.

pub mod labelling;
pub mod mirror;
