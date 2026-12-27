use std::sync::{Arc, Weak};

use parking_lot::{Mutex, MutexGuard};
use sb_io::Matrix4x4;
use sb_viewport::BoundingBox;
use wgpu::{BindGroupLayout, CompareFunction, DepthStencilState, PrimitiveState};

use super::{Primitive, PrimitiveLook, ShapeKind};
use crate::basic_shaders::DebugMaterial;
use crate::gpu_core::{BufferSlot, Constants, PipelineState, RenderPipelineDesc};
use crate::mesh_proxies::{MeshScene, ALPHA_BLEND};
use crate::scene_core::{
    DrawOrder, InstanceData, InstancePool, Instances, MeshDraw, MeshPipelines, Pending, RenderScene, RenderSet,
    Renderable, RenderableId,
};
use crate::scene_pipeline::{depth_state, overlay_targets, picking_targets, scene_targets, LINEAR_OUTPUT};

/// A marker in a scene. Dropping it takes it out.
pub struct PrimitiveProxy<L: ProxyLook = PrimitiveLook> {
    shared: Arc<Shared<L>>,
}

/// How something is drawn that has the shape of a [`Primitive`]
pub trait ProxyLook: Clone + Send + 'static {
    /// What of it needs other pipelines
    type Pipelines: Copy + PartialEq + Send;
    /// Of its record in the materials
    const MATERIAL_SIZE: u64;

    fn place(&self) -> Matrix4x4;
    /// The record that its shader finds by the number of the material
    fn material(&self) -> Vec<u8>;
    /// Gives it the rest of the look, such as whether it is visible
    fn dress(&self, renderable: Renderable) -> Renderable;
    fn pipelines(&self, primitive: &Primitive) -> Self::Pipelines;
    /// What it is drawn with, and what finds it by a click
    fn describe(
        primitive: &Primitive,
        look: Self::Pipelines,
        set: RenderSet,
        layouts: &[BindGroupLayout],
    ) -> (RenderPipelineDesc, Option<RenderPipelineDesc>);
}

struct Shared<L: ProxyLook> {
    scene: Arc<MeshScene>,
    primitive: Arc<Primitive>,
    /// For the callbacks that wait for something
    own: Weak<Self>,
    state: Mutex<State<L>>,
}

struct State<L: ProxyLook> {
    look: L,
    is_gone: bool,
    pending: Pending,
    placed: Option<Placed>,
    pipelines: Option<(L::Pipelines, MeshPipelines)>,
    /// The upload of the geometry will call
    waits_for_geometry: bool,
}

/// What it has in the scene
struct Placed {
    instance: BufferSlot,
    material: BufferSlot,
    id: RenderableId,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PipelineLook {
    writes_depth: bool,
    only_hidden: bool,
    can_be_clicked: bool,
}

impl<L: ProxyLook> PrimitiveProxy<L> {
    pub fn new(scene: &Arc<MeshScene>, primitive: &Arc<Primitive>, look: L) -> Self {
        let state = State {
            look,
            is_gone: false,
            pending: Pending::default(),
            placed: None,
            pipelines: None,
            waits_for_geometry: false,
        };
        let shared = Arc::new_cyclic(|own| Shared {
            scene: scene.clone(),
            primitive: primitive.clone(),
            own: own.clone(),
            state: Mutex::new(state),
        });
        shared.request_refresh();
        Self { shared }
    }

    pub fn look(&self) -> L {
        self.shared.state.lock().look.clone()
    }

    /// Changes how it looks or where it is, from any thread. `change` can't use the proxy.
    pub fn change(&self, change: impl FnOnce(&mut L)) {
        change(&mut self.shared.state.lock().look);
        self.shared.request_refresh();
    }

    /// Whether it is in the scene, so that it is drawn if it is visible
    pub fn is_there(&self) -> bool {
        self.shared.state.lock().placed.is_some()
    }

    pub fn bounds(&self) -> BoundingBox {
        self.shared.primitive.bounds.transform(&self.shared.state.lock().look.place())
    }

    /// Draws it anew after something has changed that its look only refers to
    pub(crate) fn refresher(&self) -> impl Fn() + Send + 'static {
        self.shared.when_ready()
    }
}

impl PrimitiveProxy {
    /// Before [`PrimitiveLook::world`]
    pub fn local_bounds(&self) -> BoundingBox {
        self.shared.primitive.bounds.transform(&self.shared.state.lock().look.shape)
    }

