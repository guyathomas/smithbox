//! What other files say about the clips of a character: the events of their time acts, whether gravity is off while a clip lifts
//! the character, and whether its behaviors play a clip.

mod behaviors;
mod commands;
mod gravity;
mod time_acts;

pub use behaviors::behavior_clips;
pub use commands::*;
pub use gravity::{suggested_window, GravityCheck, GravityProblem, GravityResult, Rise};
pub use time_acts::{TimeActEvent, TimeActs};
