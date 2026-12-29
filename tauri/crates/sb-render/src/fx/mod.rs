//! GPU batches shared by the FX editor, animation previews and map effects.
//! A batch is one draw group with one material. Positions are in scene space
//! and the caller supplies particles in drawing order.
pub mod effects;
mod geometry;
#[cfg(test)]
mod parity_tests;
mod records;

use std::marker::PhantomData;
use std::sync::{Arc, Weak};

use parking_lot::{Mutex, MutexGuard};
use sb_settings::RenderFilter;
use sb_viewport::{BoundingBox, DrawGroups};

use crate::gpu_core::{BufferSlot, OutOfMemory, PipelineState, ShaderFiles};
use crate::mesh_proxies::MeshScene;
use crate::scene_core::{
    InstancePool, Instances, MeshDraw, MeshPipelines, Pending, RenderScene, Renderable, RenderableId,
};
use crate::scene_pipeline::Record;

use geometry::{Geometry, Style};
pub use geometry::{Quad, Submesh};
pub use records::{Billboard, Material, ModelParticle};

pub const SHADERS: ShaderFiles = &[
    ("FxCommon.wgsl", include_str!("shaders/FxCommon.wgsl")),
    ("FxQuad.wgsl", include_str!("shaders/FxQuad.wgsl")),
    ("FxScreen.wgsl", include_str!("shaders/FxScreen.wgsl")),
    ("FxBillboard.wgsl", include_str!("shaders/FxBillboard.wgsl")),
    ("FxModel.wgsl", include_str!("shaders/FxModel.wgsl")),
];

#[derive(Clone)]
pub struct Look {
    pub material: Material,
    pub visible: bool,
    pub filter: RenderFilter,
    pub groups: Option<Arc<DrawGroups>>,
}

impl Default for Look {
    fn default() -> Self {
        Self { material: Material::default(), visible: true, filter: RenderFilter::All, groups: None }
    }
}

/// An effect's instance data and its place in the scene. Dropping it removes the draw.
pub struct Batch<T> {
    shared: Arc<Shared>,
    particle: PhantomData<T>,
}

struct Shared {
    scene: Arc<MeshScene>,
    geometry: Geometry,
    material: BufferSlot,
    own: Weak<Shared>,
    state: Mutex<State>,
}

#[derive(Default)]
struct State {
    pending: Pending,
    gone: bool,
    look: Look,
    bounds: BoundingBox,
    count: u32,
    reserved: Option<Arc<BufferSlot>>,
    data: Option<Vec<u8>>,
    // The old draw may still use a smaller slot until both geometry and pipeline are ready.
    placed: Option<(RenderableId, Arc<BufferSlot>)>,
    pipeline: Option<(Style, MeshPipelines)>,
    waiting_for_pipeline: Option<Style>,
    waiting_for_geometry: bool,
}

impl Batch<Billboard> {
    pub fn billboards(scene: &Arc<MeshScene>, quad: &Quad) -> Result<Self, OutOfMemory> {
        Self::new(scene, quad.into())
    }

    pub fn set_particles(&self, particles: &[Billboard], bounds: BoundingBox) -> Result<(), OutOfMemory> {
        self.set(particles, bounds, Billboard::write)
    }
}

impl Batch<ModelParticle> {
    pub fn model(scene: &Arc<MeshScene>, mesh: &Submesh) -> Result<Self, OutOfMemory> {
        Self::new(scene, mesh.into())
    }

    pub fn set_particles(&self, particles: &[ModelParticle], bounds: BoundingBox) -> Result<(), OutOfMemory> {
        self.set(particles, bounds, ModelParticle::write)
    }
}

impl<T> Batch<T> {
    fn new(scene: &Arc<MeshScene>, geometry: Geometry) -> Result<Self, OutOfMemory> {
        let material = scene.resources.materials.allocate(Material::SIZE, Material::SIZE)?;
        let shared = Arc::new_cyclic(|own| Shared {
            scene: scene.clone(),
            geometry,
            material,
            own: own.clone(),
            state: Mutex::default(),
        });
        Ok(Self { shared, particle: PhantomData })
    }

    pub fn bounds(&self) -> BoundingBox {
        self.shared.state.lock().bounds
    }

    pub fn look(&self) -> Look {
        self.shared.state.lock().look.clone()
    }

    /// Changes the material or visibility. The callback runs with the batch locked.
    pub fn change(&self, f: impl FnOnce(&mut Look)) {
        let mut state = self.shared.state.lock();
        f(&mut state.look);
        self.shared.request(state);
    }

    pub fn is_there(&self) -> bool {
        self.shared.state.lock().placed.is_some()
    }

