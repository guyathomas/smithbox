use std::sync::{Arc, OnceLock};

use parking_lot::Mutex;
use sb_settings::ViewportSettings;
use wgpu::{
    BindGroup, BindGroupLayout, BindGroupLayoutEntry, BindingType, BufferBindingType, BufferUsages, ShaderStages,
};

use crate::gpu_core::{self, BufferPool, GeometryPool, Gpu, OutOfMemory, Pipelines, Samplers, ShaderFiles, Shaders};
use crate::textures::{self, TableSizes, TablesError, TextureTables};

const BONE_SIZE: u64 = 64;

/// How large the pools are at first, in bytes. All but the grass grow when they are full.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SceneSizes {
    pub instances: u64,
    /// The most there can be. The room for it is only taken when a map has grass.
    pub grass: u64,
    pub materials: u64,
    pub bones: u64,
    pub textures: TableSizes,
}

impl SceneSizes {
    pub fn from_settings(settings: &ViewportSettings) -> Self {
        // The setting could be anything
        let bones = settings.Viewport_Limit_Buffer_Flver_Bone.clamp(1 << 10, 1 << 22);
        Self { bones: u64::from(bones) * BONE_SIZE, ..Self::default() }
    }
}

impl Default for SceneSizes {
    fn default() -> Self {
        Self {
            instances: 64 << 20,
            grass: 64 << 20,
            materials: 32 << 20,
            bones: 65_536 * BONE_SIZE,
            textures: TableSizes::default(),
        }
    }
}

