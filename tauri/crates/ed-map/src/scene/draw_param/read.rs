//! Values in Demon's Souls DrawParam banks. The older lighting model uses
//! percentages, degrees and luminance bounds instead of GPARAM EV offsets.
use std::collections::BTreeMap;

use sb_contract::ProjectType;
use sb_io::{Vector2, Vector3, Vector4};
use sb_render::scene_pipeline::{LightingProfile, MapLighting, SceneLight};

use super::{Area, Row};
use crate::scene::lighting::Resolved;

impl Row {
    fn get(&self, field: &str, fallback: f32) -> f32 {
        self.values.get(&field.to_ascii_lowercase()).copied().unwrap_or(fallback)
    }
    fn vector(&self, prefix: &str, suffix: &str, scale: f32, default: f32) -> Vector3 {
        let c = |key| self.get(&format!("{prefix}{key}{suffix}"), default) / scale;
        Vector3::new(c("R"), c("G"), c("B"))
    }
    fn color(&self, suffix: &str) -> Vector4 {
        self.vector("col", suffix, 255.0, 255.0).extend(self.get(&format!("colA{suffix}"), 0.) / 100.)
    }
    fn env_color(&self, prefix: &str) -> Vector4 {
        self.vector(prefix, "", 255., 255.).extend(self.get(&format!("{prefix}A"), 100.) / 100.)
    }
    fn angle(&self, x: &str, y: &str) -> Vector2 {
        Vector2::new(-self.get(x, 0.).to_radians(), self.get(y, 0.).to_radians())
    }
    fn lights(&self, lit: &mut MapLighting) {
        for (i, light) in [&mut lit.sun, &mut lit.light1, &mut lit.local_light1].into_iter().enumerate() {
            light.angle = self.angle(&format!("degRotX_{i}"), &format!("degRotY_{i}"));
            light.diffuse = self.color(&format!("_{i}"));
            light.specular = Vector4::ZERO;
            light.is_enabled = light.diffuse.w > 0.;
            light.follows_camera = false;
        }
        lit.local_light2.is_enabled = false;
        lit.sun.specular = self.color("_s");
        lit.hemi_up = self.color("_u");
        lit.hemi_down = self.color("_d");
    }
    fn env(&self, area: &str, lit: &mut MapLighting) {
        let env = &mut lit.env;
        env.is_enabled = true;
        env.diffuse_texture = Some(format!("EnvDif_{area}_{:03}", self.get("envDif", 0.) as i32));
        for (i, name) in env.specular_textures.iter_mut().enumerate() {
            *name = Some(format!("EnvSpc_{area}_{:03}", self.get(&format!("envSpc_{i}"), i as f32) as i32));
        }
        env.diffuse_color = self.env_color("envDif_col");
        env.specular_color = self.env_color("envSpc_col");
    }
    fn tone_map(&self, lit: &mut MapLighting) {
        let key = self.get("grayKeyValue", 0.18).max(1e-4);
        let min = self.get("minAdaptedLum", 0.1).max(1e-4);
        let max = self.get("maxAdapredLum", 0.2).max(min);
        let base = key / (min * max).sqrt();
        lit.exposure = base;
        lit.auto_exposure = true;
        lit.middle_gray = (key / base).log2();
        let adapt = &mut lit.post_effects.auto_exposure;
        adapt.adaption_min = (key / max / base).log2();
        adapt.adaption_max = (key / min / base).log2();
        let speed = 1. - (-self.get("adaptSpeed", 1.).max(0.) / 30.).exp();
        adapt.light_adapt_speed = speed;
        adapt.dark_adapt_speed = speed;
        let bloom = &mut lit.post_effects.bloom;
        let mul = self.get("bloomMul", 50.);
        bloom.is_enabled = mul > 0.;
        bloom.threshold = self.get("bloomBegin", 20.) / 20.;
        bloom.alpha = mul / 200.;
    }
    fn shadow(&self, lit: &mut MapLighting) {
        let s = &mut lit.shadow;
        s.light_angle = Some(self.angle("lightDegRotX", "lightDegRotY"));
        s.density = (self.get("densityRatio", 100.) / 100.).clamp(0., 1.);
        let near = self.get("beginDist", 0.).max(0.1);
        let end = self.get("endDist", 300.);
        let begin = self.get("fadeBeginDist", 9999.);
        let fade = self.get("fadeDist", -1.);
        let end = if end > 0. { end } else { begin + fade.max(0.) };
        let mut start = begin.min(end);
        if start >= end && fade > 0. {
            start = (end - fade).max(near);
        }
        if end <= near {
            s.cascade_count = 0;
            return;
        }
        s.near = near;
        s.far_fade_start = start;
        s.far_fade_distance = end - start;
        s.cascade_splits = Vector3::new(0.1, 0.3, 0.6) * end;
    }
    fn correct(&self, lit: &mut MapLighting) {
        let c = &mut lit.tone_correction;
        c.is_enabled = true;
        c.brightness = self.vector("brightness", "", 1., 1.);
        c.contrast = self.vector("contrast", "", 1., 1.);
        c.saturation = self.get("saturation", 1.);
        c.hue = self.get("hue", 0.);
    }
    fn fog(&self, lit: &mut MapLighting) {
        let fog = &mut lit.post_effects.distance_fog;
        fog.begin = self.get("fogBeginZ", 0.);
        fog.end = self.get("fogEndZ", 100.);
        fog.max_density = (self.get("degRotW", 100.) / 100.).clamp(0., 1.);
        let color = self.vector("col", "", 255., 255.);
        fog.color = (color * color).extend(self.get("colA", 100.) / 100.);
        fog.is_enabled = fog.max_density > 0. && fog.end > fog.begin;
    }
    pub(super) fn point(&self) -> SceneLight {
        let c = self.vector("col", "", 255., 255.);
        SceneLight {
            color: Vector3::new(c.x.powf(2.2), c.y.powf(2.2), c.z.powf(2.2)),
            intensity: self.get("colA", 100.) / 100.,
            range: self.get("dwindleEnd", 2.),
            full_strength_range: self.get("dwindleBegin", 0.5),
            fade_across_range: true,
            linear_fade: true,
            ..Default::default()
        }
    }
}

