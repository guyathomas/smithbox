use std::sync::{Arc, Weak};

use parking_lot::{Mutex, MutexGuard};
use sb_io::Vector3;
use sb_settings::RenderFilter;
use sb_viewport::BoundingBox;
use wgpu::{BindGroupLayout, CompareFunction, DepthStencilState, PrimitiveState};

use super::{FogVolume, FogVolumeMaterial, Primitive, PrimitiveLook, Shape, ShapeKind};
use crate::basic_shaders::DebugMaterial;
use crate::gpu_core::{BufferSlot, Constants, OutOfMemory, PipelineState, RenderPipelineDesc, ShaderKey};
use crate::mesh_proxies::{MeshScene, ALPHA_BLEND};
use crate::resources::{AccessLevel, Listener, Use};
use crate::scene_core::{
    DrawOrder, InstanceData, InstancePool, Instances, MeshDraw, MeshPipelines, Pending, RenderScene, RenderSet,
    Renderable, RenderableId,
};
use crate::scene_pipeline::{depth_state, overlay_targets, picking_targets, scene_targets, Record, LINEAR_OUTPUT};

/// A marker in a scene. Dropping it takes it out.
pub struct PrimitiveProxy {
    shared: Arc<Shared>,
}

struct Shared {
    scene: Arc<MeshScene>,
    primitive: Arc<Primitive>,
    fog: Option<Box<Medium>>,
    /// For the callbacks that wait for something
    own: Weak<Self>,
    state: Mutex<State>,
}

struct Medium {
    volume: FogVolume,
    _textures: Vec<(Use, Listener)>,
}

impl Medium {
    fn listen(volume: FogVolume, own: &Weak<Shared>) -> Box<Self> {
        let textures = [&volume.height_map, &volume.color_map]
            .into_iter()
            .flatten()
            .map(|texture| {
                let proxy = own.clone();
                let refresh = move |_| {
                    if let Some(shared) = proxy.upgrade() {
                        shared.request_refresh();
                    }
                };
                (texture.acquire(), texture.listen(AccessLevel::Drawing, refresh))
            })
            .collect();
        Box::new(Self { volume, _textures: textures })
    }
}

struct State {
    look: PrimitiveLook,
    is_gone: bool,
    pending: Pending,
    placed: Option<Placed>,
    pipelines: Option<(PipelineLook, MeshPipelines)>,
    /// The upload of the geometry will call
    waits_for_geometry: bool,
}

/// What it has in the scene
struct Placed {
    instance: BufferSlot,
    material: BufferSlot,
    id: RenderableId,
}

/// What of a look needs other pipelines
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct PipelineLook {
    writes_depth: bool,
    only_hidden: bool,
    can_be_clicked: bool,
    fog: bool,
}

impl PrimitiveProxy {
    pub fn new(scene: &Arc<MeshScene>, primitive: &Arc<Primitive>, look: PrimitiveLook) -> Self {
        Self::with_medium(scene, primitive, look, None)
    }

    /// A placed FVB. Pick its separate wire box, so that the fog itself never occludes a click.
    /// The world matrix includes the size of the box. Flush the geometry as for any primitive.
    pub fn fog_volume(scene: &Arc<MeshScene>, mut look: PrimitiveLook, volume: FogVolume) -> Result<Self, OutOfMemory> {
        let half = Vector3::splat(0.5);
        let mut shape = Shape::solid_box(-half, half);
        shape.framing = shape.bounds();
        let primitive = Primitive::new(&scene.resources, &shape)?;
        look.order = DrawOrder::Transparent;
        look.can_be_clicked = false;
        look.filter = RenderFilter::FogVolume;
        Ok(Self::with_medium(scene, &primitive, look, Some(volume)))
    }

    fn with_medium(
        scene: &Arc<MeshScene>,
        primitive: &Arc<Primitive>,
        look: PrimitiveLook,
        volume: Option<FogVolume>,
    ) -> Self {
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
            fog: volume.map(|value| Medium::listen(value, own)),
            own: own.clone(),
            state: Mutex::new(state),
        });
        shared.request_refresh();
        Self { shared }
    }

    pub fn look(&self) -> PrimitiveLook {
        self.shared.state.lock().look.clone()
    }

    /// Changes how it looks or where it is, from any thread. `change` can't use the proxy.
    pub fn change(&self, change: impl FnOnce(&mut PrimitiveLook)) {
        change(&mut self.shared.state.lock().look);
        self.shared.request_refresh();
    }

    /// Copy only a marker's colors, keeping the current pose, selection and draw groups.
    pub fn recolor(&self, colors: &PrimitiveLook) {
        {
            let mut state = self.shared.state.lock();
            let look = &mut state.look;
            if look.material.color == colors.material.color && look.highlight == colors.highlight {
                return;
            }
            look.material.color = colors.material.color;
            look.highlight = colors.highlight;
        }
        self.shared.request_refresh();
    }

    /// Whether it is in the scene, so that it is drawn if it is visible
    pub fn is_there(&self) -> bool {
        self.shared.state.lock().placed.is_some()
    }

    pub fn bounds(&self) -> BoundingBox {
        world_bounds(&self.shared.primitive, &self.shared.state.lock().look)
    }

    /// Before [`PrimitiveLook::world`]
    pub fn local_bounds(&self) -> BoundingBox {
        self.shared.primitive.bounds.transform(&self.shared.state.lock().look.shape)
    }

    /// What a camera that looks for it should show, before [`PrimitiveLook::world`]
    pub fn framing(&self) -> BoundingBox {
        self.shared.primitive.framing.transform(&self.shared.state.lock().look.shape)
    }
}

