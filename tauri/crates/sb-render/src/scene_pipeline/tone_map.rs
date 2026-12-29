//! The HDR scene already includes the light of the GPARAM. The viewport exposure, tone curve,
//! older banks' display correction and the two grading keys all run here, in that order.
use std::sync::Arc;

use sb_settings::ViewportSettings;
use wgpu::{BindingResource, Buffer, CommandEncoder, Sampler, TextureFormat, TextureUsages, TextureView};

use super::chain::Finished;
use super::post::exposure;
use super::post::gpu::{sampler, Screen, Uniform, FETCH, IMAGE, LINEAR, READ, UNIFORM};
use super::target::texture;
use super::{ColorGradingLuts, Frame, MapLighting, PipelineError, ToneCorrection};
use crate::presenter;
use crate::scene_core::SceneResources;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
enum Operator {
    Clamp,
    Reinhard,
    Filmic,
    Yebis,
    Bloodborne,
}

impl Operator {
    fn name(self) -> &'static str {
        match self {
            Self::Clamp => "Clamp",
            Self::Reinhard => "Reinhard",
            Self::Filmic => "Filmic",
            Self::Yebis => "YebisFilmic",
            Self::Bloodborne => "Bloodborne",
        }
    }
}

fn curve(settings: &ViewportSettings, lighting: Option<&MapLighting>) -> (Operator, f32) {
    let white = settings.Viewport_ToneMap_White_Point.max(1e-3);
    let operator = match settings.Viewport_ToneMap {
        1 => Operator::Clamp,
        2 => Operator::Reinhard,
        3 => Operator::Filmic,
        _ => match lighting {
            Some(light) => match light.tone_map_mode {
                8 => return (Operator::Reinhard, (light.reinhard_contrast * light.reinhard_white_balance).max(1e-3)),
                7 => Operator::Filmic,
                MapLighting::YEBIS_FILMIC => Operator::Yebis,
                MapLighting::BLOODBORNE => Operator::Bloodborne,
                _ => Operator::Clamp,
            },
            None => Operator::Clamp,
        },
    };
    (operator, white)
}

pub(super) struct ToneMap {
    params: Uniform<6>,
    sampler: Sampler,
    screen: Screen,
    exposure: Buffer,
    atlas: Option<(Arc<ColorGradingLuts>, TextureView)>,
}

impl ToneMap {
    pub fn new(resources: &SceneResources, exposure: Buffer) -> Result<Self, PipelineError> {
        Ok(Self {
            params: Uniform::new(resources, "tone map")?,
            sampler: sampler(resources),
            screen: Screen::new(
                resources,
                "ToneMap",
                &[UNIFORM, FETCH, IMAGE, IMAGE, LINEAR, READ, IMAGE],
                presenter::TARGET_FORMAT,
            )?,
            exposure,
            atlas: None,
        })
    }

