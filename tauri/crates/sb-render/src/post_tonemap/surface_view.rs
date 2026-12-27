use wgpu::{BindingResource, Buffer, BufferUsages};

use crate::scene_core::SceneResources;
use crate::scene_pipeline::{
    create_buffer, record, Addition, Frame, FullScreenPass, PipelineError, PostDraw, PostPass, Record, Slot,
    POST_FORMAT,
};

/// The numbers are those of the setting, and of `SurfaceView.wgsl`
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u32)]
enum View {
    Normals = 1,
    Roughness = 2,
    Specular = 3,
    Indirect = 4,
    Occlusion = 5,
    Reflection = 6,
    ScreenReflections = 7,
    Glow = 8,
}

impl View {
    fn of(frame: &Frame) -> Option<Self> {
        let settings = frame.input.settings;
        // Textures are shown as normals
        if settings.Viewport_Texturing_Mode == 1 {
            return Some(Self::Normals);
        }
        let views = [
            Self::Normals,
            Self::Roughness,
            Self::Specular,
            Self::Indirect,
            Self::Occlusion,
            Self::Reflection,
            Self::ScreenReflections,
            Self::Glow,
        ];
        let chosen = settings.Viewport_Post_Surface_View;
        views.into_iter().find(|&view| frame.features.post_effects && view as i32 == chosen)
    }

    /// It is light, which gets the exposure and curve of the scene
    fn is_light(self) -> bool {
        matches!(self, Self::Indirect | Self::Reflection | Self::ScreenReflections | Self::Glow)
    }
}

record! {
    /// `surfaceViewParams` of `SurfaceView.wgsl`
    pub struct SurfaceViewParams {
        view: u32,
        /// How many pixels are drawn of each of the texture along a side. 0 without a texture.
        scale: u32,
        _rest: [u32; 2],
    }
}

/// Shows what the effects know of the surfaces in place of the picture
pub struct SurfaceView {
    pass: FullScreenPass,
    params: Buffer,
}

impl SurfaceView {
    pub fn new(resources: &SceneResources) -> Result<Self, PipelineError> {
        let gpu = &resources.gpu;
        Ok(Self {
            pass: FullScreenPass::new(resources, "SurfaceView", &[Slot::Params, Slot::Pixels], POST_FORMAT)?,
            params: create_buffer(gpu, "params of the surface view", SurfaceViewParams::SIZE, BufferUsages::UNIFORM)?,
        })
    }
}

impl PostPass for SurfaceView {
    fn name(&self) -> &'static str {
        "Surface View"
    }

    fn is_debug_view(&self) -> bool {
        true
    }

    fn is_active(&self, frame: &Frame) -> bool {
        View::of(frame).is_some()
    }

    fn run(&mut self, draw: &mut PostDraw) -> Option<Addition> {
        let view = View::of(draw.frame)?;
        let target = draw.target;
        let (shown, scale) = match view {
            View::Normals | View::Roughness | View::Specular => (Some(target.surface()), 1),
            View::Indirect => (Some(target.indirect()), 1),
            View::Reflection => (Some(target.reflection()), 1),
            View::Glow => (Some(target.glow()), 1),
            View::Occlusion => (draw.found.occlusion.as_ref(), 2),
            View::ScreenReflections => (draw.found.reflections.as_ref(), 2),
        };
        let params = SurfaceViewParams { view: view as u32, scale: shown.map_or(0, |_| scale), _rest: [0; 2] };
        let gpu = &draw.resources.gpu;
        gpu.queue.write_buffer(&self.params, 0, &params.to_bytes());
        let shown = shown.unwrap_or(target.surface());
        let bound = [self.params.as_entire_binding(), BindingResource::TextureView(shown)];
        self.pass.draw(draw.encoder, gpu, &bound, draw.destination?);
        draw.found.is_display = !view.is_light();
        None
    }
}
