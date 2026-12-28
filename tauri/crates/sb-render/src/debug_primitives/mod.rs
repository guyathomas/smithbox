//! The markers, lines and simple surfaces that the editors put into a scene, each in one colour.
//!
//! ```ignore
//! let markers = Markers::new(&resources);
//! let region = markers.add(|_| &meshes, Marker::BoxRegion, &viewport, &graphics, |look| look.world = world)?;
//! let path = Primitive::new(&resources, &Shape::lines(lines))?;
//! let path = PrimitiveProxy::new(&meshes, &path, PrimitiveLook { order: DrawOrder::OnTop, ..PrimitiveLook::new(color) });
//! ```
//!
//! A [`Shape`] says where the points are, a [`Primitive`] is one on the graphics card, and a [`PrimitiveProxy`] shows it somewhere in a
//! scene. [`Marker`] lists those that stand for something in a map or a model, with the colours that the settings give them.
//!
//! See `docs/formats/renderer-debug-primitives.md`.

mod fog;
mod lines;
mod look;
mod markers;
#[cfg(test)]
mod parity_tests;
mod primitive;
mod proxy;
mod shape;

pub use fog::{FogVolume, FogVolumeMaterial, FogVolumeSettings};
pub use lines::{BufferedLines, Lines};
pub use look::PrimitiveLook;
pub use markers::{light_shape, Marker, MarkerLook, MarkerShape, Markers};
pub use primitive::Primitive;
pub use proxy::PrimitiveProxy;
pub use shape::{Arrow, CapsulePart, Shape, ShapeKind};
