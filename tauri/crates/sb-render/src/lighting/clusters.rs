use std::sync::Arc;

use sb_io::{Matrix4x4, Vector3, Vector4};
use wgpu::{
    BindGroup, BindGroupLayout, BindGroupLayoutEntry, BindingType, Buffer, BufferBindingType, BufferUsages,
    ShaderStages,
};

use crate::gpu_core::{ComputePass, Constants, OutOfMemory, ShaderKey};
use crate::scene_core::{RenderScene, SceneResources};
use crate::scene_pipeline::{
    create_buffer, record, Frame, PipelineError, Record, SceneDraw, SceneParams, ScenePass, ViewTextures,
};

/// The light clusters of one view: it is cut into tiles and slices of depth, and each part lists the lights and light volumes of the map
/// that may reach it. A shader then goes through those of its pixel and not through all.
///
/// The picture is the same as without. An orthographic view has none, and a part with too many has no list, so shaders go through the
/// whole tables there. `Viewport_Light_Clusters` switches it off.
pub struct LightClusters {
    resources: Arc<SceneResources>,
    pass: ComputePass,
    layout: BindGroupLayout,
    /// Made when a map first has lights
    grid: Option<Grid>,
    params: Option<ClusterParams>,
}

struct Grid {
    params: Buffer,
    clusters: Buffer,
    group: BindGroup,
}

record! {
    /// `clusterParams` in `LightClusterBuild.wgsl`
    pub struct ClusterParams {
        pub clip_to_world: Matrix4x4,
        /// The w of the clip space of a point is its dot product with this
        pub clip_w: Vector4,
        pub eye: Vector4,
        pub depth: Vector4,
        /// The first entry and the number of the lights, then of the volumes
        pub tables: [u32; 4],
    }
}

impl ClusterParams {
    /// `None` if there is nothing to list, or if the view has no depth
    pub(super) fn new(params: &SceneParams) -> Option<Self> {
        if params.map_light_count == 0 && params.irradiance_volume_count == 0 {
            return None;
        }
        let world_to_clip = params.view * params.projection;
        let m = &world_to_clip;
        Some(Self {
            clip_to_world: m.invert()?,
            clip_w: Vector4::new(m.m14, m.m24, m.m34, m.m44),
            eye: Vector3::ZERO.transform(&params.view.invert()?).extend(1.0),
            depth: LightClusters::depth(),
            tables: [
                params.map_light_start,
                params.map_light_count,
                params.irradiance_volume_start,
                params.irradiance_volume_count,
            ],
        })
    }
}

impl LightClusters {
    pub(super) const TILES: [u32; 3] = [16, 9, 24];
    pub(super) const COUNT: u32 = Self::TILES[0] * Self::TILES[1] * Self::TILES[2];
    pub(super) const MAX_LIGHTS: u32 = 128;
    pub(super) const MAX_VOLUMES: u32 = 32;
    /// Rows of 16 bytes for each: a header, then eight numbers in a row
    pub(super) const STRIDE: u32 = 1 + Self::MAX_LIGHTS / 8 + Self::MAX_VOLUMES / 8;
    const SIZE: u64 = Self::COUNT as u64 * Self::STRIDE as u64 * 16;

    /// The depth at which the first slice ends, roughly. It also has all that is nearer.
    const NEAR: f32 = 1.0;
    /// Where the last slice begins, which has all that is farther
    const FAR: f32 = 4000.0;
    const LAST_SLICE_END: f32 = 100_000.0;

    pub fn new(resources: &Arc<SceneResources>) -> Result<Self, PipelineError> {
        let entry = |binding, ty| BindGroupLayoutEntry {
            binding,
            visibility: ShaderStages::COMPUTE,
            ty: BindingType::Buffer { ty, has_dynamic_offset: false, min_binding_size: None },
            count: None,
        };
        let storage = BufferBindingType::Storage { read_only: false };
        let entries = [entry(0, BufferBindingType::Uniform), entry(1, storage)];
        let layout = resources.pipelines.layout("light clusters", &entries);
        let layouts = [&layout, resources.material_layout()];
        let shader = ShaderKey::new("LightClusterBuild");
        let pass = ComputePass::new(&resources.pipelines, &shader, &Constants::default(), &layouts)?;
        Ok(Self { resources: resources.clone(), pass, layout, grid: None, params: None })
    }

    fn make_grid(&self) -> Result<Grid, OutOfMemory> {
        let gpu = &self.resources.gpu;
        let params = create_buffer(gpu, "params of the light clusters", ClusterParams::SIZE, BufferUsages::UNIFORM)?;
        let clusters =
            create_buffer(gpu, "light clusters", Self::SIZE, BufferUsages::STORAGE | BufferUsages::COPY_SRC)?;
        let entries = [(0, &params), (1, &clusters)]
            .map(|(binding, buffer)| wgpu::BindGroupEntry { binding, resource: buffer.as_entire_binding() });
        let group = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("light clusters"),
            layout: &self.layout,
            entries: &entries,
        });
        Ok(Grid { params, clusters, group })
    }

    /// See [`SceneParams::light_cluster_depth`]
    fn depth() -> Vector4 {
        let slices = (Self::TILES[2] - 1) as f32 / (Self::FAR / Self::NEAR).log2();
        Vector4::new(Self::NEAR, slices, Self::LAST_SLICE_END, 0.0)
    }
}

impl ScenePass for LightClusters {
    fn name(&self) -> &'static str {
        "light clusters"
    }

    fn prepare(&mut self, frame: &mut Frame, _scene: &RenderScene, textures: &mut ViewTextures) {
        frame.params.light_cluster_depth = Self::depth();
        let is_wanted = frame.input.settings.Viewport_Light_Clusters && !frame.is_orthographic;
        self.params = ClusterParams::new(&frame.params).filter(|_| is_wanted);
        if self.params.is_some() && self.grid.is_none() {
            let grid = self.make_grid();
            self.grid = grid.map_err(|error| self.resources.gpu.report(error.to_string())).ok();
        }
        let Some(grid) = self.grid.as_ref().filter(|_| self.params.is_some()) else {
            self.params = None;
            return;
        };
        frame.params.light_clusters_built = 1;
        textures.light_clusters = Some(grid.clusters.clone());
    }

    fn before_scene(&mut self, draw: &mut SceneDraw) {
        let Some((params, grid)) = self.params.take().zip(self.grid.as_ref()) else { return };
        draw.resources.gpu.queue.write_buffer(&grid.params, 0, &params.to_bytes());
        let label = Some("light clusters");
        let mut pass = draw.encoder.begin_compute_pass(&wgpu::ComputePassDescriptor { label, timestamp_writes: None });
        self.pass.dispatch(&mut pass, &[&grid.group, &draw.groups.materials], [Self::COUNT, 1, 1]);
    }
}
