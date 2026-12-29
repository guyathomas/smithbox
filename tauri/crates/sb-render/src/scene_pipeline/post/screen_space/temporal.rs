//! Temporal anti-aliasing. Histories belong to a single viewport. Reprojection always
//! uses the steady camera, with the jitter applied when gathering this frame's neighbourhood.
use sb_io::Matrix4x4;
use wgpu::{BindingResource, Sampler};

use super::super::super::{Addition, Frame, PipelineError, PostDraw, PostPass, POST_FORMAT};
use super::super::gpu::{sampler, Screen, Uniform, FETCH, IMAGE, LINEAR, UNIFORM};
use super::{matrix, vector, Targets, DEPTH};
use crate::scene_core::SceneResources;

const NAME: &str = "Taa";

pub struct Temporal {
    screen: Screen,
    sampler: Sampler,
    params: Uniform<14>,
    targets: Targets,
    write: usize,
    previous: Option<Matrix4x4>,
    ran: bool,
}

impl Temporal {
    pub fn new(resources: &SceneResources) -> Result<Self, PipelineError> {
        let types = [UNIFORM, FETCH, IMAGE, LINEAR, DEPTH, DEPTH];
        Ok(Self {
            screen: Screen::outputs(resources, NAME, &types, POST_FORMAT, 2)?,
            sampler: sampler(resources),
            params: Uniform::new(resources, NAME)?,
            targets: Targets::default(),
            write: 0,
            previous: None,
            ran: false,
        })
    }
}

fn params(frame: &Frame, previous: Option<Matrix4x4>, has_depth: bool) -> [[f32; 4]; 14] {
    let config = frame.lighting.map(|l| l.post_effects.anti_alias).unwrap_or_default();
    let original = frame.projection;
    let projection = frame.params.projection;
    let inverse = matrix((frame.params.view * original).invert().unwrap_or(Matrix4x4::IDENTITY));
    let old = matrix(previous.unwrap_or(Matrix4x4::IDENTITY));
    let [dx, dy] = frame.jitter_offset();
    [
        inverse[0],
        inverse[1],
        inverse[2],
        inverse[3],
        old[0],
        old[1],
        old[2],
        old[3],
        [
            config.feedback_weight,
            if previous.is_some() { 1.0 } else { 0.0 },
            config.sharpen_intensity.max(0.0),
            config.sharpen_range_min.abs().max(config.sharpen_range_max.abs()),
        ],
        vector(config.border_depth.extend(0.0)),
        vector(config.cancel_by_depth),
        [projection.m33, projection.m43, projection.m34, 0.0],
        [frame.size[0] as f32, frame.size[1] as f32, 0.0, 0.0],
        [dx, dy, 0.0, if has_depth { 1.0 } else { 0.0 }],
    ]
}

impl PostPass for Temporal {
    fn name(&self) -> &'static str {
        "TAA"
    }

    fn begin_frame(&mut self) {
        if !self.ran {
            self.previous = None;
        }
        self.ran = false;
    }

    fn is_active(&self, frame: &Frame) -> bool {
        let config = frame.lighting.map(|l| l.post_effects.anti_alias).unwrap_or_default();
        frame.input.settings.Viewport_Post_Taa && config.is_enabled && config.kind == 5
    }

    fn needs_jitter(&self) -> bool {
        true
    }

    fn prepare(&mut self, resources: &SceneResources, frame: &Frame) -> bool {
        if self.targets.size != frame.size {
            self.previous = None;
        }
        self.targets.ensure(resources, NAME, frame.size, &[POST_FORMAT; 2])
    }

    fn run(&mut self, draw: &mut PostDraw) -> Option<Addition> {
        let target = draw.target;
        let current_depth = target.depth_copy().unwrap_or(&target.depth);
        let previous_depth = target.previous_depth_copy();
        let history = self.previous.map_or(draw.source, |_| &self.targets.views[self.write ^ 1]);
        let settings = params(draw.frame, self.previous, previous_depth.is_some());
        let inputs = [
            self.params.set(draw.resources, settings),
            BindingResource::TextureView(draw.source),
            BindingResource::TextureView(history),
            BindingResource::Sampler(&self.sampler),
            BindingResource::TextureView(current_depth),
            BindingResource::TextureView(previous_depth.unwrap_or(current_depth)),
        ];
        let outputs = [draw.destination?, &self.targets.views[self.write]];
        self.screen.draw_to(draw.encoder, draw.resources, &inputs, outputs);
        self.write ^= 1;
        self.previous = Some(draw.frame.params.view * draw.frame.projection);
        self.ran = true;
        None
    }
}
