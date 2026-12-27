use std::sync::{Arc, Weak};

use parking_lot::{Mutex, MutexGuard};
use sb_settings::RenderFilter;
use sb_viewport::{BoundingBox, DrawGroups};
use wgpu::BindGroupLayout;

use crate::gpu_core::{BufferSlot, GeometrySlot, PipelineState, RenderPipelineDesc};
use crate::mesh_proxies::MeshScene;
use crate::resources::Handle;
use crate::scene_core::{
    DrawOrder, InstancePool, Instances, MeshDraw, MeshPipelines, Pending, RenderScene, RenderSet, Renderable,
    RenderableId,
};
use crate::textures::{TextureResource, WatchedTextures};

/// What the particles of a batch have in common
pub trait ParticleShape: Clone + Send + Sync + 'static {
    type Material: Clone + PartialEq + Send;
    type Particle: Send;
    /// What of a material needs another pipeline
    type Pipelines: Copy + PartialEq + Send;
    /// Of a particle in the instances
    const PARTICLE_SIZE: u64;
    /// Of the record in the materials
    const MATERIAL_SIZE: u64;
    /// For how many there is room at first
    const FIRST_ROOM: usize;

    fn geometry(&self) -> &GeometrySlot;
    /// `None` while the geometry isn't on the card
    fn mesh(&self, instances: Instances) -> Option<MeshDraw>;
    fn textures(material: &Self::Material) -> [Option<Handle<TextureResource>>; 3];
    fn record(material: &Self::Material) -> Vec<u8>;
    /// `number` is the place of the material
    fn write(&self, particle: &Self::Particle, number: u32, bytes: &mut Vec<u8>);
    fn pipelines(&self, material: &Self::Material) -> Self::Pipelines;
    fn order(&self, material: &Self::Material) -> DrawOrder;
    fn describe(&self, look: Self::Pipelines, set: RenderSet, layouts: &[BindGroupLayout]) -> RenderPipelineDesc;
}

/// A batch of particles in a scene. Dropping it takes them out.
pub struct Particles<S: ParticleShape> {
    shared: Arc<Shared<S>>,
    textures: WatchedTextures<3>,
}

struct Shared<S: ParticleShape> {
    scene: Arc<MeshScene>,
    shape: S,
    /// For the callbacks that wait for something
    own: Weak<Self>,
    state: Mutex<State<S>>,
}

struct State<S: ParticleShape> {
    material: S::Material,
    visible: bool,
    filter: RenderFilter,
    groups: Option<Arc<DrawGroups>>,
    bounds: BoundingBox,
    /// Those that aren't on the card yet
    new_particles: Option<Vec<S::Particle>>,
    /// How many there are, also of those
    count: usize,
    has_new_material: bool,

    is_gone: bool,
    pending: Pending,
    placed: Option<Placed>,
    pipelines: Option<(S::Pipelines, MeshPipelines)>,
    /// The upload of the geometry will call
    waits_for_geometry: bool,
}

/// What it has in the scene
struct Placed {
    particles: BufferSlot,
    /// How many of `particles` have been written
    drawn: usize,
    material: BufferSlot,
    id: RenderableId,
}

const NOWHERE: BoundingBox = BoundingBox { min: sb_io::Vector3::ZERO, max: sb_io::Vector3::ZERO };

impl<S: ParticleShape> Particles<S> {
    /// Without particles at first. `scene` has to be the one that isn't the overlay.
    pub fn new(scene: &Arc<MeshScene>, shape: S, material: S::Material) -> Self {
        let state = State {
            material,
            visible: true,
            filter: RenderFilter::All,
            groups: None,
            bounds: NOWHERE,
            new_particles: None,
            count: 0,
            has_new_material: true,
            is_gone: false,
            pending: Pending::default(),
            placed: None,
            pipelines: None,
            waits_for_geometry: false,
        };
        let shared =
            Arc::new_cyclic(|own| Shared { scene: scene.clone(), shape, own: own.clone(), state: Mutex::new(state) });
        let batch = Self { shared, textures: Default::default() };
        batch.watch();
        batch.shared.request_refresh();
        batch
    }

    pub fn shape(&self) -> &S {
        &self.shared.shape
    }

    pub fn material(&self) -> S::Material {
        self.shared.state.lock().material.clone()
    }

    /// From any thread. Nothing happens if it is the same. Until its textures are loaded, the particles are drawn without them.
    pub fn set_material(&self, material: S::Material) {
        let mut state = self.shared.state.lock();
        if state.material == material {
            return;
        }
        let _before = std::mem::replace(&mut state.material, material);
        state.has_new_material = true;
        drop(state);
        self.watch();
        self.shared.request_refresh();
    }

    /// Has these particles in place of those before, from any thread. They are drawn in this order. `bounds` have room for all of them.
    pub fn set(&self, particles: Vec<S::Particle>, bounds: BoundingBox) {
        let mut state = self.shared.state.lock();
        // Nothing to do for one that was empty, as most are while an effect is stopped
        if particles.is_empty() && state.count == 0 {
            return;
        }
        state.count = particles.len();
        state.bounds = if particles.is_empty() { NOWHERE } else { bounds };
        state.new_particles = Some(particles);
        drop(state);
        self.shared.request_refresh();
    }

    pub fn count(&self) -> usize {
        self.shared.state.lock().count
    }

    pub fn bounds(&self) -> BoundingBox {
        self.shared.state.lock().bounds
    }

    pub fn set_visible(&self, visible: bool) {
        self.shared.state.lock().visible = visible;
        self.shared.request_refresh();
    }

