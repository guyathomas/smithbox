//! How the draw params of Demon's Souls light a map. C#: `DrawParamLightingBank`.
//!
//! An area has its own params, such as `m02_LightBank`, and each part of a map names a row of each. What is over the whole picture
//! can only have one, which is that of most map pieces.

use std::collections::{BTreeMap, HashMap};

use ed_param::bank::{ParamBanks, ParamDoc};
use sb_contract::{Project, Result};
use sb_fields::Value;
use sb_io::{Vector2, Vector3, Vector4};
use sb_params::Param;
use sb_render::scene_pipeline::{
    DirectionalLight, EnvLighting, LightingProfile, LightingSet, MapLighting, ShadowSettings, ToneCorrection,
};
use sb_settings::ViewportSettings;

use super::MapLight;
use crate::entities::Role;
use crate::session::OpenMap;

/// The rows that light something, by their IDs in the params of its area
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct DrawRows {
    pub light: i32,
    pub tone_map: i32,
    pub shadow: i32,
    pub tone_correct: i32,
    pub fog: i32,
}

impl DrawRows {
    /// The params that they are in, without the area
    pub const BANKS: [&str; 5] = ["LightBank", "ToneMapBank", "ShadowBank", "ToneCorrectBank", "FogBank"];

    /// As in [`BANKS`](Self::BANKS)
    pub fn in_order(self) -> [i32; 5] {
        [self.light, self.tone_map, self.shadow, self.tone_correct, self.fog]
    }
}

/// The rows that the parts of a map name
#[derive(Debug, Default, PartialEq)]
pub struct PartRows {
    pub parts: Vec<(u32, DrawRows)>,
    /// Those that most map pieces have, each param for itself
    pub most_used: DrawRows,
}

impl PartRows {
    pub fn of(map: &OpenMap) -> Self {
        let number =
            |id: u32, field: &str| map.value(id, field).ok().and_then(|value| value.as_integer()?.try_into().ok());
        let role = |id: u32| map.entity(id).ok().and_then(|entity| entity.role());
        let mut collisions = HashMap::new();
        for id in map.objects().iter().copied().filter(|id| role(*id) == Some(Role::Collision)) {
            collisions.entry(map.name_of(id).into_owned()).or_insert(id);
        }
        // Characters are lit like the ground that they stand on
        let light = |id: u32| {
            let is_character = matches!(role(id), Some(Role::Enemy | Role::DummyEnemy));
            let ground = match map.value(id, "CollisionName") {
                Ok(Value::String(name)) if is_character => collisions.get(&name).copied(),
                _ => None,
            };
            number(ground.unwrap_or(id), "LightID")
        };
        let rows = |id: u32| {
            let of = |field| number(id, field).unwrap_or_default();
            Some(DrawRows {
                light: light(id)?,
                tone_map: of("ToneMapID"),
                shadow: of("ShadowID"),
                tone_correct: of("ToneCorrectID"),
                fog: of("FogID"),
            })
        };
        let parts: Vec<_> = map.objects().iter().filter_map(|id| Some((*id, rows(*id)?))).collect();
        let pieces: Vec<_> =
            parts.iter().filter(|(id, _)| role(*id) == Some(Role::MapPiece)).map(|(_, rows)| *rows).collect();
        let most_used = |of: fn(&DrawRows) -> i32| {
            let mut counts = BTreeMap::<i32, usize>::new();
            pieces.iter().for_each(|rows| *counts.entry(of(rows)).or_default() += 1);
            // The lowest of those that are used as often
            counts.into_iter().rev().max_by_key(|(_, count)| *count).map_or(0, |(id, _)| id)
        };
        let most_used = DrawRows {
            light: most_used(|rows| rows.light),
            tone_map: most_used(|rows| rows.tone_map),
            shadow: most_used(|rows| rows.shadow),
            tone_correct: most_used(|rows| rows.tone_correct),
            fog: most_used(|rows| rows.fog),
        };
        Self { parts, most_used }
    }
}

/// `m02` of `m02_00_00_00`
pub fn area(map: &str) -> Option<String> {
    map.get(..3).map(str::to_ascii_lowercase)
}

/// The params of an area
pub struct DrawParams<'a> {
    banks: &'a ParamBanks,
    profile: LightingProfile,
    pub area: String,
}

