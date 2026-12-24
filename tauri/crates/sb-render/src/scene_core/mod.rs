//! What a viewport draws, and in which order. How it is lit and into which targets is decided by whoever draws the lists.
//!
//! [`SceneResources`] is there once, with the memory that all meshes share. Each viewport has a [`RenderScene`] of its own,
//! with a [`Renderable`] for each draw. The thread that draws the viewport owns it, and others send it
//! [changes](scene_changes).
//!
//! A frame is made in this order:
//!
//! 1. [`ChangeQueue::run`] makes what other threads want changed.
//! 2. The scene fills a [`DrawList`] for each pass: [`RenderScene::list_view`] for each of the two sets, and those for
//!    shadows and depth.
//! 3. [`SceneResources::update`] sends what was written to the graphics card.
//! 4. [`DrawList::record`] draws a [`Part`] of a list into a pass.
//!
//! A mesh is added, and an object is moved, by a change that writes its [`InstanceData`] and calls [`RenderScene::add`] or
//! [`RenderScene::update`].

mod changes;
mod draw_list;
mod instance_data;
#[cfg(test)]
mod parity_tests;
mod pending;
mod render_key;
mod renderable;
mod resources;
mod scene;
mod visibility;
mod wireframe;

use crate::gpu_core::ShaderFile;

pub use changes::{scene_changes, ChangeQueue, ChangeSender, Load, Ran};
pub use draw_list::{DrawList, ListTimes, Part};
pub use instance_data::InstanceData;
pub(crate) use pending::Pending;
pub use renderable::{DrawOrder, InstancePool, Instances, MeshDraw, MeshPipelines, Renderable, SelectableId};
pub use resources::{ResourcesError, SceneResources, SceneSizes, SharedGroups};
pub use scene::{Moment, RenderScene, RenderSet, RenderableId};
pub use visibility::{Look, View};

/// The shader files of this package, for [`Shaders::new`](crate::gpu_core::Shaders::new)
pub const SHADERS: &[ShaderFile] = &[
    ("InstanceData.wgsl", include_str!("shaders/InstanceData.wgsl")),
    ("Materials.wgsl", include_str!("shaders/Materials.wgsl")),
];
