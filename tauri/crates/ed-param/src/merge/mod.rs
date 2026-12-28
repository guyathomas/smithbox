//! Three-way merge of param patches, saved regulations and projects.
mod commands;
pub use commands::register;
mod engine;
mod output;
pub mod regulation;

pub use engine::{Base, Candidate, Conflict, Kind, Plan, Resolution, Strategy, Summary};
