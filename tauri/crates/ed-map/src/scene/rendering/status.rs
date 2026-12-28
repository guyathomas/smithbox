use std::collections::{BTreeMap, BTreeSet};

use sb_contract::DocId;
use sb_io::{Vector3, Vector4};
use sb_render::scene_pipeline::{LightingProfile, MapLighting};
use sb_render::viewport_host::Stage;
use serde::Serialize;
use ts_rs::TS;

use crate::scene::environment::Environment;
use crate::scene::irradiance::preview::Choice;
use crate::scene::lighting::{Bank, Options, Parameters};

/// A small summary captured with the frame. Reading a status panel must never
/// wait for a resource task or attempt another archive read.
#[derive(Default, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub(in crate::scene) struct Details {
    pub map: Option<String>,
    pub maps: Vec<String>,
    pub files: Vec<String>,
    pub candidates: Vec<String>,
    pub files_by_map: Vec<(String, String)>,
    pub weathers: Vec<(i32, String)>,
    pub draw_rows: Vec<Vec<(i32, String)>>,
    pub most_used: [i32; 5],
    #[serde(skip)]
    pub by_part: std::sync::Arc<BTreeMap<u32, [i32; 5]>>,
    pub volumes: Vec<i32>,
    pub median: Option<i32>,
    pub volume: Option<i32>,
    pub bakes: Option<(i32, i32, f32)>,
    #[serde(skip)]
    pub areas: BTreeMap<DocId, String>,
}

impl Details {
    pub fn catalog<'a>(
        &mut self,
        bank: &Bank,
        params: &Parameters,
        options: &Options,
        maps: impl Iterator<Item = (Option<DocId>, &'a str)>,
    ) {
        let mut candidates = BTreeSet::new();
        let mut weathers = BTreeSet::new();
        self.files = bank.names().map(str::to_owned).collect();
        for (doc, name) in maps {
            let Some(area) = params.area(name) else { continue };
            if let Some(doc) = doc {
                self.areas.insert(doc, area.clone());
            }
            candidates.extend(bank.area_files(&area));
            weathers.extend(bank.weathers(&area));
            self.files_by_map.push((name.to_owned(), bank.choose(&area, options)));
        }
        self.candidates = candidates.into_iter().collect();
        self.weathers = weathers.into_iter().map(|id| (id, params.weather_name(id).unwrap_or_default())).collect();
    }

    pub fn set_choice(&mut self, choice: Choice) {
        self.volumes = choice.ids;
        self.median = choice.median;
        self.volume = choice.selected;
        self.bakes = choice.bakes;
    }
}

#[derive(Default, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub(super) struct Page {
    pub game: String,
    pub editor: String,
    pub details: Details,
    pub supported: bool,
    pub has_times: bool,
    pub has_probes: bool,
    pub has_dol: bool,
    pub file: Option<String>,
    pub collision_file: Option<String>,
    pub chain: Vec<String>,
    pub channels: Vec<(String, String, String)>,
    pub sources: Vec<(String, String, String)>,
    pub volume_count: u32,
    pub auto_exposure: Option<f32>,
    pub in_range: usize,
    pub shaded: u32,
    pub per_part: u32,
    pub part_count: usize,
    pub draw_selected: Option<[i32; 5]>,
    pub effects: Vec<super::effects::EffectSetting>,
    pub cascades: Vec<f32>,
    pub rain: Option<([f32; 2], u32)>,
}

fn v3(v: Vector3) -> String {
    format!("{:.3}  {:.3}  {:.3}", v.x, v.y, v.z)
}
pub(super) fn v4(v: Vector4) -> String {
    format!("{:.3}  {:.3}  {:.3}  {:.3}", v.x, v.y, v.z, v.w)
}

/// Channel labels are shared by the model, environment and per-scene columns.
fn channels(light: &MapLighting) -> Vec<(&'static str, String)> {
    let post = &light.post_effects;
    let sun = &light.sun;
    vec![
        ("SunAngle", format!("{:.1}°  {:.1}°", sun.angle.x.to_degrees(), sun.angle.y.to_degrees())),
        ("SunDiffuse", v4(sun.diffuse)),
        ("SunSpecular", v4(sun.specular)),
        ("Light1", v4(light.light1.diffuse)),
        ("Local1", v4(light.local_light1.diffuse)),
        ("Local2", v4(light.local_light2.diffuse)),
        ("Sky", v4(light.hemi_up)),
        ("Ground", v4(light.hemi_down)),
        ("EnvMap", format!("{:.3}  {}", light.env_map_saturate, v4(light.env_map_scale))),
        ("Background", v4(light.background_color)),
        ("SH", v3(light.sh_color)),
        ("Dominant", v3(light.dominant_color)),
        ("Exposure", format!("{:.3}", light.exposure)),
        ("Gray", format!("{:.3}", light.middle_gray)),
        ("Tone", light.tone_map_mode.to_string()),
        ("ShadowSplits", v3(light.shadow.cascade_splits)),
        ("ShadowRange", format!("{:.3}", light.shadow.far_distance())),
        ("Adaptation", format!("{:.3} – {:.3}", post.auto_exposure.adaption_min, post.auto_exposure.adaption_max)),
        ("Bloom", format!("{:.3}  {:.3}", post.bloom.threshold, post.bloom.alpha)),
        ("Glow", format!("{:.3}", post.glow.final_color_scale)),
        ("Fog", format!("{:.3} – {:.3}", post.distance_fog.begin, post.distance_fog.end)),
    ]
}

impl Page {
    pub fn of(stage: &Stage, environment: &Environment) -> Self {
        let profile = LightingProfile::of(stage.options.game);
        let depth = stage.viewport.drawn().depth;
        let mut result = Self {
            cascades: depth.ends[..depth.cascade_count as usize].to_vec(),
            rain: depth.rain,
            editor: stage.options.editor.to_owned(),
            game: super::game(stage),
            supported: profile.is_supported,
            has_times: profile.has_timezones,
            has_probes: profile.has_light_probes,
            has_dol: profile.has_dol_lightmaps,
            details: environment.details.clone(),
            per_part: environment.part_lighting.len() as u32,
            part_count: environment.part_sets.len(),
            ..Default::default()
        };
        if let Some(volumes) = &environment.irradiance {
            let table = volumes.tables();
            result.volume_count = table.entries.count;
            result.auto_exposure = Some(table.auto_exposure);
        }
        if let Some(resolved) = &environment.selected {
            result.file = Some(resolved.file.clone());
            result.effects = super::effects::of(&profile, resolved);
            result.chain.clone_from(&resolved.files);
            let model = resolved.light.models.as_deref().map(channels).unwrap_or_default();
            result.channels = channels(&resolved.light)
                .into_iter()
                .enumerate()
                .map(|(i, (key, value))| {
                    (key.to_owned(), value, model.get(i).map(|(_, v)| v.clone()).unwrap_or_default())
                })
                .collect();
            let names: BTreeSet<_> = resolved.sources.keys().chain(resolved.model_sources.keys()).collect();
            result.sources = names
                .into_iter()
                .map(|name| {
                    (
                        name.clone(),
                        resolved.sources.get(name).cloned().unwrap_or_default(),
                        resolved.model_sources.get(name).cloned().unwrap_or_default(),
                    )
                })
                .collect();
        }
        result
    }
}