    fn set(&self, particles: &[T], bounds: BoundingBox, write: fn(&T, &mut Vec<u8>, u32)) -> Result<(), OutOfMemory> {
        let this = &self.shared;
        let stride = this.geometry.stride;
        let n = particles.len() as u64;
        let count = u32::try_from(n).map_err(|_| OutOfMemory {
            label: "effect particles".into(),
            wanted: n.saturating_mul(stride),
            limit: u64::from(u32::MAX) * stride,
        })?;
        let mut state = this.state.lock();
        if count > 0 && state.reserved.as_ref().is_none_or(|slot| slot.size() < n * stride) {
            let size = n.max(this.geometry.min_count).next_power_of_two() * stride;
            // Keep the currently displayed particles intact on allocation failure.
            let slot = this.scene.resources.instances.allocate(size, stride)?;
            state.reserved = Some(Arc::new(slot));
        }
        let id = this.material.index(Material::SIZE);
        let mut data = state.data.take().unwrap_or_default();
        data.clear();
        data.reserve((n * stride) as usize);
        for particle in particles {
            write(particle, &mut data, id);
        }
        state.data = Some(data);
        state.bounds = bounds;
        state.count = count;
        this.request(state);
        Ok(())
    }
}

impl<T> Drop for Batch<T> {
    fn drop(&mut self) {
        let mut state = self.shared.state.lock();
        state.gone = true;
        self.shared.request(state);
    }
}

impl Shared {
    fn request(&self, mut state: MutexGuard<State>) {
        let Some(shared) = self.own.upgrade().filter(|_| state.pending.ask(true)) else { return };
        drop(state);
        self.scene.changes.send(move |scene, _| shared.refresh(scene));
    }

    fn ready(&self, style: Option<Style>) -> impl FnOnce() + Send + 'static {
        let own = self.own.clone();
        move || {
            let Some(shared) = own.upgrade() else { return };
            let mut state = shared.state.lock();
            if let Some(style) = style {
                if state.waiting_for_pipeline != Some(style) {
                    return;
                }
                state.waiting_for_pipeline = None;
            } else {
                state.waiting_for_geometry = false;
            }
            shared.request(state);
        }
    }

    fn pipelines(&self, state: &mut State, style: Style) -> Option<MeshPipelines> {
        if let Some((cached, pipelines)) = &state.pipeline {
            if *cached == style {
                return Some(pipelines.clone());
            }
        }
        if state.waiting_for_pipeline == Some(style) {
            return None;
        }
        let desc = self.geometry.describe(&self.scene, style);
        match self.scene.resources.pipelines.request(&desc, self.ready(Some(style))) {
            PipelineState::Ready(pipeline) => {
                let pipelines = MeshPipelines::from(pipeline);
                state.pipeline = Some((style, pipelines.clone()));
                Some(pipelines)
            }
            PipelineState::Building => {
                state.waiting_for_pipeline = Some(style);
                None
            }
            PipelineState::Failed => None,
        }
    }

    /// Apply the newest complete frame on the drawing thread. Uploading the material
    /// and particle bytes here prevents other threads changing a live draw midway.
    fn refresh(&self, scene: &mut RenderScene) {
        let mut state = self.state.lock();
        if !state.pending.take(true) {
            return;
        }
        if state.gone || state.count == 0 {
            if let Some((id, _)) = state.placed.take() {
                scene.remove(id);
            }
            return;
        }
        let geom = &self.geometry;
        if geom.slot.buffers().is_none() {
            if !state.waiting_for_geometry && !geom.slot.failed() {
                state.waiting_for_geometry = geom.slot.when_uploaded(self.ready(None));
            }
            // The upload might have finished before registering the callback.
            if geom.slot.buffers().is_none() {
                return;
            }
        }
        let style = geom.style(state.look.material);
        let Some(pipelines) = self.pipelines(&mut state, style) else {
            // A previous draw can stay while the pipeline is made, but it must
            // still follow the current visibility and group filters.
            if let Some((id, _)) = state.placed {
                scene.update(id, |item| {
                    item.visible = state.look.visible;
                    item.filter = state.look.filter;
                    item.groups = state.look.groups.clone();
                });
            }
            return;
        };
        let Some(slot) = state.reserved.clone() else { return };
        let instances = Instances { pool: InstancePool::Meshes, first: slot.index(geom.stride), count: state.count };
        let Some(mesh) =
            MeshDraw::new(&geom.slot, geom.vertices.stride, geom.index_format, geom.indices.clone(), instances)
        else {
            return;
        };
        if let Some(data) = state.data.take() {
            slot.write_at(0, &data);
        }
        self.material.write(&state.look.material.to_bytes());
        let draw = Renderable {
            order: style.order,
            filter: state.look.filter,
            groups: state.look.groups.clone(),
            visible: state.look.visible,
            ..Renderable::new(state.bounds, mesh, pipelines)
        };
        let id = if let Some((id, _)) = state.placed {
            scene.update(id, |item| *item = draw);
            id
        } else {
            scene.add(self.scene.set, draw)
        };
        state.placed = Some((id, slot));
    }
}