const LIGHT_SOURCES: [&str; 8] = [
    "Directional Light DiffColor0",
    "Directional Light SpecColor0",
    "Directional Light Angle0",
    "Directional Light DiffColor1",
    "Directional Light LocalLight DiffColor1",
    "Directional Light LocalLight DiffColor2",
    "Directional Light Hemi Color Up",
    "Directional Light Hemi Color Down",
];

impl Area {
    pub(super) fn resolve(&self, area: &str, indices: [i32; 5]) -> Resolved {
        let profile = LightingProfile::of(ProjectType::DES);
        let mut lit = MapLighting { post_effects: profile.default_effects(), ..Default::default() };
        lit.post_effects.glow.is_enabled = false;
        let [light, tone, shadow, correct, fog] = indices;
        let file = format!("{area} Light {light}, ToneMap {tone}, Shadow {shadow}, ToneCorrect {correct}, Fog {fog}");
        let mut sources = BTreeMap::new();
        let source = |key: usize, row: &Row| format!("{area}_{} #{} '{}'", super::BANKS[key], indices[key], row.name);
        if let Some(row) = self.rows[0].get(&light) {
            row.lights(&mut lit);
            row.env(area, &mut lit);
            for name in LIGHT_SOURCES {
                sources.insert(name.to_string(), source(0, row));
            }
        }
        if let Some(row) = self.rows[1].get(&tone) {
            row.tone_map(&mut lit);
            for name in [profile.exposure_field(), profile.auto_exposure_field()] {
                sources.insert(name.to_string(), source(1, row));
            }
        }
        if let Some(row) = self.rows[2].get(&shadow) {
            row.shadow(&mut lit);
        }
        if let Some(row) = self.rows[3].get(&correct) {
            row.correct(&mut lit);
        }
        if let Some(row) = self.rows[4].get(&fog) {
            row.fog(&mut lit);
        }
        // Model lighting takes the same direct light and exposure, without the environment cubes.
        lit.models = Some(Box::new(MapLighting { env: Default::default(), ..lit.clone() }));
        Resolved { light: lit, file, sources, model_sources: BTreeMap::new(), files: vec![] }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_direct_light_and_cube_names_without_enabling_model_cubes() {
        let mut area = Area::default();
        area.rows[0].insert(
            7,
            Row {
                name: "Sun".into(),
                values: BTreeMap::from([
                    ("colr_0".into(), 51.),
                    ("cola_0".into(), 50.),
                    ("degrotx_0".into(), -90.),
                    ("envdif".into(), 5.),
                ]),
            },
        );
        let resolved = area.resolve("m01", [7, 0, 0, 0, 0]);
        let lit = resolved.light;
        assert_eq!(lit.sun.diffuse, Vector4::new(0.2, 1., 1., 0.5));
        assert_eq!(lit.sun.angle.x, std::f32::consts::FRAC_PI_2);
        assert_eq!(lit.env.diffuse_texture.as_deref(), Some("EnvDif_m01_005"));
        assert_eq!(lit.env.specular_textures[2].as_deref(), Some("EnvSpc_m01_002"));
        assert!(!lit.models.unwrap().env.is_enabled);
        assert_eq!(resolved.sources["Directional Light SpecColor0"], "m01_LightBank #7 'Sun'");
    }

    #[test]
    fn exposure_center_is_geometric_and_bad_shadow_distances_disable_cascades() {
        let row = Row {
            values: BTreeMap::from([
                ("minadaptedlum".into(), 0.25),
                ("maxadapredlum".into(), 4.),
                ("enddist".into(), 1.),
                ("begindist".into(), 10.),
            ]),
            ..Default::default()
        };
        let mut lit = MapLighting::default();
        row.tone_map(&mut lit);
        row.shadow(&mut lit);
        assert_eq!(lit.exposure, 0.18);
        assert_eq!(lit.post_effects.auto_exposure.adaption_min, -2.);
        assert_eq!(lit.post_effects.auto_exposure.adaption_max, 2.);
        assert_eq!(lit.shadow.cascade_count, 0);
    }
}