impl<'a> DrawParams<'a> {
    /// `None` for an area without any
    pub fn of(project: &'a Project, map: &str) -> Result<Option<Self>> {
        let game = project.parts.get::<sb_project::project_model::ProjectModel>()?.descriptor.project_type;
        let profile = LightingProfile::of(game);
        let Some(area) = area(map).filter(|_| profile.has_draw_param_lighting) else { return Ok(None) };
        // They are loaded for the Param Editor
        let Ok(banks) = project.parts.get() else { return Ok(None) };
        let found = Self { banks, profile, area };
        Ok(found.bank("LightBank").is_some().then_some(found))
    }

    fn bank(&self, name: &str) -> Option<&'a ParamDoc> {
        self.banks.primary.get(&format!("{}_{name}", self.area))
    }

    fn row(&self, bank: &str, id: i32) -> Option<Row<'a>> {
        let doc = self.bank(bank)?;
        Some(Row { param: doc.param(), index: doc.rows_with_id(id).next()? })
    }

    /// The rows of one of the [`BANKS`](DrawRows::BANKS) with their names. `None` if the project doesn't have it.
    pub fn rows_of(&self, bank: &str) -> Option<impl Iterator<Item = (i32, &'a str)>> {
        let rows = self.bank(bank)?.param().rows().iter();
        Some(rows.map(|row| (row.id, row.name.as_deref().unwrap_or_default())))
    }

    pub fn has_light(&self, id: i32) -> bool {
        self.row("LightBank", id).is_some()
    }

    /// Those that the settings choose, if there are such, or `usual`
    pub fn chosen(&self, usual: DrawRows, settings: &ViewportSettings) -> DrawRows {
        let choose = |bank: &str, chosen: i32, usual| match chosen >= 0 && self.row(bank, chosen).is_some() {
            true => chosen,
            false => usual,
        };
        DrawRows {
            light: choose("LightBank", settings.Viewport_Map_DrawParam_Light_Row, usual.light),
            tone_map: choose("ToneMapBank", settings.Viewport_Map_DrawParam_ToneMap_Row, usual.tone_map),
            shadow: choose("ShadowBank", settings.Viewport_Map_DrawParam_Shadow_Row, usual.shadow),
            tone_correct: choose(
                "ToneCorrectBank",
                settings.Viewport_Map_DrawParam_ToneCorrect_Row,
                usual.tone_correct,
            ),
            fog: choose("FogBank", settings.Viewport_Map_DrawParam_Fog_Row, usual.fog),
        }
    }

    pub fn resolve(&self, rows: DrawRows) -> MapLight {
        let mut lighting = MapLighting { post_effects: self.profile.default_effects(), ..Default::default() };
        lighting.post_effects.glow.is_enabled = false;
        let mut sources = BTreeMap::new();
        let mut source = |fields: &[&'static str], bank: &str, row: &Row| {
            let row = &row.param.rows()[row.index];
            let text = format!("{}_{bank} #{} '{}'", self.area, row.id, row.name.as_deref().unwrap_or_default());
            sources.extend(fields.iter().map(|field| (*field, text.clone())));
        };
        let light = self.row("LightBank", rows.light);
        if let Some(row) = &light {
            row.read_lights(&mut lighting);
            lighting.env = row.env(&self.area);
            source(&LIGHT_FIELDS, "LightBank", row);
        }
        if let Some(row) = self.row("ToneMapBank", rows.tone_map) {
            row.read_tone_map(&mut lighting);
            let fields = [self.profile.exposure_field(), self.profile.auto_exposure_field()];
            source(&fields, "ToneMapBank", &row);
        }
        if let Some(row) = self.row("ShadowBank", rows.shadow) {
            row.read_shadow(&mut lighting.shadow);
        }
        if let Some(row) = self.row("ToneCorrectBank", rows.tone_correct) {
            lighting.tone_correction = row.tone_correction();
        }
        if let Some(row) = self.row("FogBank", rows.fog) {
            row.read_fog(&mut lighting);
        }
        // The shaders of characters take the three lights, and those of the map the cubes
        let mut models = MapLighting {
            post_effects: lighting.post_effects,
            shadow: lighting.shadow,
            tone_correction: lighting.tone_correction,
            exposure: lighting.exposure,
            auto_exposure: lighting.auto_exposure,
            middle_gray: lighting.middle_gray,
            ..Default::default()
        };
        if let Some(row) = &light {
            row.read_lights(&mut models);
        }
        lighting.models = Some(Box::new(models));
        let DrawRows { light, tone_map, shadow, tone_correct, fog } = rows;
        MapLight {
            file: format!(
                "{} Light {light}, ToneMap {tone_map}, Shadow {shadow}, ToneCorrect {tone_correct}, Fog {fog}",
                self.area
            ),
            lighting,
            sources,
            ..Default::default()
        }
    }
}