impl Drop for PrimitiveProxy {
    fn drop(&mut self) {
        let mut state = self.shared.state.lock();
        state.is_gone = true;
        self.shared.request(state, true);
    }
}

impl Shared {
    /// What is there already is changed before the next frame. What isn't yet waits its turn, as when a map is loaded.
    fn request_refresh(&self) {
        let state = self.state.lock();
        let is_there = state.placed.is_some();
        self.request(state, is_there);
    }

    fn request(&self, mut state: MutexGuard<State>, is_urgent: bool) {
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
    fn when_ready(&self) -> impl FnOnce() + Send + 'static {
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
        let pipeline_look = PipelineLook::of(primitive, look, self.fog.is_some());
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
            Some(Renderable {
                order: look.order,
                filter: look.filter,
                groups: look.groups.clone(),
                visible: look.visible,
                selects: look.selects,
                ..Renderable::new(world_bounds(primitive, look), mesh, pipelines.clone())
            })
        };
        if let Some(placed) = &state.placed {
            if let Some(new) = new(&placed.instance) {
                scene.update(placed.id, |renderable| *renderable = new);
            }
        } else {
            let resources = &self.scene.resources;
            let instance = resources.instances.allocate(InstanceData::SIZE, InstanceData::SIZE);
            let size = if self.fog.is_some() { FogVolumeMaterial::SIZE } else { DebugMaterial::SIZE };
            let slots = instance.and_then(|instance| Ok((instance, resources.materials.allocate(size, size)?)));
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
            placed.write(look, self.fog.as_deref());
        }
    }

    /// `None` while some are being made, and for ever if the main one can't be
    fn pipelines(&self, look: PipelineLook) -> Option<MeshPipelines> {
        let (main, picking) = describe(&self.primitive, look, self.scene.set, &self.scene.layouts);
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
    fn write(&self, look: &PrimitiveLook, fog: Option<&Medium>) {
        let world = look.shape * look.world;
        let size = if fog.is_some() { FogVolumeMaterial::SIZE } else { DebugMaterial::SIZE };
        let instance =
            InstanceData { material: self.material.index(size), entity: self.id.entity(), ..InstanceData::new(world) };
        self.instance.write(&instance.to_bytes());
        if let Some(fog) = fog {
            self.material.write(&fog.volume.material(world).to_bytes());
        } else {
            self.material.write(&DebugMaterial { color: look.color(), ..look.material }.to_bytes());
        }
    }
}

#[cfg(test)]
impl Primitive {
    pub(crate) fn fog_pipeline(&self, layouts: &[BindGroupLayout]) -> RenderPipelineDesc {
        let look = PipelineLook::of(self, &PrimitiveLook::new([255; 4]), true);
        describe(self, look, RenderSet::Scene, layouts).0
    }
}

impl PipelineLook {
    fn of(primitive: &Primitive, look: &PrimitiveLook, fog: bool) -> Self {
        Self {
            writes_depth: !fog && !look.only_hidden && matches!(look.order, DrawOrder::Opaque | DrawOrder::OnTop),
            only_hidden: look.only_hidden,
            can_be_clicked: !fog && look.can_be_clicked && primitive.kind != ShapeKind::Grid,
            fog,
        }
    }
}

fn world_bounds(primitive: &Primitive, look: &PrimitiveLook) -> BoundingBox {
    primitive.bounds.transform(&(look.shape * look.world))
}

/// What it is drawn with, and what finds it by a click
fn describe(
    primitive: &Primitive,
    look: PipelineLook,
    set: RenderSet,
    layouts: &[BindGroupLayout],
) -> (RenderPipelineDesc, Option<RenderPipelineDesc>) {
    let depth = depth_state(look.writes_depth);
    let main = RenderPipelineDesc {
        shader: if look.fog { ShaderKey::new("FogVolume") } else { primitive.shader() },
        vertex: "vs_main",
        fragment: Some("fs_main"),
        // What the overlay is drawn on isn't linear
        constants: Constants::new().with(LINEAR_OUTPUT, set == RenderSet::Scene),
        layouts: layouts.to_vec(),
        vertices: Some(Primitive::vertices()),
        primitive: PrimitiveState { topology: primitive.topology(), ..Default::default() },
        depth: Some(match (look.fog, look.only_hidden) {
            // Its exit face can be behind a wall. Intersect the ray with the copied scene depth.
            (true, _) => DepthStencilState { depth_compare: Some(CompareFunction::Always), ..depth },
            // The depth is reversed, so what is behind has less of it
            (_, true) => DepthStencilState { depth_compare: Some(CompareFunction::Less), ..depth },
            _ => depth,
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
            let Shared { scene, primitive, state, fog, .. } = &*self.shared;
            let state = state.lock();
            let placed = state.placed.as_ref().unwrap();
            let (main, picking) =
                describe(primitive, PipelineLook::of(primitive, &state.look, fog.is_some()), scene.set, &scene.layouts);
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
