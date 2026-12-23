//! The control flow graph of a function, and the reduced graph that loops are found with.

mod abstract_graph;
mod basic_block;

pub use abstract_graph::{AbstractGraph, NodeRef};
pub use basic_block::BasicBlock;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum LoopType {
    #[default]
    None,
    Pretested,
    Posttested,
    Endless,
}
