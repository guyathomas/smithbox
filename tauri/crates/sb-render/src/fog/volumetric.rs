use std::sync::Arc;

use sb_io::{Vector3, Vector4};
use wgpu::{BindGroup, BindGroupLayout, ShaderStages, TextureFormat, TextureUsages, TextureView};

use super::Overlay;
use crate::gpu_core::{ComputePass, Constants, Gpu, ShaderKey};
use crate::scene_core::{RenderScene, SceneResources};
use crate::scene_pipeline::{
    bind, record, smooth_sampler, Frame, FrameLook, LightingBuffer, LightingProfile, PipelineError, SceneDraw,
    ScenePass, Slot, StepParams, ViewGroup, ViewLayout, ViewTextures,
};

const FORMAT: TextureFormat = TextureFormat::Rgba16Float;

record! {
    /// As `fogVolumeParams` in `VolumetricFogBuild.wgsl`, which says what they mean
    pub struct FogVolumeParams {
        volume: [u32; 4],
        start: Vector4,
    }
}

/// The fog that a map has everywhere, thicker near the ground.
///
/// It is found for the cells of a volume that is as wide and high as the view, before the scene is drawn. Then each pixel takes the fog in
/// front of it from there. Behind the volume there can be more of it, which is found for each pixel. All but the size of the volume is in
/// the fields of [`SceneParams`](crate::scene_pipeline::SceneParams) that begin with `fog`.
///
/// Add it after the passes for the shadows and the light clusters, which it uses.
pub struct VolumetricFog {
    layout: Arc<ViewLayout>,
    /// The view without the volume, which is written to
    view: ViewGroup,
    own_layout: BindGroupLayout,
    nothing: BindGroup,
    build: ComputePass,
    buffer: StepParams,
    overlay: Overlay,
    sampler: BindGroup,
    volume: Option<TextureView>,
    /// The size of the last one there was no memory for, which isn't tried again
    too_large: Option<[u32; 3]>,
    /// Of this frame, if it has any fog
    params: Option<FogVolumeParams>,
    is_built: bool,
}

impl VolumetricFog {
    const MAX_SIZE: i32 = 256;
    const MAX_SLICES: i32 = 128;
    const MAX_STEPS: i32 = 16;

    /// `lighting` is that of the [pipeline](crate::scene_pipeline::ScenePipeline::lighting)
    pub fn new(
        resources: &SceneResources,
        layout: &Arc<ViewLayout>,
        lighting: &LightingBuffer,
    ) -> Result<Self, PipelineError> {
        let (gpu, pipelines) = (&resources.gpu, &resources.pipelines);
        let volume = wgpu::BindGroupLayoutEntry {
            binding: 1,
            visibility: ShaderStages::COMPUTE,
            ty: wgpu::BindingType::StorageTexture {
                access: wgpu::StorageTextureAccess::WriteOnly,
                format: FORMAT,
                view_dimension: wgpu::TextureViewDimension::D3,
            },
            count: None,
        };
        let own_layout = pipelines.layout("fog volume", &[Slot::Params.entry(0, ShaderStages::COMPUTE), volume]);
        // The groups that are between those of the view and the materials
        let empty = pipelines.layout("nothing", &[]);
        let layouts = [layout.layout(), &own_layout, &empty, &empty, resources.material_layout()];
        let shader = ShaderKey::new("VolumetricFogBuild");
        let sampler_layout = pipelines.layout("fog", &[Slot::Sampler.entry(0, ShaderStages::FRAGMENT)]);
        let sampler = wgpu::BindingResource::Sampler(&smooth_sampler(gpu));
        Ok(Self {
            view: ViewGroup::new(layout, lighting)?,
            build: ComputePass::new(pipelines, &shader, &Constants::default(), &layouts)?,
            buffer: StepParams::new(gpu, "params of the fog volume", 1)?,
            overlay: Overlay::new(resources, layout, "VolumetricFog", &sampler_layout)?,
            sampler: bind(gpu, "fog", &sampler_layout, &[sampler]),
            nothing: bind(gpu, "nothing", &empty, &[]),
            layout: layout.clone(),
            own_layout,
            volume: None,
            too_large: None,
            params: None,
            is_built: false,
        })
    }

    fn volume(&mut self, gpu: &Gpu, size: [u32; 3]) -> Option<&TextureView> {
        let [width, height, depth] = size;
        let size_of = |view: &TextureView| view.texture().size();
        let wanted = wgpu::Extent3d { width, height, depth_or_array_layers: depth };
        if self.volume.as_ref().is_none_or(|volume| size_of(volume) != wanted) && self.too_large != Some(size) {
            // First, so that there is room for the next
            self.volume = None;
            let texture = gpu.create_texture(&wgpu::TextureDescriptor {
                label: Some("volume of the fog"),
                size: wanted,
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D3,
                format: FORMAT,
                usage: TextureUsages::STORAGE_BINDING | TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_SRC,
                view_formats: &[],
                texture_binding_view_dimension: None,
            });
            if texture.is_none() {
                gpu.report("There is no memory for the volume of the fog".to_owned());
            }
            self.too_large = texture.is_none().then_some(size);
            self.volume = texture.map(|texture| texture.create_view(&Default::default()));
        }
        self.volume.as_ref()
    }
}

