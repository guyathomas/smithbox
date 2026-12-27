use sb_io::{Matrix4x4, Vector2, Vector3, Vector4};
use wgpu::{BindingResource, Sampler, TextureUsages, TextureView};

use super::{floats, half, three};
use crate::scene_core::SceneResources;
use crate::scene_pipeline::{
    angle_to_direction, create_texture, record, smooth_sampler, Addition, Frame, FullScreenPass, PipelineError,
    PostDraw, PostPass, Slot, StepParams, POST_FORMAT,
};

record! {
    /// `lightShaftsParams` of `LightShafts.wgsl`
    pub struct LightShaftsParams {
        clip_to_world: Matrix4x4,
        depth_parts: Vector4,
        to_sun: [f32; 3],
        step: u32,
        multiply: [f32; 3],
        threshold: f32,
        add: [f32; 3],
        grey: f32,
        sun: [f32; 2],
        across: [f32; 2],
        parallel: f32,
        reach: f32,
        falloff: f32,
        share: f32,
        sky_depth: f32,
        mask_cosine: f32,
        mask_power: f32,
        strength: f32,
        size: [f32; 2],
        _rest: [f32; 2],
    }
}

/// What a draw does. The numbers are those of `LightShafts.wgsl`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u32)]
enum Step {
    Mask = 0,
    Blur = 1,
    Composite = 2,
}

const MAX_BLURS: usize = 4;
/// How many places a blur reads, as in the shader
const TAPS: f32 = 16.0;

/// The light of the sky around the sun, smeared away from it
pub struct LightShafts {
    /// Where the camera looks, in its own space
    forward: Vector3,
    pass: FullScreenPass,
    sampler: Sampler,
    params: StepParams,
    /// Of half the size. The blurs go back and forth between the last two.
    textures: Option<([u32; 2], [TextureView; 3])>,
}

impl LightShafts {
    pub fn new(resources: &SceneResources) -> Result<Self, PipelineError> {
        Self::looking(resources, Vector3::UNIT_Z)
    }

    /// The C# takes it for -z here, and so fades the shafts out while the camera looks at the sun
    pub(super) fn looking(resources: &SceneResources, forward: Vector3) -> Result<Self, PipelineError> {
        let gpu = &resources.gpu;
        let slots = [Slot::Params, Slot::Params, Slot::Pixels, Slot::Smooth, Slot::Smooth, Slot::Sampler];
        Ok(Self {
            forward,
            pass: FullScreenPass::new(resources, "LightShafts", &slots, POST_FORMAT)?,
            sampler: smooth_sampler(gpu),
            params: StepParams::new(gpu, "params of the light shafts", MAX_BLURS + 2)?,
            textures: None,
        })
    }

    /// False without memory for them
    fn resize(&mut self, resources: &SceneResources, size: [u32; 2]) -> bool {
        if self.textures.as_ref().is_some_and(|(of, _)| *of == size) {
            return true;
        }
        self.textures = None;
        let make = || {
            let usage = TextureUsages::RENDER_ATTACHMENT | TextureUsages::TEXTURE_BINDING;
            create_texture(&resources.gpu, "light shafts", size, POST_FORMAT, usage)
        };
        self.textures = make().zip(make()).zip(make()).map(|((mask, a), b)| (size, [mask, a, b]));
        self.textures.is_some()
    }
}

