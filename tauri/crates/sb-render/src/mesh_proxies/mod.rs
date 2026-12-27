//! Puts meshes with their materials into a scene: models, collision, navmeshes, and triangles or lines that are made at run time.
//!
//! ```ignore
//! let meshes = MeshScene::new(&resources, &view_layout, RenderSet::Scene, changes);
//! let proxy = MeshProxy::new(&meshes, [MeshSource::resource(&pool.find::<ModelResource>("c1234"))], MeshLook::default());
//! proxy.change(|look| look.world = world);
//! ```
//!
//! A [`MeshProxy`] is one object of a scene, such as a part of a map. It can be made before its model is loaded, and is drawn from the
//! time when it is. What it looks like is in its [`MeshLook`], and for each of its models in a [`SourceLook`]. Both can be changed from any
//! thread. The thread that draws the scene then makes the renderables of it.
//!
//! Each mesh gets up to three renderables: itself, a prepass that only draws its depth, and an outline while it is selected.
//!
//! See `docs/formats/renderer-mesh-proxies.md`.

mod copies;
mod look;
#[cfg(test)]
mod parity_tests;
mod part;
mod pipelines;
mod placed;
mod proxy;
mod raw;
mod source;

use std::sync::{Arc, Weak};

use parking_lot::Mutex;
use wgpu::BindGroupLayout;

use crate::basic_shaders::has_triangle_edges;
use crate::scene_core::{ChangeSender, RenderSet, SceneResources};
use crate::scene_pipeline::ViewLayout;

pub use look::{MeshLook, MeshPose, ModelFilter, PosedMesh, SourceLook};
pub(crate) use part::ALPHA_BLEND;
pub use part::{MeshPart, Outline, PartKind};
pub use proxy::MeshProxy;
pub use raw::{line_part, triangle_part};
pub(crate) use source::Parts;
pub use source::{HasMeshes, MeshSource};

/// What the settings say about all meshes of a scene
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct MeshOptions {
    /// `Viewport_Enable_Selection_Outline`
    pub selection_outline: bool,
    /// Whether the wireframe view is shown, `Viewport_Wireframe_Enable`. It only matters for cards that can't tell shaders where the
    /// edges of a triangle are: those need copies of the meshes, which are made when the view is first shown.
    pub wireframe: bool,
    /// Whether collision and navmeshes are blended, [`is_see_through`](crate::collision::is_see_through). They then don't hide
    /// each other. How see-through they are is up to the view and to [`MeshLook::collision_color`].
    pub see_through_collision: bool,
}

/// One set of a scene, for the meshes that are put into it
pub struct MeshScene {
    pub(crate) resources: Arc<SceneResources>,
    pub(crate) changes: ChangeSender,
    pub(crate) set: RenderSet,
    /// Of every pipeline
    pub(crate) layouts: Vec<BindGroupLayout>,
    has_triangle_edges: bool,
    copier: copies::Copier,
    state: Mutex<State>,
}

#[derive(Default)]
struct State {
    options: MeshOptions,
    proxies: Vec<Weak<proxy::Shared>>,
    /// How long `proxies` may get before those that are gone are taken out
    limit: usize,
}

impl MeshScene {
    /// `changes` have to be those of the scene
    pub fn new(resources: &Arc<SceneResources>, view: &ViewLayout, set: RenderSet, changes: ChangeSender) -> Arc<Self> {
        Arc::new(Self {
            changes,
            set,
            layouts: view.all(resources),
            has_triangle_edges: has_triangle_edges(&resources.gpu),
            resources: resources.clone(),
            copier: Default::default(),
            state: Mutex::default(),
        })
    }

    pub fn options(&self) -> MeshOptions {
        self.state.lock().options
    }

    /// Draws the meshes anew that are there, if the options are others
    pub fn set_options(&self, options: MeshOptions) {
        let mut state = self.state.lock();
        if state.options == options {
            return;
        }
        state.options = options;
        let proxies: Vec<_> = state.proxies.iter().filter_map(Weak::upgrade).collect();
        // A proxy asks for the options while it is locked
        drop(state);
        proxies.iter().for_each(proxy::Shared::request_refresh);
    }

    fn register(&self, proxy: &Arc<proxy::Shared>) {
        let mut state = self.state.lock();
        if state.proxies.len() >= state.limit {
            state.proxies.retain(|proxy| proxy.strong_count() > 0);
            state.limit = (state.proxies.len() * 2).max(64);
        }
        state.proxies.push(Arc::downgrade(proxy));
    }
}
