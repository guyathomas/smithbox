//! Havok animation clips: skeletons, bindings and animations of every SDK, decoded for playback, encoded from samples and
//! put into documents.
//!
//! - [`views`] reads the animation objects of a [`HavokDocument`](sb_havok::HavokDocument).
//! - [`spline`] decodes and encodes spline compressed clips, and takes their data apart without loss.
//! - [`quantized`] decodes the other compressed clips.
//! - [`replace_clip`] puts a new clip into a document. [`edit`] has the single steps.
//!
//! ```
//! use sb_anim::spline::SplineBlocks;
//! use sb_anim::views::{animations, Animation};
//! use sb_havok::{profile, HavokDocument};
//! use sb_io::Vector3;
//!
//! /// Where the first track of a clip is after a second.
//! fn first_track(data: &[u8]) -> sb_io::Result<Option<Vector3>> {
//!     let document = HavokDocument::read(data, &profile::ER, None)?;
//!     let Some(Animation::Spline(clip)) = animations(&document.objects).next() else { return Ok(None) };
//!     let blocks = SplineBlocks::read(&clip, document.info.big_endian)?;
//!     let frame = 1.0 / clip.frame_duration;
//!     Ok(blocks.transform_track(0, 0).map(|track| track.position.value(frame)))
//! }
//! ```

mod clip_writer;
pub mod edit;
mod math;
pub mod quantized;
pub mod spline;
mod transform;
pub mod views;

pub use clip_writer::{replace_clip, ClipFormat, ClipOptions, WrittenClip};
pub use transform::QsTransform;
