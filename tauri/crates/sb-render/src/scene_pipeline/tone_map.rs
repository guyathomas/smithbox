use std::sync::Arc;

use sb_io::Vector4;
use wgpu::{BindingResource, Buffer, BufferUsages, CommandEncoder, Sampler, TextureUsages, TextureView};

use super::chain::Finished;
use super::full_screen::{smooth_sampler, FullScreenPass, Slot};
use super::record::record;
use super::target::texture;
use super::view_group::buffer;
use super::{ColorLuts, Frame, LightingProfile, MapLighting, PipelineError, Record};
use crate::gpu_core::Gpu;
use crate::presenter;
use crate::scene_core::SceneResources;

/// From linear light to the colours on the screen: the exposure, a curve, the correction of the older games, and then the tables that
/// grade the colours
pub(super) struct ToneMap {
    params: Buffer,
    sampler: Sampler,
    pass: FullScreenPass,
    /// On the graphics card, from the last tables that were drawn with
    luts: Option<(Arc<ColorLuts>, TextureView)>,
}

/// How light becomes a display colour. The numbers are those of `ToneMap.wgsl`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u32)]
pub(super) enum Curve {
    /// What is brighter than white is cut off
    Clamp = 0,
    Reinhard = 1,
    Filmic = 2,
    /// The table of Dark Souls 3, which gives display colours
    YebisFilmic = 3,
    Bloodborne = 4,
}

impl Curve {
    /// Of `ToneMapOperator`
    pub(super) fn name(self) -> &'static str {
        match self {
            Self::Clamp => "Clamp",
            Self::Reinhard => "Reinhard",
            Self::Filmic => "Filmic",
            Self::YebisFilmic => "YebisFilmic",
            Self::Bloodborne => "Bloodborne",
        }
    }
}

record! {
    /// `toneMapParams` of `ToneMap.wgsl`
    pub struct ToneMapParams {
        exposure: f32,
        curve: u32,
        white_point: f32,
        /// 1 to grade
        grades: u32,
        /// xyz: brightness, w: saturation
        brightness: Vector4,
        /// xyz: contrast, w: how far the hue is turned, in degrees
        contrast: Vector4,
        /// The places of two tables
        luts: [u32; 2],
        lut_blend: f32,
        /// `k` of the curve of Bloodborne
        steepness: f32,
        /// How much of what was left to add is added, 0 where there is none
        additions: [f32; 2],
        /// 1 to follow the auto exposure
        adapts: f32,
        _rest: f32,
    }
}

/// As the light is, if it fits
const AS_IT_IS: ToneMapParams = ToneMapParams {
    exposure: 1.0,
    curve: Curve::Clamp as u32,
    white_point: 1.0,
    grades: 0,
    brightness: Vector4::ONE,
    contrast: Vector4::new(1.0, 1.0, 1.0, 0.0),
    luts: [0; 2],
    lut_blend: 0.0,
    steepness: 0.0,
    additions: [0.0; 2],
    adapts: 0.0,
    _rest: 0.0,
};

/// Measured from pictures of the game, all in one map
const BLOODBORNE_STEEPNESS: f32 = 1.0342;

impl ToneMapParams {
    /// `is_display`: the picture was made to be shown as it is
    pub(super) fn new(frame: &Frame, is_display: bool) -> Self {
        let features = &frame.features;
        // Nor is the plain light of Editor mode changed
        if is_display || !features.is_game || features.map_lights_only {
            return AS_IT_IS;
        }
        let settings = frame.input.settings;
        let (curve, white_point) = curve(settings, frame.lighting);
        let mut params = Self {
            exposure: settings.Viewport_ToneMap_Exposure.max(0.0),
            curve: curve as u32,
            white_point,
            adapts: 1.0,
            ..AS_IT_IS
        };
        // The game has it for light without the exposure of the map, which is in the picture here
        let map_exposure = frame.lighting.map_or(1.0, |lighting| lighting.exposure);
        params.steepness =
            BLOODBORNE_STEEPNESS / (map_exposure * settings.Viewport_Map_Lighting_Exposure_Scale).max(1e-4);
        if !features.post_effects {
            return params;
        }
        let correction = frame
            .lighting
            .map(|lighting| lighting.tone_correction)
            .filter(|correction| correction.is_enabled && settings.Viewport_Post_Tone_Correction);
        if let Some(correction) = correction {
            params.brightness = correction.brightness.extend(correction.saturation);
            params.contrast = correction.contrast.extend(correction.hue);
        }
        if let Some((places, blend)) = graded(frame) {
            params.grades = 1;
            params.luts = places;
            params.lut_blend = blend;
        }
        params
    }
}

