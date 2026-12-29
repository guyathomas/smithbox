//! Replacement views of the opaque surface attachments. Values which are already display colours
//! are squared on output and only the square root is taken on presentation.
use wgpu::BindingResource;

use super::super::{Addition, Frame, PipelineError, PostDraw, PostPass, POST_FORMAT};
use super::gpu::{Screen, Uniform, FETCH, UNIFORM};
use super::screen_space::Inspection;
use crate::scene_core::SceneResources;

fn view(frame: &Frame) -> i32 {
    let settings = frame.input.settings;
    if settings.Viewport_Texturing_Mode == 1 {
        1
    } else if frame.features.post_effects {
        settings.Viewport_Post_Surface_View
    } else {
        0
    }
}

pub fn shows_display_values(frame: &Frame) -> bool {
    !matches!(view(frame), 0 | 4 | 6..=8)
}

pub struct Surface {
    params: Uniform<1>,
    screen: Screen,
    inspection: Inspection,
}

impl Surface {
    pub fn new(resources: &SceneResources, inspection: Inspection) -> Result<Self, PipelineError> {
        let name = "SurfaceView";
        Ok(Self {
            params: Uniform::new(resources, name)?,
            screen: Screen::new(resources, name, &[UNIFORM, FETCH, FETCH, FETCH, FETCH, FETCH, FETCH], POST_FORMAT)?,
            inspection,
        })
    }
}

impl PostPass for Surface {
    fn name(&self) -> &'static str {
        "Surface View"
    }
    fn is_debug_view(&self) -> bool {
        true
    }
    fn is_active(&self, frame: &Frame) -> bool {
        view(frame) != 0
    }
    fn run(&mut self, draw: &mut PostDraw) -> Option<Addition> {
        let scene = draw.target;
        let visibility = self.inspection.visibility.lock();
        let trace = self.inspection.trace.lock();
        let present = |value: &Option<wgpu::TextureView>| if value.is_some() { 1.0 } else { 0.0 };
        let inputs = [
            self.params.set(draw.resources, [[view(draw.frame) as f32, present(&visibility), present(&trace), 0.0]]),
            BindingResource::TextureView(scene.surface()),
            BindingResource::TextureView(scene.indirect()),
            BindingResource::TextureView(visibility.as_ref().unwrap_or(scene.indirect())),
            BindingResource::TextureView(scene.reflection()),
            BindingResource::TextureView(trace.as_ref().unwrap_or(scene.indirect())),
            BindingResource::TextureView(scene.glow()),
        ];
        self.screen.draw(draw.encoder, draw.resources, &inputs, draw.destination?);
        None
    }
}