/// How often it is blurred, and what is the same for all steps
fn settings(frame: &Frame, forward: Vector3) -> Option<(usize, LightShaftsParams)> {
    let lighting = frame.lighting?;
    let shaft = &lighting.post_effects.light_shaft;
    let settings = frame.input.settings;
    // The shafts go out from the eye, which an orthographic view hasn't got
    if !settings.Viewport_Post_Light_Shafts || !shaft.is_enabled || frame.is_orthographic {
        return None;
    }
    let travels = if shaft.enable_ref_light { lighting.sun.direction() } else { angle_to_direction(shaft.angle) };
    let to_sun = if travels.length_squared() > 1e-10 { (-travels).normalize() } else { Vector3::UNIT_Y };
    let camera = frame.params.view.invert().unwrap_or_default();
    let forward = forward.transform_normal(&camera).normalize();
    let angle = forward.dot(to_sun).clamp(-1.0, 1.0).acos();

    let world_to_clip = frame.params.view * frame.params.projection;
    let eye = frame.params.eye_position.xyz();
    let (sun, is_ahead) = on_screen(&world_to_clip, eye + to_sun * 1000.0);
    // Behind the camera it isn't on the screen
    let parallel =
        if is_ahead { smooth_step(shaft.parallel_begin_angle, shaft.parallel_end_angle, angle) } else { 1.0 };
    // From a point ahead of the camera a little towards the sun
    let (from, _) = on_screen(&world_to_clip, eye + forward);
    let (to, _) = on_screen(&world_to_clip, eye + forward + to_sun * 0.01);
    let across = to - from;
    let across = if across.length_squared() > 1e-12 { across.normalize() } else { Vector2::new(0.0, 1.0) };
    let across = across * shaft.blur_range_parallel.max(0.0);

    let exposure = lighting.exposure * settings.Viewport_Map_Lighting_Exposure_Scale;
    let add_exposure = 1.0 + (exposure - 1.0) * shaft.exposure_influence_add_color.clamp(0.0, 1.0);
    let light = |color: Vector4, scale: f32| three((color.xyz() * color.w * scale).max(Vector3::ZERO));
    let params = LightShaftsParams {
        clip_to_world: frame.clip_to_world(),
        depth_parts: frame.depth_parts(),
        to_sun: three(to_sun),
        step: 0,
        multiply: light(shaft.sky_multiply_color, 1.0),
        threshold: shaft.sky_color_threshold.max(0.0),
        add: light(shaft.sky_add_color, add_exposure),
        grey: shaft.sky_color_saturate,
        sun: [sun.x, sun.y],
        across: [across.x, across.y],
        parallel,
        reach: (shaft.blur_range * 0.25).clamp(0.0, 1.0),
        falloff: shaft.blur_falloff.max(0.0),
        share: 1.0,
        sky_depth: shaft.mask_depth_threshold,
        mask_cosine: shaft.sky_mask_size_angle.clamp(1e-3, std::f32::consts::PI).cos(),
        mask_power: shaft.sky_mask_center_power,
        strength: 1.0 - smooth_step(shaft.fade_out_begin_angle, shaft.fade_out_end_angle, angle),
        size: [0.0; 2],
        _rest: [0.0; 2],
    };
    Some((shaft.blur_count.clamp(1, MAX_BLURS as i32) as usize, params))
}

/// Where a point is, from 0 to 1 from the top left, and whether it is ahead of the camera
fn on_screen(world_to_clip: &Matrix4x4, point: Vector3) -> (Vector2, bool) {
    let clip = point.transform_to_4(world_to_clip);
    let is_ahead = clip.w > 1e-6;
    let w = clip.w.max(1e-6);
    (Vector2::new(clip.x / w * 0.5 + 0.5, 0.5 - clip.y / w * 0.5), is_ahead)
}