/// What the row of a light says, as the GPARAMs of other games call it
const LIGHT_FIELDS: [&str; 8] = [
    "Directional Light DiffColor0",
    "Directional Light SpecColor0",
    "Directional Light Angle0",
    "Directional Light DiffColor1",
    "Directional Light LocalLight DiffColor1",
    "Directional Light LocalLight DiffColor2",
    "Directional Light Hemi Color Up",
    "Directional Light Hemi Color Down",
];

struct Row<'a> {
    param: &'a Param,
    index: usize,
}

impl Row<'_> {
    fn get(&self, field: &str, usual: f32) -> f32 {
        let value = || self.param.value(self.index, self.param.column(field)?).ok()?.to_f32().ok();
        value().unwrap_or(usual)
    }

    /// Red, green and blue go to 255 and the intensity to 100
    fn color(&self, [r, g, b, a]: [&str; 4], intensity: f32) -> Vector4 {
        let [x, y, z] = [r, g, b].map(|field| self.get(field, 255.0) / 255.0);
        Vector4 { x, y, z, w: self.get(a, intensity) / 100.0 }
    }

    fn light_color(&self, end: &str) -> Vector4 {
        let fields = ["R", "G", "B", "A"].map(|part| format!("col{part}_{end}"));
        self.color(fields.each_ref().map(String::as_str), 0.0)
    }

    fn angle(&self, x: &str, y: &str) -> Vector2 {
        Vector2::new((-self.get(x, 0.0)).to_radians(), self.get(y, 0.0).to_radians())
    }

    fn read_lights(&self, lighting: &mut MapLighting) {
        let light = |number: &str| {
            let diffuse = self.light_color(number);
            DirectionalLight {
                angle: self.angle(&format!("degRotX_{number}"), &format!("degRotY_{number}")),
                diffuse,
                specular: Vector4::ZERO,
                is_enabled: diffuse.w > 0.0,
                follows_camera: false,
            }
        };
        // The highlights have a direction of their own in the game, which the renderer has no place for
        lighting.sun = DirectionalLight { specular: self.light_color("s"), ..light("0") };
        lighting.light1 = light("1");
        lighting.local_light1 = light("2");
        lighting.local_light2.is_enabled = false;
        lighting.hemi_up = self.light_color("u");
        lighting.hemi_down = self.light_color("d");
    }

    fn env(&self, area: &str) -> EnvLighting {
        let name = |start: &str, number: f32| {
            let number = number as i32;
            let sign = if number < 0 { "-" } else { "" };
            Some(format!("{start}_{area}_{sign}{:03}", number.unsigned_abs()))
        };
        EnvLighting {
            is_enabled: true,
            diffuse_texture: name("EnvDif", self.get("envDif", 0.0)),
            specular_textures: std::array::from_fn(|at| name("EnvSpc", self.get(&format!("envSpc_{at}"), at as f32))),
            diffuse_color: self.color(["envDif_colR", "envDif_colG", "envDif_colB", "envDif_colA"], 100.0),
            specular_color: self.color(["envSpc_colR", "envSpc_colG", "envSpc_colB", "envSpc_colA"], 100.0),
        }
    }

    fn read_tone_map(&self, lighting: &mut MapLighting) {
        let key = self.get("grayKeyValue", 0.18).max(1e-4);
        let min = self.get("minAdaptedLum", 0.1).max(1e-4);
        let max = self.get("maxAdapredLum", 0.2).max(min);
        // The exposure is key / luminance, with the luminance kept between the two. The exposure here is that in the middle.
        let exposure = key / (min * max).sqrt();
        lighting.exposure = exposure;
        lighting.auto_exposure = true;
        lighting.middle_gray = (key / exposure).log2();
        // The share that it moves by in a thirtieth of a second, of a rate per second
        let speed = 1.0 - (-self.get("adaptSpeed", 1.0).max(0.0) / 30.0).exp();
        let adapt = &mut lighting.post_effects.auto_exposure;
        adapt.adaption_min = (key / max / exposure).log2();
        adapt.adaption_max = (key / min / exposure).log2();
        adapt.light_adapt_speed = speed;
        adapt.dark_adapt_speed = speed;
        // So that the usual values, 20 and 50, are those of the GPARAMs. A guess.
        let bloom = &mut lighting.post_effects.bloom;
        let amount = self.get("bloomMul", 50.0);
        bloom.is_enabled = amount > 0.0;
        bloom.threshold = self.get("bloomBegin", 20.0) / 20.0;
        bloom.alpha = amount / 200.0;
    }

    fn read_shadow(&self, shadow: &mut ShadowSettings) {
        shadow.light_angle = Some(self.angle("lightDegRotX", "lightDegRotY"));
        shadow.density = (self.get("densityRatio", 100.0) / 100.0).clamp(0.0, 1.0);
        let near = self.get("beginDist", 0.0).max(0.1);
        let (fade_begin, fade) = (self.get("fadeBeginDist", 9999.0), self.get("fadeDist", -1.0));
        // Most end where they have faded out. For the others the nearer of the two counts.
        let end = Some(self.get("endDist", 300.0)).filter(|end| *end > 0.0).unwrap_or(fade_begin + fade.max(0.0));
        let mut fade_start = fade_begin.min(end);
        if fade_start >= end && fade > 0.0 {
            fade_start = (end - fade).max(near);
        }
        if end <= near {
            shadow.cascade_count = 0;
            return;
        }
        shadow.near = near;
        shadow.far_fade_start = fade_start;
        shadow.far_fade_distance = end - fade_start;
        // They reach some ten metres, so that the usual parts would be too large
        shadow.cascade_splits = Vector3::new(end * 0.1, end * 0.3, end * 0.6);
    }

    fn tone_correction(&self) -> ToneCorrection {
        let rgb = |start: &str| {
            let [x, y, z] = ["R", "G", "B"].map(|part| self.get(&format!("{start}{part}"), 1.0));
            Vector3 { x, y, z }
        };
        ToneCorrection {
            is_enabled: true,
            brightness: rgb("brightness"),
            contrast: rgb("contrast"),
            saturation: self.get("saturation", 1.0),
            hue: self.get("hue", 0.0),
        }
    }

    fn read_fog(&self, lighting: &mut MapLighting) {
        let fog = &mut lighting.post_effects.distance_fog;
        fog.begin = self.get("fogBeginZ", 0.0);
        fog.end = self.get("fogEndZ", 100.0);
        fog.max_density = (self.get("degRotW", 100.0) / 100.0).clamp(0.0, 1.0);
        let color = self.color(["colR", "colG", "colB", "colA"], 100.0);
        fog.color = Vector4 { x: color.x * color.x, y: color.y * color.y, z: color.z * color.z, w: color.w };
        fog.is_enabled = fog.max_density > 0.0 && fog.end > fog.begin;
    }
}

