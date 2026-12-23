//! Effect files, and Demon's Souls' ESD, which comes from the same serializer as its effects.

pub mod esddlse;
pub mod ffxdlse;

pub use esddlse::EsdDlse;
pub use ffxdlse::FfxDlse;