    fn upload(&mut self, resources: &SceneResources, luts: &Arc<ColorGradingLuts>) -> Option<TextureView> {
        if let Some((loaded, view)) = &self.atlas {
            if Arc::ptr_eq(loaded, luts) {
                return Some(view.clone());
            }
        }
        let gpu = &resources.gpu;
        let width = luts.width();
        if width == 0 || width > gpu.device.limits().max_texture_dimension_2d {
            return None;
        }
        let view = texture(
            gpu,
            "color grading tables",
            [width, 256],
            TextureFormat::Rgba8Unorm,
            TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST,
        )?;
        gpu.queue.write_texture(
            view.texture().as_image_copy(),
            luts.pixels(),
            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(width * 4), rows_per_image: Some(256) },
            view.texture().size(),
        );
        self.atlas = Some((luts.clone(), view.clone()));
        Some(view)
    }

    pub fn draw(
        &mut self,
        encoder: &mut CommandEncoder,
        resources: &SceneResources,
        frame: &Frame,
        finished: &Finished,
        output: &TextureView,
    ) -> (&'static str, f32) {
        let settings = frame.input.settings;
        let pass_through = !frame.features.is_game
            || frame.features.map_lights_only
            || super::post::surface::shows_display_values(frame);
        let apply = frame.features.post_effects && !pass_through;
        // ViewportRenderingTool reports ToneMapPass.Resolve, before presentation overrides.
        // Bloodborne in particular reuses the shader's white point slot for saturation.
        let selected = curve(settings, frame.lighting);
        let (op, white) = if pass_through { (Operator::Clamp, 1.0) } else { selected };
        let exposure = if pass_through { 1.0 } else { settings.Viewport_ToneMap_Exposure.max(0.0) };
        let auto = if !pass_through && exposure::enabled(frame) { 1.0 } else { 0.0 };
        let mut curve = [exposure, op as u8 as f32, white, auto];
        let mut offset = [0.0; 4];
        if op == Operator::Bloodborne {
            let base =
                frame.lighting.map_or(1.0, |light| light.exposure) * settings.Viewport_Map_Lighting_Exposure_Scale;
            offset = [0.0, 0.0, 1.0342 / base.max(1e-4), 0.46387];
            curve[2] = 0.9;
        }
        let mut grading = [0.0; 4];
        let mut atlas = None;
        let mut correction = ToneCorrection::default();
        if let Some(light) = frame.lighting.filter(|_| apply) {
            let grade = light.post_effects.color_grading;
            if settings.Viewport_Post_Color_Grading && grade.is_enabled {
                if let Some(slots) = &light.grading {
                    atlas = self.upload(resources, &slots.luts);
                    if atlas.is_some() {
                        let [first, next] = slots.slots;
                        grading = [1.0, first as f32, next as f32, grade.blend.clamp(0.0, 1.0)];
                    }
                }
            }
            if settings.Viewport_Post_Tone_Correction && light.tone_correction.is_enabled {
                correction = light.tone_correction;
            }
        }
        let addition = |number: usize| match finished.additions.get(number) {
            Some(addition) => (&addition.texture, addition.scale),
            None => (&finished.picture, 0.0),
        };
        let [a, b] = [addition(0), addition(1)];
        let br = correction.brightness;
        let ct = correction.contrast;
        let params = [
            curve,
            offset,
            grading,
            [br.x, br.y, br.z, correction.saturation],
            [ct.x, ct.y, ct.z, correction.hue],
            [a.1, b.1, 0.0, 0.0],
        ];
        let inputs = [
            self.params.set(resources, params),
            BindingResource::TextureView(&finished.picture),
            BindingResource::TextureView(a.0),
            BindingResource::TextureView(b.0),
            BindingResource::Sampler(&self.sampler),
            self.exposure.as_entire_binding(),
            BindingResource::TextureView(atlas.as_ref().unwrap_or(&finished.picture)),
        ];
        self.screen.draw(encoder, resources, &inputs, output);
        (selected.0.name(), selected.1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preference_precedes_the_maps_curve() {
        let mut settings =
            ViewportSettings { Viewport_ToneMap_White_Point: 6.0, Viewport_ToneMap: 0, ..Default::default() };
        let mut light =
            MapLighting { tone_map_mode: 8, reinhard_contrast: 0.5, reinhard_white_balance: 5.0, ..Default::default() };
        assert_eq!(curve(&settings, None), (Operator::Clamp, 6.0));
        assert_eq!(curve(&settings, Some(&light)), (Operator::Reinhard, 2.5));
        light.tone_map_mode = MapLighting::BLOODBORNE;
        assert_eq!(curve(&settings, Some(&light)).0, Operator::Bloodborne);
        light.tone_map_mode = MapLighting::YEBIS_FILMIC;
        assert_eq!(curve(&settings, Some(&light)).0, Operator::Yebis);
        settings.Viewport_ToneMap = 3;
        assert_eq!(curve(&settings, Some(&light)).0, Operator::Filmic);
        settings.Viewport_ToneMap = 2;
        assert_eq!(curve(&settings, Some(&light)), (Operator::Reinhard, 6.0));
        settings.Viewport_ToneMap = 1;
        assert_eq!(curve(&settings, Some(&light)).0, Operator::Clamp);
    }
}