/// The lights of the parts whose own row isn't that of the view. The numbers go into
/// [`lighting_set`](sb_render::mesh_proxies::MeshLook::lighting_set).
#[derive(Debug, Default, PartialEq)]
pub struct PartLighting {
    /// Number 1 is the first of them
    pub sets: Vec<MapLighting>,
    /// Of the parts that have one
    pub of_parts: HashMap<u32, u8>,
}

impl PartLighting {
    /// `scene` is the row of the view. With more rows than there is room for, the rest are lit like the view.
    pub fn of(project: &Project, maps: &[&OpenMap], scene: (&str, i32)) -> Result<Self> {
        let mut known = HashMap::<(String, i32), Option<u8>>::new();
        let mut found = Self::default();
        for map in maps {
            let Some(params) = DrawParams::of(project, map.name())? else { continue };
            for (part, rows) in &map.derived(PartRows::of).parts {
                if (params.area.as_str(), rows.light) == scene || !params.has_light(rows.light) {
                    continue;
                }
                let set = *known.entry((params.area.clone(), rows.light)).or_insert_with(|| {
                    let number = u8::try_from(found.sets.len() + 1).ok()?;
                    (usize::from(number) < LightingSet::MAX).then(|| {
                        found.sets.push(params.resolve(DrawRows { light: rows.light, ..Default::default() }).lighting);
                        number
                    })
                });
                found.of_parts.extend(set.map(|set| (*part, set)));
            }
        }
        Ok(found)
    }
}