    /// Which kinds and draw groups of the scene it is in
    pub fn set_filter(&self, filter: RenderFilter, groups: Option<Arc<DrawGroups>>) {
        let mut state = self.shared.state.lock();
        (state.filter, state.groups) = (filter, groups);
        drop(state);
        self.shared.request_refresh();
    }

    /// Whether it is in the scene, so that its particles are drawn
    pub fn is_there(&self) -> bool {
        self.shared.state.lock().placed.is_some()
    }

    fn watch(&self) {
        let textures = S::textures(&self.shared.state.lock().material);
        self.textures.watch(textures, || {
            let own = self.shared.own.clone();
            move || {
                if let Some(shared) = own.upgrade() {
                    shared.state.lock().has_new_material = true;
                    shared.request_refresh();
                }
            }
        });
    }
}

impl<S: ParticleShape> Drop for Particles<S> {
    fn drop(&mut self) {
        let mut state = self.shared.state.lock();
        state.is_gone = true;
        self.shared.request(state, true);
    }
}

impl<S: ParticleShape> Shared<S> {
    /// What is there already is changed before the next frame. What isn't yet waits its turn.
    fn request_refresh(&self) {
        let state = self.state.lock();
        let is_there = state.placed.is_some();
        self.request(state, is_there);
    }

    fn request(&self, mut state: MutexGuard<State<S>>, is_urgent: bool) {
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
        let geometry = self.shape.geometry();
        if geometry.buffers().is_none() {
            if !state.waits_for_geometry && !geometry.failed() {
                state.waits_for_geometry = geometry.when_uploaded(self.when_ready());
            }
            // It may just have come
            if geometry.buffers().is_none() {
                return;
            }
        }
        let look = self.shape.pipelines(&state.material);
        // Until the new pipeline is made it looks as it did, or isn't there yet
        if state.pipelines.as_ref().is_none_or(|(before, _)| *before != look) {
            let desc = self.shape.describe(look, self.scene.set, &self.scene.layouts);
            if let PipelineState::Ready(main) = self.scene.resources.pipelines.request(&desc, self.when_ready()) {
                state.pipelines = Some((look, main.into()));
            }
        }
        if state.pipelines.is_none() {
            return;
        }
        if state.placed.is_none() {
            state.placed = self.place(scene, state);
        }
        self.upload(state);

        let (Some(placed), Some((_, pipelines))) = (&state.placed, &state.pipelines) else { return };
        let Some(mesh) = self.shape.mesh(placed.instances::<S>()) else { return };
        let new = Renderable {
            order: self.shape.order(&state.material),
            filter: state.filter,
            groups: state.groups.clone(),
            visible: state.visible && placed.drawn > 0,
            ..Renderable::new(state.bounds, mesh, pipelines.clone())
        };
        scene.update(placed.id, |renderable| *renderable = new);
    }

    /// Puts it into the scene, hidden and with nothing written yet
    fn place(&self, scene: &mut RenderScene, state: &State<S>) -> Option<Placed> {
        let resources = &self.scene.resources;
        let slots = (|| {
            let particles = resources.instances.allocate(room::<S>(0), S::PARTICLE_SIZE)?;
            Ok::<_, crate::gpu_core::OutOfMemory>((
                particles,
                resources.materials.allocate(S::MATERIAL_SIZE, S::MATERIAL_SIZE)?,
            ))
        })();
        let (particles, material) = match slots {
            Ok(slots) => slots,
            Err(error) => {
                resources.gpu.report(error.to_string());
                return None;
            }
        };
        let mesh = self.shape.mesh(Instances { pool: InstancePool::Meshes, first: 0, count: 0 })?;
        let (_, pipelines) = state.pipelines.as_ref()?;
        let hidden = Renderable { visible: false, ..Renderable::new(NOWHERE, mesh, pipelines.clone()) };
        Some(Placed { particles, drawn: 0, material, id: scene.add(self.scene.set, hidden) })
    }

    fn upload(&self, state: &mut State<S>) {
        let Some(placed) = &mut state.placed else { return };
        if std::mem::take(&mut state.has_new_material) {
            placed.material.write(&S::record(&state.material));
        }
        let Some(particles) = state.new_particles.take() else { return };
        let needed = particles.len() as u64 * S::PARTICLE_SIZE;
        if needed > placed.particles.size() {
            let resources = &self.scene.resources;
            match resources.instances.allocate(room::<S>(particles.len()), S::PARTICLE_SIZE) {
                Ok(larger) => placed.particles = larger,
                Err(error) => resources.gpu.report(error.to_string()),
            }
        }
        // As many as there is room for
        placed.drawn = particles.len().min((placed.particles.size() / S::PARTICLE_SIZE) as usize);
        let number = placed.material.index(S::MATERIAL_SIZE);
        let mut bytes = Vec::with_capacity(needed as usize);
        particles.iter().take(placed.drawn).for_each(|particle| self.shape.write(particle, number, &mut bytes));
        if !bytes.is_empty() {
            placed.particles.write(&bytes);
        }
    }
}

/// In bytes, for at least so many. It doubles, so that an effect that grows doesn't need another with every frame.
fn room<S: ParticleShape>(count: usize) -> u64 {
    count.max(S::FIRST_ROOM).next_power_of_two() as u64 * S::PARTICLE_SIZE
}

impl Placed {
    fn instances<S: ParticleShape>(&self) -> Instances {
        Instances {
            pool: InstancePool::Meshes,
            first: self.particles.index(S::PARTICLE_SIZE),
            count: self.drawn as u32,
        }
    }
}
