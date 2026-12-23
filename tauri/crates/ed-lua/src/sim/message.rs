//! The texts of the simulation. As in `sb_lua::lua_lang`, a message carries the key of its text in the localization files and
//! what the text's `{0}`, `{1}` … stand for, and its `Display` is the English text.

use std::fmt;

use sb_lua::lua_lang::LuaArgument;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LuaSimMessage {
    /// An input: whether an animation played within its cooldown
    Cooldown {
        animation: String,
        seconds: String,
    },
    /// An input: whether an act ran within its cooldown (AC6)
    CooldownAct {
        act: String,
        seconds: String,
    },
    /// A condition that counted as false because it couldn't be decided
    Undecided(String),
    LoopSkipped(&'static str),
    /// The script was not followed to its end. Not in the C#, which hangs or ends with a stack overflow.
    TooMuch,
    NoWeight,
    Interrupted,
    /// Where an animation offset comes from
    OffsetSpEffect {
        id: i32,
        slot: String,
    },
    OffsetField(&'static str),
}

impl LuaSimMessage {
    /// The key of the text in the localization files
    pub fn key(&self) -> &'static str {
        match self {
            Self::Cooldown { .. } => "LUA_Situation_Cooldown",
            Self::CooldownAct { .. } => "LUA_Situation_Cooldown_Act",
            Self::Undecided(_) => "LUA_Situation_Undecided",
            Self::LoopSkipped(_) => "LUA_Situation_Loop_Skipped",
            Self::TooMuch => "LUA_Situation_Too_Much",
            Self::NoWeight => "LUA_Simulation_No_Weight",
            Self::Interrupted => "LUA_Simulation_Interrupted",
            Self::OffsetSpEffect { .. } => "LUA_Npc_Offset_SpEffect",
            Self::OffsetField(_) => "LUA_Npc_Offset_Field",
        }
    }

    /// What the text's `{0}`, `{1}` … stand for, in order
    pub fn arguments(&self) -> Vec<LuaArgument> {
        let text = |text: &dyn fmt::Display| LuaArgument::Text(text.to_string());
        match self {
            Self::Cooldown { animation: what, seconds } | Self::CooldownAct { act: what, seconds } => {
                vec![text(what), text(seconds)]
            }
            Self::Undecided(condition) => vec![text(condition)],
            Self::LoopSkipped(word) | Self::OffsetField(word) => vec![text(word)],
            Self::OffsetSpEffect { id, slot } => vec![text(id), text(slot)],
            Self::TooMuch | Self::NoWeight | Self::Interrupted => Vec::new(),
        }
    }
}

impl fmt::Display for LuaSimMessage {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Cooldown { animation, seconds } => write!(f, "Animation {animation} used in the last {seconds} s"),
            Self::CooldownAct { act, seconds } => write!(f, "Act {act} run in the last {seconds} s"),
            Self::Undecided(condition) => write!(f, "Couldn't decide '{condition}' (counted as false)"),
            Self::LoopSkipped(word) => write!(f, "A '{word}' loop was skipped"),
            Self::TooMuch => f.write_str("The script does too much to be followed to its end"),
            Self::NoWeight => f.write_str("No act has any weight in this situation. Waiting, then trying again."),
            Self::Interrupted => f.write_str("The act was interrupted (Goal.Interrupt took it)"),
            Self::OffsetSpEffect { id, slot } => write!(f, "SpEffect {id}, {slot}"),
            Self::OffsetField(field) => f.write_str(field),
        }
    }
}
