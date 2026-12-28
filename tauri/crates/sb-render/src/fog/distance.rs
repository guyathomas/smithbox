use wgpu::{BindGroupLayout, ShaderStages};

use super::Overlay;
use crate::scene_core::{RenderScene, SceneResources};
use crate::scene_pipeline::{
    bind, record, Frame, FrameLook, PipelineError, SceneDraw, ScenePass, Slot, StepParams, ViewLayout, ViewTextures,
};
use sb_io::Vector4;

record! {
    /// As `distanceFogParams` in `DistanceFog.wgsl`, which says what they mean
    pub struct DistanceFogParams {
        range: Vector4,
        color: Vector4,
    }
}

/// The fog of the older games, over what is opaque
pub struct DistanceFog {
    layout: BindGroupLayout,
    buffer: StepParams,
    overlay: Overlay,
    /// Of this frame, if it has any
    params: Option<DistanceFogParams>,
}

impl DistanceFog {
    pub fn new(resources: &SceneResources, view: &ViewLayout) -> Result<Self, PipelineError> {
        let layout = resources.pipelines.layout("distance fog", &[Slot::Params.entry(0, ShaderStages::FRAGMENT)]);
        Ok(Self {
            buffer: StepParams::new(&resources.gpu, "params of the distance fog", 1)?,
            overlay: Overlay::new(resources, view, "DistanceFog", &layout)?,
            layout,
            params: None,
        })
    }
}

fn params(frame: &Frame) -> Option<DistanceFogParams> {
    let settings = frame.input.settings;
    let lighting = frame
        .lighting
        .filter(|_| frame.features.post_effects && settings.Viewport_Post_Distance_Fog && !frame.is_orthographic)?;
    let fog = &lighting.post_effects.distance_fog;
    if !fog.is_enabled || fog.max_density <= 0.0 {
        return None;
    }
    let exposure = lighting.exposure * settings.Viewport_Map_Lighting_Exposure_Scale;
    let most = fog.max_density.clamp(0.0, 1.0);
    let range = match fog.is_exponential {
        true => Vector4::new(fog.begin, fog.density, most, 1.0),
        false => Vector4::new(fog.begin, fog.end.max(fog.begin + 0.01), most, 0.0),
    };
    Some(DistanceFogParams { range, color: super::volumetric::light(fog.color, exposure).extend(0.0) })
}

impl ScenePass for DistanceFog {
    fn name(&self) -> &'static str {
        "distance fog"
    }

    fn prepare(&mut self, frame: &mut Frame, _scene: &RenderScene, _textures: &mut ViewTextures) {
        self.params = params(frame);
    }

    fn after_opaque(&mut self, draw: &mut SceneDraw) {
        let Some(params) = self.params.take() else { return };
        let gpu = &draw.resources.gpu;
        let group = bind(gpu, "distance fog", &self.layout, &[self.buffer.write(gpu, 0, &params)]);
        self.overlay.draw(draw, &group);
    }

    fn report(&self, _frame: &Frame, look: &mut FrameLook) {
        look.fog = self.params.as_ref().map(|_| "Distance Fog").or(look.fog);
    }
}
