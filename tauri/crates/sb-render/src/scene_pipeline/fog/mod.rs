//! Build volumetric light before the scene, just after the shadow atlas. Both kinds of fog
//! composite over the opaque scene using the depth copied before the transparent draws.
use std::sync::Arc;

use wgpu::BindingResource::{Sampler, TextureView};
use wgpu::{
    BindGroupLayout, BindingType, BlendComponent, BlendFactor, BlendOperation, BlendState, Buffer, BufferUsages,
    Extent3d, ShaderStages, StorageTextureAccess, TextureDimension, TextureFormat, TextureSampleType, TextureUsages,
    TextureViewDimension,
};

use super::post::gpu::{bindings, layout, sampler, Screen, Uniform, LINEAR, UNIFORM};
use super::{
    create_buffer, Frame, PipelineError, Record, SceneDraw, SceneParams, ScenePass, ViewLayout, ViewTextures,
    POST_FORMAT,
};
use crate::gpu_core::{ComputePass, Constants, ShaderKey};
use crate::scene_core::{RenderScene, SceneResources};

mod params;
#[cfg(test)]
mod parity_tests;

const DEPTH: BindingType = BindingType::Texture {
    sample_type: TextureSampleType::Depth,
    view_dimension: TextureViewDimension::D2,
    multisampled: false,
};
const VOLUME: BindingType = BindingType::Texture {
    sample_type: TextureSampleType::Float { filterable: true },
    view_dimension: TextureViewDimension::D3,
    multisampled: false,
};
const OUTPUT: BindingType = BindingType::StorageTexture {
    access: StorageTextureAccess::WriteOnly,
    format: TextureFormat::Rgba16Float,
    view_dimension: TextureViewDimension::D3,
};

// RGB is scattered light, alpha is the amount of transmitted light.
const BLEND: BlendState = BlendState {
    color: BlendComponent {
        src_factor: BlendFactor::One,
        dst_factor: BlendFactor::SrcAlpha,
        operation: BlendOperation::Add,
    },
    alpha: BlendComponent {
        src_factor: BlendFactor::Zero,
        dst_factor: BlendFactor::One,
        operation: BlendOperation::Add,
    },
};

pub struct Fog {
    resources: Arc<SceneResources>,
    layout: BindGroupLayout,
    build: ComputePass,
    scene: Buffer,
    shadow: wgpu::TextureView,
    empty: wgpu::TextureView,
    volume: Option<wgpu::TextureView>,
    linear: wgpu::Sampler,
    fill: Uniform<14>,
    settings: Option<params::Volume>,
    composite: Screen,
    haze: Uniform<2>,
    distance: Option<[[f32; 4]; 2]>,
    draw_distance: Screen,
}

impl Fog {
    pub fn new(resources: &Arc<SceneResources>, view: &ViewLayout) -> Result<Self, PipelineError> {
        let layout = layout(resources, "fog build", &[UNIFORM, UNIFORM, DEPTH, OUTPUT], ShaderStages::COMPUTE);
        let build = ComputePass::new(
            &resources.pipelines,
            &ShaderKey::new("FogBuild"),
            &Constants::default(),
            &[&layout, resources.material_layout()],
        )?;
        let composite = Screen::blended(
            resources,
            "VolumetricFog",
            &[UNIFORM, UNIFORM, DEPTH, VOLUME, LINEAR],
            POST_FORMAT,
            BLEND,
        )?;
        let draw_distance = Screen::blended(resources, "DistanceFog", &[UNIFORM, UNIFORM, DEPTH], POST_FORMAT, BLEND)?;
        Ok(Self {
            resources: resources.clone(),
            layout,
            build,
            composite,
            draw_distance,
            scene: create_buffer(&resources.gpu, "fog scene", SceneParams::SIZE, BufferUsages::UNIFORM)?,
            shadow: view.no_depth.clone(),
            empty: view.no_depth.clone(),
            volume: None,
            linear: sampler(resources),
            fill: Uniform::new(resources, "volumetric fog")?,
            settings: None,
            haze: Uniform::new(resources, "distance fog")?,
            distance: None,
        })
    }

    fn texture(&mut self, size: Extent3d) -> Option<&wgpu::TextureView> {
        if self.volume.as_ref().is_none_or(|v| v.texture().size() != size) {
            self.volume = self
                .resources
                .gpu
                .create_texture(&wgpu::TextureDescriptor {
                    label: Some("volumetric fog"),
                    size,
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: TextureDimension::D3,
                    format: TextureFormat::Rgba16Float,
                    usage: TextureUsages::STORAGE_BINDING | TextureUsages::TEXTURE_BINDING,
                    view_formats: &[],
                    texture_binding_view_dimension: None,
                })
                .map(|texture| texture.create_view(&Default::default()));
        }
        self.volume.as_ref()
    }
}

impl ScenePass for Fog {
    fn name(&self) -> &'static str {
        "Fog"
    }

    fn prepare(&mut self, frame: &mut Frame, _scene: &RenderScene, textures: &mut ViewTextures) {
        self.distance = None;
        self.settings = None;
        self.shadow = self.empty.clone();
        if frame.features.post_effects && !frame.is_orthographic {
            self.distance = params::distance(frame);
            if let Some(volume) = params::Volume::of(frame) {
                let Some(image) = self.texture(volume.size) else { return };
                if frame.input.settings.Viewport_Post_Fog_Transparents {
                    textures.fog_volume = Some(image.clone());
                    volume.publish(frame);
                }
                self.shadow = textures.shadow_map.as_ref().unwrap_or(&self.empty).clone();
                self.settings = Some(volume);
                return;
            }
        }
        self.volume = None;
    }

    fn report(&self, _frame: &Frame, look: &mut super::FrameLook) {
        if self.settings.is_some() {
            look.fog = Some("Volumetric Fog");
        } else if self.distance.is_some() {
            look.fog = Some("Distance Fog");
        }
    }

    fn before_scene(&mut self, draw: &mut SceneDraw) {
        if self.settings.is_none() && self.distance.is_none() {
            return;
        }
        let resources = draw.resources;
        resources.gpu.queue.write_buffer(&self.scene, 0, &draw.frame.params.to_bytes());
        let (Some(config), Some(volume)) = (&self.settings, &self.volume) else { return };
        let group = bindings(
            resources,
            "fog build",
            &self.layout,
            &[
                self.scene.as_entire_binding(),
                self.fill.set(resources, config.rows()),
                TextureView(&self.shadow),
                TextureView(volume),
            ],
        );
        let mut pass = draw
            .encoder
            .begin_compute_pass(&wgpu::ComputePassDescriptor { label: Some("volumetric fog"), timestamp_writes: None });
        self.build.dispatch(&mut pass, &[&group, &draw.groups.materials], [config.size.width, config.size.height, 1]);
    }

    fn after_opaque(&mut self, draw: &mut SceneDraw) {
        let resources = draw.resources;
        let Some(depth) = draw.target.depth_copy() else { return };
        if let Some(config) = self.distance {
            self.draw_distance.draw(
                draw.encoder,
                resources,
                &[self.scene.as_entire_binding(), self.haze.set(resources, config), TextureView(depth)],
                draw.target.color(),
            );
        }
        if let Some(volume) = &self.volume {
            self.composite.draw(
                draw.encoder,
                resources,
                &[
                    self.scene.as_entire_binding(),
                    self.fill.binding(),
                    TextureView(depth),
                    TextureView(volume),
                    Sampler(&self.linear),
                ],
                draw.target.color(),
            );
        }
    }
}