fn smooth_step(from: f32, to: f32, x: f32) -> f32 {
    if to <= from {
        return if x >= from { 1.0 } else { 0.0 };
    }
    let t = ((x - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

impl PostPass for LightShafts {
    fn name(&self) -> &'static str {
        "Light Shafts"
    }

    fn is_active(&self, frame: &Frame) -> bool {
        settings(frame, self.forward).is_some()
    }

    fn run(&mut self, draw: &mut PostDraw) -> Option<Addition> {
        let destination = draw.destination?;
        let (blurs, params) = settings(draw.frame, self.forward)?;
        if !self.resize(draw.resources, half(draw.frame.size)) {
            draw.pass_on();
            return None;
        }
        let (_, [mask, first, second]) = self.textures.as_ref()?;
        // What is drawn to, and what the step before made. The mask has none, and reads only the picture.
        let mut steps = vec![(Step::Mask, mask, draw.source)];
        let mut last = mask;
        for target in [first, second].into_iter().cycle().take(blurs) {
            steps.push((Step::Blur, target, last));
            last = target;
        }
        steps.push((Step::Composite, destination, last));

        let depth = draw.depth().clone();
        let mut share = 1.0;
        for (number, (step, target, shafts)) in steps.into_iter().enumerate() {
            let gpu = &draw.resources.gpu;
            let texture = target.texture();
            let size = floats([texture.width(), texture.height()]);
            let params = LightShaftsParams { step: step as u32, share, size, ..params };
            let bound = [
                self.params.write(gpu, number, &params),
                draw.found.exposure.as_entire_binding(),
                BindingResource::TextureView(&depth),
                BindingResource::TextureView(draw.source),
                BindingResource::TextureView(shafts),
                BindingResource::Sampler(&self.sampler),
            ];
            self.pass.draw(draw.encoder, gpu, &bound, target);
            if step == Step::Blur {
                // Each fills up what is between the places of the one before
                share /= TAPS;
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use sb_viewport::{CameraView, ViewMode, ViewportRect};

    use super::*;
    use crate::scene_pipeline::{FrameInput, LightShaft, LightTables, MapLighting, NavVolumeSlice};

    #[test]
    fn shafts_are_seen_while_the_camera_looks_at_the_sun() {
        let mut lighting = MapLighting::default();
        lighting.post_effects.light_shaft = LightShaft {
            // The light travels to -z
            angle: Vector2::new(0.0, std::f32::consts::PI),
            fade_out_begin_angle: 0.5,
            fade_out_end_angle: 1.0,
            parallel_end_angle: 1.0,
            ..Default::default()
        };
        let mut settings = sb_settings::ViewportSettings { Viewport_Map_Lighting: true, ..Default::default() };
        settings.Viewport_Render_Mode = 1;
        settings.Viewport_Post_Effects = true;
        settings.Viewport_Post_Light_Shafts = true;
        let mut projection = Matrix4x4::IDENTITY;
        (projection.m33, projection.m34, projection.m43, projection.m44) = (0.0, 1.0, 0.1, 0.0);
        let looks = |view: Matrix4x4| {
            let input = FrameInput {
                view: CameraView {
                    mode: ViewMode::Perspective,
                    rect: ViewportRect { x: 0, y: 0, width: 4, height: 4 },
                    position: Vector3::ZERO,
                    forward: Vector3::UNIT_Z,
                    view,
                    drawn_view: view,
                    projection,
                    view_projection: view * projection,
                    is_slicing: false,
                },
                focus_distance: 1.0,
                settings: &settings,
                game: sb_contract::ProjectType::ER,
                is_map_editor: false,
                lighting: Some(&lighting),
                part_lighting: &[],
                lights: &[],
                luts: None,
                tables: LightTables::default(),
                material_time: 0.0,
                nav_volume_slice: NavVolumeSlice::default(),
                env_map: 0,
                cube_texture: &|_| None,
            };
            super::settings(&Frame::new(&input), Vector3::UNIT_Z).unwrap().1
        };
        let ahead = looks(Matrix4x4::IDENTITY);
        assert!((ahead.to_sun[2] - 1.0).abs() < 1e-6, "{ahead:?}");
        assert_eq!((ahead.strength, ahead.parallel), (1.0, 0.0));
        assert!(ahead.sun.iter().all(|at| (at - 0.5).abs() < 1e-5), "{ahead:?}");
        let away = looks(Matrix4x4::from_rotation_y(std::f32::consts::PI));
        assert_eq!((away.strength, away.parallel), (0.0, 1.0));
    }
}