#[derive(Debug, Clone, thiserror::Error)]
pub enum ResourcesError {
    #[error(transparent)]
    Memory(#[from] OutOfMemory),
    #[error(transparent)]
    Tables(#[from] TablesError),
}

/// What all scenes draw from, made once for a graphics card. Loading threads fill it, and the viewports, each with a
/// thread and a scene of its own, draw from it at the same time.
///
/// The tables of lights, lightmaps and volumes of light are not here: `renderer-lighting` keeps them, in slots of
/// `materials`.
pub struct SceneResources {
    pub gpu: Arc<Gpu>,
    pub geometry: GeometryPool,
    /// [`InstanceData`](super::InstanceData), one or more for each renderable
    pub instances: Arc<BufferPool>,
    pub materials: Arc<BufferPool>,
    /// Matrices
    pub bones: Arc<BufferPool>,
    pub textures: Arc<TextureTables>,
    pub samplers: Samplers,
    pub pipelines: Pipelines,
    grass: OnceLock<Option<Arc<BufferPool>>>,
    grass_size: u64,
    instance_layout: BindGroupLayout,
    material_layout: BindGroupLayout,
    bone_layout: BindGroupLayout,
    updating: Mutex<()>,
}

/// The bind groups of the [`SceneResources`] as of an [update](SceneResources::update), with the numbers they have in
/// shaders. 0 is the view.
#[derive(Debug, Clone)]
pub struct SharedGroups {
    /// 1, except for grass
    pub instances: BindGroup,
    /// 1 for grass, if there is any
    pub grass: Option<BindGroup>,
    /// 2
    pub textures: BindGroup,
    /// 3
    pub cubes_and_volumes: BindGroup,
    /// 4
    pub materials: BindGroup,
    /// 5
    pub samplers: BindGroup,
    /// 6
    pub bones: BindGroup,
    /// For [`TextureTables::has_changes`], to find out whether a picture that was drawn with them is out of date
    pub texture_version: u64,
}

impl SceneResources {
    /// `shaders` are the files of the packages that draw. Those of [`gpu_core`], [`textures`] and this one are added.
    pub fn new(gpu: &Arc<Gpu>, sizes: SceneSizes, shaders: &[ShaderFiles]) -> Result<Arc<Self>, ResourcesError> {
        let own = [gpu_core::SHADERS, textures::SHADERS, super::SHADERS];
        let shaders: Vec<ShaderFiles> = own.iter().chain(shaders).copied().collect();
        let pipelines = Pipelines::new(gpu, Shaders::new(gpu, &shaders));
        let all = ShaderStages::VERTEX_FRAGMENT;
        Ok(Arc::new(Self {
            gpu: gpu.clone(),
            geometry: GeometryPool::new(gpu),
            instances: pool(gpu, "instances", sizes.instances)?,
            materials: pool(gpu, "materials", sizes.materials)?,
            bones: pool(gpu, "bones", sizes.bones)?,
            textures: TextureTables::new(gpu, sizes.textures)?,
            samplers: Samplers::new(gpu),
            grass: OnceLock::new(),
            grass_size: sizes.grass,
            instance_layout: pipelines.layout("instances", &[storage(all)]),
            material_layout: pipelines.layout("materials", &[storage(all | ShaderStages::COMPUTE)]),
            bone_layout: pipelines.layout("bones", &[storage(ShaderStages::VERTEX)]),
            pipelines,
            updating: Mutex::new(()),
        }))
    }

    /// The instances of grass, made when it is first asked for. There are so many that they are kept apart, and what
    /// doesn't fit is left out: use [`BufferPool::try_allocate`]. `None` if there is no memory for it.
    pub fn grass(&self) -> Option<&Arc<BufferPool>> {
        let make = || {
            let made = pool(&self.gpu, "instances of grass", self.grass_size);
            made.map_err(|error| self.gpu.report(error.to_string())).ok()
        };
        self.grass.get_or_init(make).as_ref()
    }

    /// Of [`SharedGroups::materials`], for compute shaders
    pub fn material_layout(&self) -> &BindGroupLayout {
        &self.material_layout
    }

    /// The groups of every pipeline that draws a renderable, in order. The one that is given is 0, the view.
    pub fn layouts(&self, view: &BindGroupLayout) -> Vec<BindGroupLayout> {
        let layouts = [
            view,
            &self.instance_layout,
            self.textures.texture_layout(),
            self.textures.cube_and_volume_layout(),
            &self.material_layout,
            &self.samplers.layout,
            &self.bone_layout,
        ];
        layouts.map(BindGroupLayout::clone).to_vec()
    }

    /// Sends all that was written to the pools and tables to the graphics card, and gives the bind groups with it. Call it
    /// in each frame, after the [draw lists](super::DrawList) are filled: what they draw is then there.
    ///
    /// It submits the copies itself. In the encoder of the frame they would come too late for another viewport, which can
    /// submit first and draws from the same buffers.
    pub fn update(&self) -> SharedGroups {
        // So that no thread submits or binds between the steps of another
        let _alone = self.updating.lock();
        let grass = self.grass.get().and_then(Option::as_ref);
        let pools = [Some(&self.instances), grass, Some(&self.materials), Some(&self.bones)];
        let changed: Vec<_> = pools.into_iter().flatten().filter(|pool| pool.has_changes()).collect();
        if !changed.is_empty() {
            let label = Some("update of the pools");
            let mut encoder = self.gpu.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label });
            for pool in changed {
                pool.update(&mut encoder);
            }
            self.gpu.submit("updating the scene buffers", encoder.finish());
        }
        let texture_version = self.textures.update();
        SharedGroups {
            instances: self.instances.bind_group(&self.instance_layout),
            grass: grass.map(|grass| grass.bind_group(&self.instance_layout)),
            textures: self.textures.texture_group(),
            cubes_and_volumes: self.textures.cube_and_volume_group(),
            materials: self.materials.bind_group(&self.material_layout),
            samplers: self.samplers.bind_group.clone(),
            bones: self.bones.bind_group(&self.bone_layout),
            texture_version,
        }
    }
}

fn pool(gpu: &Arc<Gpu>, label: &str, size: u64) -> Result<Arc<BufferPool>, OutOfMemory> {
    let limits = gpu.device.limits();
    let size = size.min(limits.max_storage_buffer_binding_size).min(limits.max_buffer_size);
    BufferPool::new(gpu, label, size, BufferUsages::STORAGE)
}

fn storage(visibility: ShaderStages) -> BindGroupLayoutEntry {
    BindGroupLayoutEntry {
        binding: 0,
        visibility,
        ty: BindingType::Buffer {
            ty: BufferBindingType::Storage { read_only: true },
            has_dynamic_offset: false,
            min_binding_size: None,
        },
        count: None,
    }
}