/// A colour with its intensity in the last number, in the light of a view
pub(super) fn light(color: Vector4, exposure: f32) -> Vector3 {
    (Vector3::new(color.x, color.y, color.z) * color.w * exposure).max(Vector3::ZERO)
}

/// Fills the fields for the fog, but for the one that says whether transparent models take it
fn fill(frame: &mut Frame) -> Option<FogVolumeParams> {
    let settings = frame.input.settings;
    let lighting = frame
        .lighting
        .filter(|_| frame.features.post_effects && settings.Viewport_Post_Volumetric_Fog && !frame.is_orthographic)?;
    let fog = &lighting.post_effects.volumetric_fog;
    if !fog.is_enabled {
        return None;
    }
    let exposure = lighting.exposure * settings.Viewport_Map_Lighting_Exposure_Scale;
    let switch = |is_on: bool| if is_on { 1.0 } else { 0.0 };

    // Its cells are about square on the screen
    let projection = &frame.projection;
    let aspect = if projection.m11.abs() > 1e-6 { (projection.m22 / projection.m11).abs() } else { 1.0 };
    let width = fog.volume_width.clamp(8, VolumetricFog::MAX_SIZE);
    let height = (width as f32 / aspect.max(1e-3)).round_ties_even() as i32;
    let volume = [
        width,
        height.clamp(4, VolumetricFog::MAX_SIZE),
        fog.volume_depth.clamp(4, VolumetricFog::MAX_SLICES),
        fog.sample_count.clamp(1, VolumetricFog::MAX_STEPS),
    ]
    .map(|number| number as u32);

    let near = fog.near_depth.max(0.01);
    let far = fog.far_depth.max(near * 1.01);
    let absorption = (fog.absorption_scale.x + fog.absorption_scale.y + fog.absorption_scale.z) / 3.0;
    let density = LightingProfile::of(frame.input.game).fog_density_scale
        * settings.Viewport_Post_Fog_Density_Scale.max(0.0)
        / fog.game_scale.max(1e-3);
    let params = &mut frame.params;
    params.fog_near = near;
    params.fog_log_ratio = (far / near).ln();
    params.fog_slices = volume[2] as f32;
    let end = if fog.enable_analytical_fog { fog.fog_end_depth.max(far) } else { 0.0 };
    params.fog_range = Vector4::new(far, end, frame.size[0] as f32, frame.size[1] as f32);
    params.fog_density = Vector4::new(
        fog.fixed_density.max(0.0) * density,
        fog.height_fog_density_scale.max(0.0) * density,
        fog.height_fog_distribution,
        fog.height_fog_offset,
    );
    params.fog_extinction = Vector4::new(absorption.max(0.0), 0.0, 0.0, 0.0);
    params.fog_sky = light(fog.sky_color, exposure).extend(fog.sky_height_atten);
    params.fog_direct = light(fog.direct_color, exposure).extend(fog.dir_height_atten);
    params.fog_opposite = light(fog.opposite_color, exposure).extend(fog.scattering_g.clamp(-0.95, 0.95));
    params.fog_sun = frame.sun.direction.extend(switch(settings.Viewport_Post_Fog_Shadows));

    let lamps = switch(settings.Viewport_Post_Fog_Local_Lights) * fog.local_light_scale;
    let start = Vector4::new(fog.sky_start_distance, fog.dir_start_distance, lamps, fog.local_light_dist_scale);
    Some(FogVolumeParams { volume, start })
}

impl ScenePass for VolumetricFog {
    fn name(&self) -> &'static str {
        "volumetric fog"
    }

    fn prepare(&mut self, frame: &mut Frame, _scene: &RenderScene, textures: &mut ViewTextures) {
        self.params = fill(frame);
        let Some(params) = &self.params else { return };
        let [width, height, depth, _] = params.volume;
        let layout = self.layout.clone();
        let Some(volume) = self.volume(layout.gpu(), [width, height, depth]).cloned() else {
            self.params = None;
            return;
        };
        self.view.with(&layout, textures);
        textures.fog_volume = Some(volume);
        frame.params.fog_volume_texture = frame.input.settings.Viewport_Post_Fog_Transparents.into();
    }

    fn before_scene(&mut self, draw: &mut SceneDraw) {
        let Some((params, volume)) = self.params.take().zip(self.volume.as_ref()) else { return };
        let gpu = &draw.resources.gpu;
        self.view.write(gpu, &draw.frame.params);
        let bound = [self.buffer.write(gpu, 0, &params), wgpu::BindingResource::TextureView(volume)];
        let own = bind(gpu, "fog volume", &self.own_layout, &bound);
        let label = Some("volume of the fog");
        let mut pass = draw.encoder.begin_compute_pass(&wgpu::ComputePassDescriptor { label, timestamp_writes: None });
        let groups = [self.view.group(), &own, &self.nothing, &self.nothing, &draw.groups.materials];
        let [width, height, ..] = params.volume;
        self.build.dispatch(&mut pass, &groups, [width, height, 1]);
        self.is_built = true;
    }

    fn after_opaque(&mut self, draw: &mut SceneDraw) {
        if std::mem::take(&mut self.is_built) {
            self.overlay.draw(draw, &self.sampler);
        }
    }

    fn report(&self, _frame: &Frame, look: &mut FrameLook) {
        look.fog = self.params.as_ref().map(|_| "Volumetric Fog").or(look.fog);
    }
}