    /// What a camera that looks for it should show, before [`PrimitiveLook::world`]
    pub fn framing(&self) -> BoundingBox {
        self.shared.primitive.framing.transform(&self.shared.state.lock().look.shape)
    }
}

impl<L: ProxyLook> Drop for PrimitiveProxy<L> {
    fn drop(&mut self) {
        let mut state = self.shared.state.lock();
        state.is_gone = true;
        self.shared.request(state, true);
    }
}

impl<L: ProxyLook> Shared<L> {
    /// What is there already is changed before the next frame. What isn't yet waits its turn, as when a map is loaded.
    fn request_refresh(&self) {
        let state = self.state.lock();
        let is_there = state.placed.is_some();
        self.request(state, is_there);
    }

    fn request(&self, mut state: MutexGuard<State<L>>, is_urgent: bool) {
        let Some(shared) = self.own.upgrade().filter(|_| state.pending.ask(is_urgent)) else { return };
        drop(state);
        // If the scene is gone, so is what was in it
        if is_urgent {
            self.scene.changes.send(move |scene, _| shared.refresh(scene, true));
        } else {
            self.scene.changes.send_later(move |scene, _| shared.refresh(scene, false));
        }
    }

    /// For something that is being waited for: asks again when it is there
    fn when_ready(&self) -> impl Fn() + Send + 'static {
        let own = self.own.clone();
        move || {
            if let Some(shared) = own.upgrade() {
                shared.request_refresh();
            }
        }
    }

    /// On the thread of the scene
    fn refresh(&self, scene: &mut RenderScene, is_urgent: bool) {
        let mut state = self.state.lock();
        let state = &mut *state;
        if !state.pending.take(is_urgent) {
            return;
        }
        if state.is_gone {
            if let Some(placed) = state.placed.take() {
                scene.remove(placed.id);
            }
            return;
        }
        let primitive = &*self.primitive;
        if primitive.index_count == 0 {
            return;
        }
        if primitive.geometry.buffers().is_none() {
            if !state.waits_for_geometry && !primitive.geometry.failed() {
                state.waits_for_geometry = primitive.geometry.when_uploaded(self.when_ready());
            }
            // It may just have come
            if primitive.geometry.buffers().is_none() {
                return;
            }
        }
        let look = &state.look;
        let pipeline_look = look.pipelines(primitive);
        // Until the new pipelines are made it looks as it did, or isn't there yet
        if state.pipelines.as_ref().is_none_or(|(look, _)| *look != pipeline_look) {
            if let Some(ready) = self.pipelines(pipeline_look) {
                state.pipelines = Some((pipeline_look, ready));
            }
        }
        let Some((_, pipelines)) = &state.pipelines else { return };

        let new = |instance: &BufferSlot| {
            let instances = Instances::all_in(InstancePool::Meshes, instance);
            let indices = 0..primitive.index_count;
            let stride = Primitive::vertices().stride;
            let mesh = MeshDraw::new(&primitive.geometry, stride, primitive.index_format, indices, instances)?;
            let bounds = primitive.bounds.transform(&look.place());
            Some(look.dress(Renderable::new(bounds, mesh, pipelines.clone())))
        };
        if let Some(placed) = &state.placed {
            if let Some(new) = new(&placed.instance) {
                scene.update(placed.id, |renderable| *renderable = new);
            }
        } else {
            let resources = &self.scene.resources;
            let instance = resources.instances.allocate(InstanceData::SIZE, InstanceData::SIZE);
            let slots = instance
                .and_then(|instance| Ok((instance, resources.materials.allocate(L::MATERIAL_SIZE, L::MATERIAL_SIZE)?)));
            match slots {
                Ok((instance, material)) => {
                    let Some(new) = new(&instance) else { return };
                    let id = scene.add(self.scene.set, new);
                    state.placed = Some(Placed { instance, material, id });
                }
                Err(error) => resources.gpu.report(error.to_string()),
            }
        }
        if let Some(placed) = &state.placed {
            placed.write(look);
        }
    }

    /// `None` while some are being made, and for ever if the main one can't be
    fn pipelines(&self, look: L::Pipelines) -> Option<MeshPipelines> {
        let (main, picking) = L::describe(&self.primitive, look, self.scene.set, &self.scene.layouts);
        let request = |desc| self.scene.resources.pipelines.request(desc, self.when_ready());
        // Both are asked for at once, so that they are made side by side
        let (main, picking) = (request(&main), picking.as_ref().map(request));
        let picking = match picking {
            Some(PipelineState::Building) => return None,
            Some(PipelineState::Ready(picking)) => Some(picking),
            Some(PipelineState::Failed) | None => None,
        };
        match main {
            PipelineState::Ready(main) => Some(MeshPipelines { picking, ..main.into() }),
            _ => None,
        }
    }
}

