use sb_io::{Matrix4x4, Vector3, Vector4};
use wgpu::{BindingResource, TextureFormat, TextureUsages, TextureView};

use super::{floats, half, three, REFERENCE_HEIGHT};
use crate::scene_core::SceneResources;
use crate::scene_pipeline::{
    create_texture, record, Addition, Frame, FullScreenPass, PipelineError, PostDraw, PostPass, Slot, Ssao, StepParams,
    POST_FORMAT,
};

record! {
    /// `ambientOcclusionParams` of `AmbientOcclusion.wgsl`
    pub struct AmbientOcclusionParams {
        clip_to_world: Matrix4x4,
        depth_parts: Vector4,
        eye: [f32; 3],
        step: u32,
        reach: f32,
        kernel_min: f32,
        kernel_max: f32,
        kernel_base_distance: f32,
        scale: f32,
        offset: f32,
        strength: f32,
        reject_rate: f32,
        fade_start: f32,
        fade_range: f32,
        last_depth: f32,
        uses_normals: u32,
        size: [f32; 2],
        pixel_length: f32,
        _rest: f32,
    }
}

/// The steps in their order. Each is the number of `AmbientOcclusion.wgsl`.
const STEPS: usize = 5;
const DEPTH_STEP: usize = 0;
const COMPOSITE_STEP: usize = 4;

const HALF_DEPTH_FORMAT: TextureFormat = TextureFormat::R32Float;
const VISIBILITY_FORMAT: TextureFormat = TextureFormat::R16Float;

/// Takes away light from around where the scene nearby covers it. The sun is left alone.
pub struct AmbientOcclusion {
    depth: FullScreenPass,
    visibility: FullScreenPass,
    composite: FullScreenPass,
    params: StepParams,
    textures: Option<Textures>,
}

/// Of half the size
struct Textures {
    size: [u32; 2],
    depth: TextureView,
    /// The blurs go from the first to the second and back
    visibility: [TextureView; 2],
}

impl AmbientOcclusion {
    pub fn new(resources: &SceneResources) -> Result<Self, PipelineError> {
        let slots = [Slot::Params, Slot::Pixels, Slot::Pixels, Slot::Pixels, Slot::Pixels, Slot::Pixels, Slot::Pixels];
        let pass = |format| FullScreenPass::new(resources, "AmbientOcclusion", &slots, format);
        Ok(Self {
            depth: pass(HALF_DEPTH_FORMAT)?,
            visibility: pass(VISIBILITY_FORMAT)?,
            composite: pass(POST_FORMAT)?,
            params: StepParams::new(&resources.gpu, "params of the ambient occlusion", STEPS)?,
            textures: None,
        })
    }

    /// False without memory for them
    fn resize(&mut self, resources: &SceneResources, size: [u32; 2]) -> bool {
        if self.textures.as_ref().is_some_and(|textures| textures.size == size) {
            return true;
        }
        self.textures = None;
        let make = |label, format| {
            let usage = TextureUsages::RENDER_ATTACHMENT | TextureUsages::TEXTURE_BINDING;
            create_texture(&resources.gpu, label, size, format, usage)
        };
        let visibility = || make("ambient occlusion", VISIBILITY_FORMAT);
        let depth = make("depth of the ambient occlusion", HALF_DEPTH_FORMAT);
        let textures = depth.zip(visibility().zip(visibility()));
        self.textures = textures.map(|(depth, (a, b))| Textures { size, depth, visibility: [a, b] });
        self.textures.is_some()
    }
}

fn params(frame: &Frame) -> AmbientOcclusionParams {
    let ssao = frame.lighting.map_or_else(Ssao::default, |lighting| lighting.post_effects.ssao);
    let height = frame.size[1] as f32;
    let (view, projection) = (&frame.params.view, &frame.params.projection);
    let mut eye = frame.params.eye_position.xyz();
    if frame.is_orthographic {
        // Far behind, so that all of the view is looked at from the front
        let forward = Vector3::new(view.m13, view.m23, view.m33);
        if forward.length_squared() > 1e-8 {
            eye -= forward.normalize() * 1e6;
        }
    }
    AmbientOcclusionParams {
        clip_to_world: frame.clip_to_world(),
        depth_parts: frame.depth_parts(),
        eye: three(eye),
        step: 0,
        reach: ssao.sample_offset.max(0.0) * height / REFERENCE_HEIGHT,
        kernel_min: ssao.kernel_min.max(0.0),
        kernel_max: ssao.kernel_max.max(ssao.kernel_min),
        kernel_base_distance: ssao.kernel_base_distance.max(1e-3),
        scale: ssao.scale,
        offset: ssao.offset,
        strength: frame.input.settings.Viewport_Post_Ssao_Strength.max(0.0),
        reject_rate: ssao.depth_reject_rate.max(1e-3),
        fade_start: ssao.depth_fade_start,
        fade_range: ssao.depth_fade_range.max(1e-3),
        last_depth: ssao.precision_depth,
        uses_normals: ssao.use_normal.into(),
        size: floats(frame.size),
        pixel_length: 2.0 / (projection.m22.abs().max(1e-6) * height),
        _rest: 0.0,
    }
}

impl PostPass for AmbientOcclusion {
    fn name(&self) -> &'static str {
        "SSAO"
    }

    fn is_active(&self, frame: &Frame) -> bool {
        frame.input.settings.Viewport_Post_Ssao
    }

    fn run(&mut self, draw: &mut PostDraw) -> Option<Addition> {
        let destination = draw.destination?;
        if !self.resize(draw.resources, half(draw.frame.size)) {
            draw.pass_on();
            return None;
        }
        let Textures { depth, visibility: [first, second], .. } = self.textures.as_ref()?;
        let params = params(draw.frame);
        let scene_depth = draw.depth().clone();
        // What a step draws to, and what the one before made. Before there is any, something else is bound.
        let steps = [
            (&self.depth, depth, &scene_depth),
            (&self.visibility, first, &scene_depth),
            (&self.visibility, second, first),
            (&self.visibility, first, second),
            (&self.composite, destination, first),
        ];
        debug_assert_eq!(steps.len() - 1, COMPOSITE_STEP);
        for (step, (pass, target, visibility)) in steps.into_iter().enumerate() {
            let gpu = &draw.resources.gpu;
            let params = AmbientOcclusionParams { step: step as u32, ..params };
            let views = [
                &scene_depth,
                if step == DEPTH_STEP { &scene_depth } else { depth },
                visibility,
                draw.target.surface(),
                draw.target.indirect(),
                draw.source,
            ];
            let mut bound = vec![self.params.write(gpu, step, &params)];
            bound.extend(views.map(BindingResource::TextureView));
            pass.draw(draw.encoder, gpu, &bound, target);
        }
        draw.found.occlusion = Some(first.clone());
        None
    }
}
