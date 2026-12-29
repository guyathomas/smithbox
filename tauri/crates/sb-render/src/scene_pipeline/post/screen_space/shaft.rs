//! GPARAM light shafts. The sky is thresholded after metering, then blurred in the
//! direction of the light and added before bloom.
use sb_io::{Matrix4x4, Vector2, Vector3, Vector4};
use std::f32::consts::PI;
use wgpu::{BindingResource, Buffer, Sampler};

use super::super::super::{
    angle_to_direction, Addition, Frame, MapLighting, PipelineError, PostDraw, PostPass, POST_FORMAT,
};
use super::super::exposure;
use super::super::gpu::{sampler, Screen, Uniform, IMAGE, LINEAR, READ, UNIFORM};
use super::{half, matrix, vector, Targets, DEPTH};
use crate::scene_core::SceneResources;

const NAME: &str = "LightShaft";
const MAX_BLUR: usize = 4;

pub struct Shaft {
    screen: Screen,
    sampler: Sampler,
    meter: Buffer,
    params: Vec<Uniform<13>>,
    targets: Targets,
    #[cfg(test)]
    pub(in super::super) camera_axis: Option<Vector3>,
}

impl Shaft {
    pub fn new(resources: &SceneResources, meter: &Buffer) -> Result<Self, PipelineError> {
        let types = [UNIFORM, IMAGE, IMAGE, LINEAR, READ, DEPTH];
        Ok(Self {
            screen: Screen::new(resources, NAME, &types, POST_FORMAT)?,
            sampler: sampler(resources),
            meter: meter.clone(),
            params: (0..MAX_BLUR + 2).map(|_| Uniform::new(resources, NAME)).collect::<Result<_, _>>()?,
            targets: Targets::default(),
            #[cfg(test)]
            camera_axis: None,
        })
    }
}