impl Placed {
    fn write<L: ProxyLook>(&self, look: &L) {
        let instance = InstanceData {
            material: self.material.index(L::MATERIAL_SIZE),
            entity: self.id.entity(),
            ..InstanceData::new(look.place())
        };
        self.instance.write(&instance.to_bytes());
        self.material.write(&look.material());
    }
}

impl ProxyLook for PrimitiveLook {
    type Pipelines = PipelineLook;
    const MATERIAL_SIZE: u64 = DebugMaterial::SIZE;

    fn place(&self) -> Matrix4x4 {
        self.shape * self.world
    }

    fn material(&self) -> Vec<u8> {
        DebugMaterial { color: self.color(), ..self.material }.to_bytes().to_vec()
    }

    fn dress(&self, renderable: Renderable) -> Renderable {
        Renderable {
            order: self.order,
            filter: self.filter,
            groups: self.groups.clone(),
            visible: self.visible,
            selects: self.selects,
            ..renderable
        }
    }

    fn pipelines(&self, primitive: &Primitive) -> PipelineLook {
        PipelineLook {
            writes_depth: !self.only_hidden && matches!(self.order, DrawOrder::Opaque | DrawOrder::OnTop),
            only_hidden: self.only_hidden,
            can_be_clicked: self.can_be_clicked && primitive.kind != ShapeKind::Grid,
        }
    }

    fn describe(
        primitive: &Primitive,
        look: PipelineLook,
        set: RenderSet,
        layouts: &[BindGroupLayout],
    ) -> (RenderPipelineDesc, Option<RenderPipelineDesc>) {
        describe(primitive, look, set, layouts)
    }
}

fn describe(
    primitive: &Primitive,
    look: PipelineLook,
    set: RenderSet,
    layouts: &[BindGroupLayout],
) -> (RenderPipelineDesc, Option<RenderPipelineDesc>) {
    let depth = depth_state(look.writes_depth);
    let main = RenderPipelineDesc {
        shader: primitive.shader(),
        vertex: "vs_main",
        fragment: Some("fs_main"),
        // What the overlay is drawn on isn't linear
        constants: Constants::new().with(LINEAR_OUTPUT, set == RenderSet::Scene),
        layouts: layouts.to_vec(),
        vertices: Some(Primitive::vertices()),
        primitive: PrimitiveState { topology: primitive.topology(), ..Default::default() },
        depth: Some(match look.only_hidden {
            // The depth is reversed, so what is behind has less of it
            true => DepthStencilState { depth_compare: Some(CompareFunction::Less), ..depth },
            false => depth,
        }),
        targets: match set {
            RenderSet::Scene => scene_targets(Some(ALPHA_BLEND), false),
            RenderSet::Overlay => overlay_targets(Some(ALPHA_BLEND)),
        },
    };
    let picking = look.can_be_clicked.then(|| RenderPipelineDesc {
        fragment: Some("fs_pick"),
        targets: picking_targets(),
        ..main.clone()
    });
    (main, picking)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What the scene has of a marker, for the comparison with the C#
    pub struct Seen {
        pub id: RenderableId,
        pub main: RenderPipelineDesc,
        pub picking: Option<RenderPipelineDesc>,
        pub instance: Vec<u8>,
        pub material: Vec<u8>,
        pub material_index: u32,
    }

    impl PrimitiveProxy {
        pub fn seen(&self) -> Seen {
            let Shared { scene, primitive, state, .. } = &*self.shared;
            let state = state.lock();
            let placed = state.placed.as_ref().unwrap();
            let (main, picking) =
                PrimitiveLook::describe(primitive, state.look.pipelines(primitive), scene.set, &scene.layouts);
            scene.resources.update();
            let read = |pool: &crate::gpu_core::BufferPool, slot: &BufferSlot| {
                let range = slot.offset()..slot.offset() + slot.size();
                crate::gpu_core::read_buffer(&scene.resources.gpu, &pool.buffer(), range).unwrap()
            };
            Seen {
                id: placed.id,
                main,
                picking,
                instance: read(&scene.resources.instances, &placed.instance),
                material: read(&scene.resources.materials, &placed.material),
                material_index: placed.material.index(DebugMaterial::SIZE),
            }
        }
    }
}
