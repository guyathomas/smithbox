//! What the battle scripts of the games' AI do, without the games: `LuaBattleGoal` finds a goal's acts and their weights in a
//! script, `LuaSituation` runs its functions for a situation (which act is likely, what it does, how it answers an
//! interrupt), and `LuaSimulation` lets it fight.
//!
//! The viewer isn't here. What a script asks of the scene and of the character comes in through `LuaScene` and
//! `LuaNpcState`, and what the simulation wants to be played goes out as `LuaSimAction`.

mod battle_goal;
mod code;
mod interrupts;
mod machine;
mod message;
mod npc;
mod numbers;
mod plan;
mod simulation;
mod situation;
mod value;
mod world;

pub use battle_goal::*;
pub use code::LuaSpan;
pub use interrupts::{LuaFiredBy, LuaInterruptFiring, LuaInterrupts};
pub use message::LuaSimMessage;
pub(crate) use npc::{all_users, NPC_THINK_PARAM};
pub use npc::{read_field, users_of, LuaModelSource, LuaNpc, LuaNpcRows};
pub use numbers::{format_input, format_number};
pub use plan::{LuaActStep, LuaInterruptResult, LuaStepKind};
pub use simulation::{LuaPick, LuaRandom, LuaSimAction, LuaSimulation};
pub use situation::{
    looks_like_constant, LuaInputKind, LuaInputLabel, LuaLibrary, LuaNote, LuaSituation, LuaSituationInput,
    LuaSituationResult,
};
pub use world::{LuaAnswer, LuaNpcState, LuaScene, LuaWorld};