fn smooth(start: f32, end: f32, value: f32) -> f32 {
    if end <= start {
        return if value >= start { 1.0 } else { 0.0 };
    }
    let t = ((value - start) / (end - start)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn screen(view_projection: &Matrix4x4, world: Vector3) -> (Vector2, bool) {
    let clip = world.extend(1.0).transform(view_projection);
    let w = clip.w.max(1e-6);
    (Vector2::new(clip.x / w * 0.5 + 0.5, 0.5 - clip.y / w * 0.5), clip.w > 1e-6)
}

fn camera_axis(frame: &Frame) -> Vector3 {
    // Visible points have positive clip W. The viewport looks along +Z, but a
    // caller can also supply a perspective projection looking along -Z.
    Vector3::UNIT_Z * frame.params.projection.m34
}

fn params(frame: &Frame, lighting: &MapLighting, direction: Vector3) -> [[f32; 4]; 13] {
    let shaft = lighting.post_effects.light_shaft;
    let view = frame.params.view;
    let projection = frame.params.projection;
    let view_projection = view * projection;
    let eye = frame.params.eye_position.xyz();
    let inverse = matrix(view_projection.invert().unwrap_or(Matrix4x4::IDENTITY));
    let travel = if shaft.enable_ref_light { lighting.sun.direction() } else { angle_to_direction(shaft.angle) };
    let to_sun = if travel.length_squared() > 1e-10 { -travel.normalize() } else { Vector3::UNIT_Y };
    let forward = direction.transform_normal(&view.invert().unwrap_or(Matrix4x4::IDENTITY)).normalize();
    let angle = forward.dot(to_sun).clamp(-1.0, 1.0).acos();
    let fade = 1.0 - smooth(shaft.fade_out_begin_angle, shaft.fade_out_end_angle, angle);
    let (sun, front) = screen(&view_projection, eye + to_sun * 1000.0);
    let parallel = if front { smooth(shaft.parallel_begin_angle, shaft.parallel_end_angle, angle) } else { 1.0 };
    let ahead = screen(&view_projection, eye + forward).0;
    let aside = screen(&view_projection, eye + forward + to_sun * 0.01).0;
    let across = aside - ahead;
    let across = if across.length_squared() > 1e-12 { across.normalize() } else { Vector2::UNIT_Y };
    let blur = across * shaft.blur_range_parallel.max(0.0);

    let base = lighting.exposure * frame.input.settings.Viewport_Map_Lighting_Exposure_Scale;
    let scale = 1.0 + (base - 1.0) * shaft.exposure_influence_add_color.clamp(0.0, 1.0);
    let color = |c: Vector4, scale: f32, w| vector((c.xyz() * c.w * scale).max(Vector3::ZERO).extend(w));
    [
        inverse[0],
        inverse[1],
        inverse[2],
        inverse[3],
        [0.0, shaft.mask_depth_threshold, shaft.sky_mask_size_angle.clamp(1e-3, PI).cos(), shaft.sky_mask_center_power],
        [sun.x, sun.y, parallel, fade],
        [blur.x, blur.y, (shaft.blur_range * 0.25).clamp(0.0, 1.0), shaft.blur_falloff.max(0.0)],
        color(shaft.sky_multiply_color, 1.0, shaft.sky_color_threshold.max(0.0)),
        color(shaft.sky_add_color, scale, shaft.sky_color_saturate),
        [projection.m33, projection.m43, projection.m34, if exposure::enabled(frame) { 1.0 } else { 0.0 }],
        vector(to_sun.extend(1.0)),
        vector(eye.extend(1.0)),
        [0.0; 4],
    ]
}

impl PostPass for Shaft {
    fn name(&self) -> &'static str {
        "Light Shafts"
    }

    fn is_active(&self, frame: &Frame) -> bool {
        frame.input.settings.Viewport_Post_Light_Shafts
            && !frame.is_orthographic
            && frame.lighting.is_some_and(|l| l.post_effects.light_shaft.is_enabled)
    }

    fn prepare(&mut self, resources: &SceneResources, frame: &Frame) -> bool {
        self.targets.ensure(resources, NAME, half(frame.size), &[POST_FORMAT; 2])
    }

    fn run(&mut self, draw: &mut PostDraw) -> Option<Addition> {
        let lighting = draw.frame.lighting?;
        let count = lighting.post_effects.light_shaft.blur_count.clamp(1, MAX_BLUR as i32) as usize;
        let direction = camera_axis(draw.frame);
        #[cfg(test)]
        let direction = self.camera_axis.unwrap_or(direction);
        let mut data = params(draw.frame, lighting, direction);
        let mut previous = draw.source;
        let mut share = 1.0;
        for i in 0..=count + 1 {
            let composite = i > count;
            let (mode, first, output, size) = if composite {
                (2.0, draw.source, draw.destination?, draw.frame.size)
            } else {
                (if i == 0 { 0.0 } else { 1.0 }, previous, &self.targets.views[i % 2], self.targets.size)
            };
            data[4][0] = mode;
            data[10][3] = share;
            data[12][2] = size[0] as f32;
            data[12][3] = size[1] as f32;
            let inputs = [
                self.params[i].set(draw.resources, data),
                BindingResource::TextureView(first),
                BindingResource::TextureView(previous),
                BindingResource::Sampler(&self.sampler),
                self.meter.as_entire_binding(),
                BindingResource::TextureView(draw.target.depth_copy().unwrap_or(&draw.target.depth)),
            ];
            self.screen.draw(draw.encoder, draw.resources, &inputs, output);
            previous = output;
            if i > 0 {
                share /= 16.0;
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene_pipeline::{FrameInput, LightShaft};
    use sb_viewport::{ViewportCamera, ViewportRect};

    #[test]
    fn shafts_fade_when_the_viewport_turns_away_from_the_sun() {
        let mut lighting = MapLighting::default();
        lighting.post_effects.light_shaft = LightShaft {
            angle: Vector2::new(0.0, PI),
            fade_out_begin_angle: 0.5,
            fade_out_end_angle: 1.0,
            parallel_end_angle: 1.0,
            ..Default::default()
        };
        let settings = sb_settings::ViewportSettings::default();
        let rect = ViewportRect { x: 0, y: 0, width: 4, height: 4 };
        let mut camera = ViewportCamera::new(rect, &settings);
        let mut look = |target| {
            camera.look_at(Vector3::ZERO, target, &settings);
            let input = FrameInput {
                view: camera.view(&settings),
                focus_distance: camera.focus_distance,
                settings: &settings,
                game: sb_contract::ProjectType::ER,
                is_map_editor: true,
                lighting: Some(&lighting),
                part_lighting: &[],
                lights: &[],
                tables: Default::default(),
                material_time: 0.0,
                nav_volume_slice: Default::default(),
                env_map: 0,
                cube_texture: &|_| None,
            };
            let mut frame = Frame::new(&input);
            let sun = params(&frame, &lighting, camera_axis(&frame))[5];
            // The same camera expressed in a coordinate system looking down -Z.
            let flip = Matrix4x4 { m33: -1.0, ..Matrix4x4::IDENTITY };
            frame.params.view = frame.params.view * flip;
            frame.params.projection = flip * frame.params.projection;
            assert_eq!(params(&frame, &lighting, camera_axis(&frame))[5], sun);
            sun
        };
        let [x, y, parallel, strength] = look(Vector3::UNIT_Z);
        assert!((x - 0.5).abs() < 1e-5 && (y - 0.5).abs() < 1e-5);
        assert_eq!((parallel, strength), (0.0, 1.0));
        let [_, _, parallel, strength] = look(-Vector3::UNIT_Z);
        assert_eq!((parallel, strength), (1.0, 0.0));
    }

    #[test]
    fn angle_fades_and_uninverted_screen_coordinates() {
        assert_eq!(smooth(0.5, 0.5, 0.5), 1.0);
        assert_eq!(smooth(0.5, 0.25, 0.4), 0.0);
        assert_eq!(smooth(0.0, 1.0, 0.5), 0.5);
        assert_eq!(screen(&Matrix4x4::IDENTITY, Vector3::new(-1.0, 1.0, 0.0)), (Vector2::ZERO, true));
    }
}
