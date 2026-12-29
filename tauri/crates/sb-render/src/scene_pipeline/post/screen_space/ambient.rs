//! SSAO: reconstruct the neighbourhood at half resolution, blur across and down with depth
//! rejection, then subtract the occluded indirect light from the HDR scene.
use sb_io::{Matrix4x4, Vector3};
use wgpu::{BindingResource::TextureView, TextureFormat};

use super::super::super::{Addition, Frame, PipelineError, PostDraw, PostPass, POST_FORMAT};
use super::super::gpu::{Screen, Uniform, FETCH, UNIFORM};
use super::{half, matrix, Inspection, Targets, DEPTH};
use crate::scene_core::SceneResources;

const NAME: &str = "Ssao";
const SCALAR: TextureFormat = TextureFormat::R16Float;
const DISTANCE: TextureFormat = TextureFormat::R32Float;

pub struct Ambient {
    depth: Screen,
    scalar: Screen,
    composite: Screen,
    params: Vec<Uniform<11>>,
    targets: Targets,
    inspection: Inspection,
}

impl Ambient {
    pub fn new(resources: &SceneResources, inspection: &Inspection) -> Result<Self, PipelineError> {
        let types = [UNIFORM, FETCH, FETCH, FETCH, FETCH, FETCH, DEPTH];
        let make = |format| Screen::new(resources, NAME, &types, format);
        Ok(Self {
            depth: make(DISTANCE)?,
            scalar: make(SCALAR)?,
            composite: make(POST_FORMAT)?,
            params: (0..5).map(|_| Uniform::new(resources, NAME)).collect::<Result<_, _>>()?,
            targets: Targets::default(),
            inspection: inspection.clone(),
        })
    }
}

fn params(frame: &Frame) -> [[f32; 4]; 11] {
    let config = frame.lighting.map(|l| l.post_effects.ssao).unwrap_or_default();
    let view = frame.params.view;
    let projection = frame.params.projection;
    let mut eye = frame.params.eye_position.xyz();
    if projection.m34.abs() < 1e-6 {
        let forward = Vector3::new(view.m13, view.m23, view.m33);
        if forward.length_squared() > 1e-8 {
            eye -= forward.normalize() * 1e6;
        }
    }
    let inverse = matrix((view * projection).invert().unwrap_or(Matrix4x4::IDENTITY));
    let offset = config.sample_offset.max(0.0) * frame.size[1] as f32 / 1080.0;
    let min = config.kernel_min.max(0.0);
    let strength = frame.input.settings.Viewport_Post_Ssao_Strength.max(0.0);
    [
        inverse[0],
        inverse[1],
        inverse[2],
        inverse[3],
        [0.0, offset, min, config.kernel_max.max(min)],
        [config.kernel_base_distance.max(1e-3), config.scale, config.offset, config.depth_reject_rate.max(1e-3)],
        [
            config.depth_fade_start,
            config.depth_fade_range,
            config.precision_depth,
            if config.use_normal { 1.0 } else { 0.0 },
        ],
        [projection.m33, projection.m43, projection.m34, 0.0],
        [eye.x, eye.y, eye.z, projection.m22.abs()],
        [frame.size[0] as f32, frame.size[1] as f32, 0.0, 0.0],
        [strength, 0.0, 0.0, 0.0],
    ]
}

impl PostPass for Ambient {
    fn name(&self) -> &'static str {
        "SSAO"
    }

    fn begin_frame(&mut self) {
        *self.inspection.visibility.lock() = None;
    }

    fn is_active(&self, frame: &Frame) -> bool {
        frame.input.settings.Viewport_Post_Ssao
    }

    fn prepare(&mut self, resources: &SceneResources, frame: &Frame) -> bool {
        self.targets.ensure(resources, NAME, half(frame.size), &[DISTANCE, SCALAR, SCALAR])
    }

    fn run(&mut self, draw: &mut PostDraw) -> Option<Addition> {
        let views = &self.targets.views;
        let (depth, a, b) = (&views[0], &views[1], &views[2]);
        let scene = draw.target;
        let dummy = scene.indirect();
        let full = draw.frame.size;
        let small = self.targets.size;
        let steps = [
            (&self.depth, 4, dummy, dummy, depth, small),
            (&self.scalar, 0, dummy, depth, a, small),
            (&self.scalar, 1, a, depth, b, small),
            (&self.scalar, 2, b, depth, a, small),
            (&self.composite, 3, a, depth, draw.destination?, full),
        ];
        let mut data = params(draw.frame);
        for (buffer, (screen, mode, occlusion, distance, output, size)) in self.params.iter().zip(steps) {
            data[4][0] = mode as f32;
            data[9][2] = size[0] as f32;
            data[9][3] = size[1] as f32;
            let inputs = [
                buffer.set(draw.resources, data),
                TextureView(occlusion),
                TextureView(scene.surface()),
                TextureView(scene.indirect()),
                TextureView(draw.source),
                TextureView(distance),
                TextureView(scene.depth_copy().unwrap_or(&scene.depth)),
            ];
            screen.draw(draw.encoder, draw.resources, &inputs, output);
        }
        *self.inspection.visibility.lock() = Some(a.clone());
        None
    }
}
