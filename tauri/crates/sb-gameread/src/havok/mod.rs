//! Havok, navigation and cutscene files.

pub mod anibnd_hkx;
pub(crate) mod anibnd_tae;
pub mod cutscene;
pub mod hkx;
pub mod navmesh;
pub(crate) mod old_navmesh;

/// What a message, or a new entry in a table that can become large, takes: as long as reading this many numbers. Counted where a
/// damaged file can lead to the same data again and again.
const SLOW_STEP: usize = 64;