/// What the settings choose, or what the map says, and what becomes white
pub(super) fn curve(settings: &sb_settings::ViewportSettings, lighting: Option<&MapLighting>) -> (Curve, f32) {
    let white_point = settings.Viewport_ToneMap_White_Point.max(1e-3);
    let mode = lighting.map(|lighting| lighting.tone_map_mode);
    let curve = match (settings.Viewport_ToneMap, mode) {
        (1, _) => Curve::Clamp,
        (2, _) => Curve::Reinhard,
        (3, _) => Curve::Filmic,
        // Called "Reinhard Contrast and White Balance", which all maps of Elden Ring have
        (_, Some(8)) => {
            let white = lighting.map_or(1.0, |lighting| lighting.reinhard_contrast * lighting.reinhard_white_balance);
            return (Curve::Reinhard, white.max(1e-3));
        }
        (_, Some(7)) => Curve::Filmic,
        (_, Some(MapLighting::BLOODBORNE)) => Curve::Bloodborne,
        (_, Some(MapLighting::YEBIS_FILMIC)) => Curve::YebisFilmic,
        // What the others do to the colours isn't known
        _ => Curve::Clamp,
    };
    (curve, white_point)
}

/// The places of the tables before and after the time of day, and how far it is from one to the other. With only one of them it is both.
fn graded(frame: &Frame) -> Option<([u32; 2], f32)> {
    let grading = frame.lighting?.post_effects.color_grading;
    let own = frame.input.luts?;
    if !grading.is_enabled || !frame.input.settings.Viewport_Post_Color_Grading {
        return None;
    }
    let own_area_only = LightingProfile::of(frame.input.game).lut_own_area_only;
    let find = |id| own.luts.find(own.area, id, own_area_only);
    let (first, second) = (find(grading.lut_source_id), find(grading.next_lut_source_id));
    let places = [first.or(second)?, second.or(first)?].map(|place| place as u32);
    Some((places, grading.blend.clamp(0.0, 1.0)))
}

impl ToneMap {
    pub fn new(resources: &SceneResources) -> Result<Self, PipelineError> {
        let gpu = &resources.gpu;
        let slots = [Slot::Params, Slot::Params, Slot::Pixels, Slot::Smooth, Slot::Smooth, Slot::Smooth, Slot::Sampler];
        Ok(Self {
            params: buffer(gpu, "params of the tone map", ToneMapParams::SIZE, BufferUsages::UNIFORM)?,
            sampler: smooth_sampler(gpu),
            pass: FullScreenPass::new(resources, "ToneMap", &slots, presenter::TARGET_FORMAT)?,
            luts: None,
        })
    }

    pub fn draw(
        &mut self,
        encoder: &mut CommandEncoder,
        gpu: &Gpu,
        frame: &Frame,
        finished: &Finished,
        output: &TextureView,
    ) {
        let mut params = ToneMapParams::new(frame, finished.found.is_display);
        for (scale, addition) in params.additions.iter_mut().zip(&finished.additions) {
            *scale = addition.scale;
        }
        if let Some(luts) = frame.input.luts.filter(|_| params.grades != 0) {
            self.load(gpu, luts.luts);
        }
        // Where there is nothing of a kind the picture itself will do, which isn't read then
        let luts = self.luts.as_ref().map(|(_, view)| view);
        if luts.is_none() {
            params.grades = 0;
        }
        let addition = |number: usize| finished.additions.get(number).map_or(&finished.picture, |found| &found.texture);
        gpu.queue.write_buffer(&self.params, 0, &params.to_bytes());
        let bound = [
            self.params.as_entire_binding(),
            finished.found.exposure.as_entire_binding(),
            BindingResource::TextureView(&finished.picture),
            BindingResource::TextureView(addition(0)),
            BindingResource::TextureView(addition(1)),
            BindingResource::TextureView(luts.unwrap_or(&finished.picture)),
            BindingResource::Sampler(&self.sampler),
        ];
        self.pass.draw(encoder, gpu, &bound, output);
    }

    fn load(&mut self, gpu: &Gpu, luts: &Arc<ColorLuts>) {
        if self.luts.as_ref().is_some_and(|(loaded, _)| Arc::ptr_eq(loaded, luts)) {
            return;
        }
        self.luts = None;
        let (size, usage) = (luts.size(), TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST);
        let format = wgpu::TextureFormat::Rgba8Unorm;
        let Some(view) = texture(gpu, "tables of colours", size, format, usage) else { return };
        let layout = wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(size[0] * 4), rows_per_image: None };
        let texture = view.texture();
        gpu.queue.write_texture(texture.as_image_copy(), luts.pixels(), layout, texture.size());
        self.luts = Some((luts.clone(), view));
    }
}
