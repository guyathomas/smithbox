//! Live Time Act playback. The renderer samples the same decoded event
//! sequence for pose changes, attack markers, sound and effects.
pub mod anchors;
pub mod behavior;
mod clips;
mod clock;
pub mod effects;
mod events;
pub mod floor;
pub mod markers;
pub mod resolve;
mod simulation;
pub mod weapons;
pub use clips::{Request, Resolved, Take};
pub use clock::Clock;
pub use events::{Event, Events};
pub use simulation::{Frame, Layer, MIN_SPEED};

#[cfg(test)]
mod tests;
