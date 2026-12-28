//! What the tool for the look of a viewport asks about the light of its maps: which files there are to choose, and what they say.
//! Package `renderer-rendering-tool` (`docs/packages/renderer-rendering-tool.md`). What is chosen are settings.

#[cfg(test)]
mod tests;
mod values;

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use ed_param::bank::ParamBanks;
use sb_contract::{Project, ProjectType, Registry, Result};
use sb_fields::Value;
use sb_project::project_model::{containers_game, read_options, FileKind, ProjectModel};
use sb_render::scene_pipeline::{ColorGradingLuts, LightingProfile, LutFiles, MapLighting};
use sb_settings::{Localization, Settings, ViewportSettings};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

pub use values::{EffectValue, LightValue, LightValues};

use crate::entities::Places;
use crate::lighting::draw_params::{DrawParams, DrawRows, PartLighting, PartRows};
use crate::lighting::environment::{
    borrowed_map, borrowed_settings, can_borrow, default_map, maps_with_volumes, median_volume, summaries,
    BorrowedVolume,
};
use crate::lighting::files::{area, AreaFiles, StoredGparams};
use crate::lighting::volumes::{has_volumes, volume_of, BakedVolumes, Bakes};
use crate::lighting::MapLight;
use crate::scene::light_files::{LightFiles, SharedLight};
use crate::session::{EntityKind, MapSession, MapViews, OpenMap};

pub fn register(r: &mut Registry) {
    r.query("map/rendering/light", light);
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[ts(rename = "AskViewLight")]
#[serde(rename_all = "camelCase")]
struct AskLight {
    /// Of the Map Editor. `null` for the light that the other editors borrow from a map.
    view: Option<u32>,
    /// With what the files say, which takes longer
    with_values: bool,
}

/// What lights a viewport in Game mode, and what there is to choose
#[derive(Debug, Clone, Default, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ViewLight {
    /// Of the view, or the borrowed one
    pub maps: Vec<String>,
    pub gparams: Option<GparamChoice>,
    pub draw_params: Option<DrawParamChoice>,
    pub volumes: Option<VolumesInMaps>,
    pub borrowed: Option<BorrowedLight>,
    /// The hours that the game has light for
    pub times: Vec<TimeOfDay>,
    /// The volumes can follow the time of day
    pub can_follow_time: bool,
    pub lightmaps: Option<LightmapSource>,
    /// The ID of the light in GPARAMs that characters have
    pub model_set: i32,
    pub values: Vec<LightValues>,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
pub struct TimeOfDay {
    pub hours: f32,
    pub name: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
pub enum LightmapSource {
    /// Beside the maps
    Files,
    /// The materials of map pieces have them
    Materials,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct GparamChoice {
    /// Of the areas of the maps, the plain ones first
    pub files: Vec<String>,
    /// All others
    pub others: Vec<String>,
    pub weathers: Vec<Weather>,
    /// What the collision that is selected asks for, as in the game when the player stands on it
    pub of_collision: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
pub struct Weather {
    pub number: i32,
    /// `null` if the params have none for it
    pub name: Option<String>,
}

/// The light of Demon's Souls
#[derive(Debug, Clone, Default, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct DrawParamChoice {
    /// The one of the maps that lights the view. `null` if none has draw params.
    pub map: Option<String>,
    pub banks: Vec<DrawBank>,
    pub selected: Option<PartDrawRows>,
    /// How many parts have a light of their own, and how many such lights there are
    pub lit_parts: u32,
    pub lights: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct DrawBank {
    /// `LightBank`, `ToneMapBank`, `ShadowBank`, `ToneCorrectBank` or `FogBank`
    pub name: &'static str,
    /// `m02_LightBank`
    pub param: String,
    /// The row that most map pieces have
    pub usual: i32,
    /// `null` if the project doesn't have the param
    pub rows: Option<Vec<DrawRow>>,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
pub struct DrawRow {
    pub id: i32,
    pub name: String,
}

/// The rows of the part that is selected, in the order of the banks
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
pub struct PartDrawRows {
    pub name: String,
    pub rows: [i32; 5],
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct VolumesInMaps {
    /// The times of day that are shown, when they follow that of the map
    pub follows: Option<Follows>,
    pub maps: Vec<VolumesInMap>,
    /// Boxes without a volume, and those of them that the game leaves out
    pub unlinked: u32,
    pub skipped: u32,
}

/// From one bake to the next
#[derive(Debug, Clone, Copy, PartialEq, Serialize, TS)]
pub struct Follows {
    pub from: u32,
    pub to: u32,
    /// How far it is, from 0 to 1
    pub amount: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct VolumesInMap {
    pub map: String,
    /// How many are baked for the bake of the settings
    pub baked: u32,
    pub boxes: u32,
    /// The boxes whose volume is there
    pub linked: u32,
}

/// The light of a map for editors without maps
#[derive(Debug, Clone, Default, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct BorrowedLight {
    pub map: Option<String>,
    pub default_map: Option<&'static str>,
    /// Those with volumes
    pub maps: Vec<String>,
    pub volumes: Vec<BakedVolume>,
    /// The one that is taken without a choice
    pub usual: Option<i32>,
    /// What is around the models now, and for which bake
    pub volume: Option<i32>,
    pub bake: Option<u32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, TS)]
pub struct BakedVolume {
    pub id: i32,
    pub bakes: u32,
    /// The mean of its light
    pub light: f32,
}

fn count(number: usize) -> u32 {
    u32::try_from(number).unwrap_or(u32::MAX)
}

fn light(project: &Project, ask: AskLight) -> Result<ViewLight> {
    let model = project.parts.get::<ProjectModel>()?;
    let game = model.descriptor.project_type;
    let settings = project.shared.get::<Settings>();
    let texts = project.shared.get::<Localization>();
    let about = About {
        project,
        model,
        game,
        profile: LightingProfile::of(game),
        settings: &settings.viewport,
        texts: &texts,
        files: SharedLight::of(project)?,
        with_values: ask.with_values,
    };
    let mut light = match ask.view {
        Some(view) => about.of_view(view)?,
        None => about.borrowed()?,
    };
    light.model_set = crate::lighting::gparams::MODEL_SET;
    if about.profile.has_timezones && light.gparams.is_some() {
        let names = MapLighting::TIMEZONE_NAMES.iter().map(|name| texts.get(name).to_owned());
        let times = MapLighting::TIME_KEYS.into_iter().zip(names);
        light.times = times.map(|(hours, name)| TimeOfDay { hours, name }).collect();
    }
    light.can_follow_time = game == ProjectType::ER && light.volumes.is_some();
    light.lightmaps = match game {
        _ if about.profile.has_dol_lightmaps => Some(LightmapSource::Files),
        ProjectType::DES => Some(LightmapSource::Materials),
        _ => None,
    };
    Ok(light)
}

struct About<'a> {
    project: &'a Project,
    model: &'a ProjectModel,
    game: ProjectType,
    profile: LightingProfile,
    settings: &'a ViewportSettings,
    texts: &'a Localization,
    files: Arc<LightFiles>,
    with_values: bool,
}

impl About<'_> {
    fn of_view(&self, view: u32) -> Result<ViewLight> {
        let session = self.project.parts.get::<MapSession>()?;
        let selected = self.project.parts.get::<MapViews>()?.get(view)?.objects();
        let mut maps: Vec<&OpenMap> = session.maps().iter().filter(|map| map.view() == view).collect();
        maps.sort_by_key(|map| map.name().to_ascii_lowercase());
        let names: Vec<&str> = maps.iter().map(|map| map.name()).collect();
        let mut light = ViewLight { maps: names.iter().map(|name| (*name).to_owned()).collect(), ..Default::default() };
        if self.profile.has_draw_param_lighting {
            let (choice, values) = self.draw_params(&maps, selected)?;
            (light.draw_params, light.values) = (Some(choice), values);
        } else if self.profile.is_supported {
            let mut choice = self.gparams(&names)?;
            choice.of_collision =
                selected.iter().find_map(|object| self.collision_file(session, *object).transpose()).transpose()?;
            light.gparams = Some(choice);
            for map in names.iter().filter(|_| self.with_values) {
                light.values.extend(self.values(map, self.settings)?);
            }
        }
        if has_volumes(self.game) {
            light.volumes = Some(self.volumes(&maps));
        }
        Ok(light)
    }

    fn borrowed(&self) -> Result<ViewLight> {
        if !can_borrow(self.game) {
            return Ok(ViewLight::default());
        }
        let map = borrowed_map(self.project, self.settings)?;
        let baked = map.as_deref().map(|map| self.baked(map));
        let volumes = baked.as_deref().map(summaries).unwrap_or_default();
        let shown = baked.as_deref().and_then(|baked| BorrowedVolume::of(self.game, baked, self.settings));
        let values = match map.as_deref().filter(|_| self.with_values) {
            Some(map) => self.values(map, &borrowed_settings(self.settings))?,
            None => None,
        };
        Ok(ViewLight {
            maps: map.iter().cloned().collect(),
            gparams: Some(self.gparams(&map.as_deref().into_iter().collect::<Vec<_>>())?),
            volumes: Some(VolumesInMaps { follows: self.follows(), ..Default::default() }),
            borrowed: Some(BorrowedLight {
                default_map: default_map(self.game),
                maps: maps_with_volumes(self.model),
                usual: median_volume(&volumes),
                volume: shown.map(|shown| shown.place.volume),
                bake: shown.map(|shown| shown.bakes.from),
                volumes: volumes
                    .into_iter()
                    .map(|volume| BakedVolume { id: volume.id, bakes: count(volume.bakes), light: volume.light })
                    .collect(),
                map,
            }),
            values: values.into_iter().collect(),
            ..Default::default()
        })
    }

    fn baked(&self, map: &str) -> Arc<BakedVolumes> {
        self.files.volumes.now(map, || BakedVolumes::read(self.model, map))
    }

    fn luts(&self, options: &sb_containers::ReadOptions) -> Option<Arc<ColorGradingLuts>> {
        if self.profile.luts == LutFiles::None {
            return None;
        }
        (*self.files.luts.now("", || ColorGradingLuts::load(self.model, options))).clone()
    }

    fn values(&self, map: &str, settings: &ViewportSettings) -> Result<Option<LightValues>> {
        let stored: &StoredGparams = &self.files.gparams;
        let options = read_options(containers_game(self.game)?, &self.project.shared.get::<Settings>());
        let light = MapLight::of(self.project, map, settings, |name| stored.get_with(self.model, name, &options))?;
        let luts = self.luts(&options);
        Ok(light.map(|light| values::values(self.texts, self.game, map, &light, luts.as_deref(), settings)))
    }

    fn gparams(&self, maps: &[&str]) -> Result<GparamChoice> {
        let (mut files, mut known) = (Vec::new(), BTreeSet::new());
        for map in maps {
            let of_area = AreaFiles::of(self.project, map)?.map(|files| files.all()).unwrap_or_default();
            files.extend(of_area.into_iter().filter(|file| known.insert(file.to_ascii_lowercase())));
        }
        let all = self.model.locator.list(FileKind::Gparams).iter();
        let all: BTreeMap<_, _> = all.map(|file| (file.name.to_ascii_lowercase(), &file.name)).collect();
        let mut weathers: BTreeSet<i32> =
            files.iter().filter(|file| file.len() == 11).filter_map(|file| file.get(9..11)?.parse().ok()).collect();
        // Elden Ring has some for all maps
        let overlay = |name: &String| -> Option<i32> {
            name.strip_prefix("m00_00_")?.strip_suffix("_weatheroutdoor")?.parse().ok()
        };
        weathers.extend(all.keys().filter_map(overlay).filter(|_| !maps.is_empty()));
        weathers.retain(|weather| *weather > 0);
        Ok(GparamChoice {
            files,
            others: all.into_iter().filter(|(key, _)| !known.contains(key)).map(|(_, name)| name.clone()).collect(),
            weathers: weathers.into_iter().map(|number| Weather { number, name: self.weather_name(number) }).collect(),
            of_collision: None,
        })
    }

    fn weather_name(&self, number: i32) -> Option<String> {
        let params = self.project.parts.get::<ParamBanks>().ok()?.primary.get("WeatherParam")?;
        let param = params.param();
        let column = param.column("GparamId")?;
        let is_it = |row: &usize| {
            let value = param.value(*row, column).ok().and_then(|value| value.to_f64().ok());
            value == Some(f64::from(number))
        };
        let mut names = Vec::new();
        for row in (0..param.rows().len()).filter(is_it) {
            let row = &param.rows()[row];
            let name = row.name.as_deref().filter(|name| !name.trim().is_empty());
            let name = name.map_or_else(|| row.id.to_string(), str::to_owned);
            if !names.contains(&name) {
                names.push(name);
            }
        }
        (!names.is_empty()).then(|| names.join(", "))
    }

    /// The GPARAM that a collision names by its number in the area. `None` for what isn't one, and for a file that isn't there.
    fn collision_file(&self, session: &MapSession, object: u32) -> Result<Option<String>> {
        let map = session.map_of(object)?;
        let Some(number) = scene_gparam(map, object).filter(|number| *number <= 99) else { return Ok(None) };
        let Some(area) = area(self.project, map.name()) else { return Ok(None) };
        let name = format!("{area}_{:02}00", number.max(0));
        let files = AreaFiles::of(self.project, map.name())?.map(|files| files.all()).unwrap_or_default();
        Ok(files.into_iter().find(|file| file.eq_ignore_ascii_case(&name)))
    }

    fn follows(&self) -> Option<Follows> {
        Bakes::follow_time(self.game, self.settings).then(|| {
            let (from, to, amount) = MapLighting::timezones_at(self.settings.Viewport_Map_Lighting_Hours);
            Follows { from: from as u32, to: to as u32, amount }
        })
    }

    fn volumes(&self, maps: &[&OpenMap]) -> VolumesInMaps {
        let mut found = VolumesInMaps { follows: self.follows(), ..Default::default() };
        let bake = u32::try_from(self.settings.Viewport_GI_Bake).unwrap_or_default();
        for map in maps {
            let (baked, places) = (self.baked(map.name()), Places::of(self.project, map));
            let mut summary = VolumesInMap {
                map: map.name().to_owned(),
                baked: count(baked.of_bake(bake).count()),
                boxes: 0,
                linked: 0,
            };
            for (id, _) in map.of_kind(EntityKind::Region) {
                if places.property(id, "EnvMapNumber").is_none() {
                    continue;
                }
                summary.boxes += 1;
                match volume_of(&places, self.game, id) {
                    Some((volume, _)) => summary.linked += u32::from(baked.has(volume)),
                    None => {
                        found.unlinked += 1;
                        found.skipped += u32::from(is_skipped(&places, self.game, id));
                    }
                }
            }
            found.maps.push(summary);
        }
        found
    }

    fn draw_params(&self, maps: &[&OpenMap], selected: &[u32]) -> Result<(DrawParamChoice, Vec<LightValues>)> {
        let mut choice = DrawParamChoice::default();
        let mut lit = None;
        for map in maps {
            if let Some(params) = DrawParams::of(self.project, map.name())? {
                lit = Some((*map, params));
                break;
            }
        }
        let Some((map, params)) = lit else { return Ok((choice, Vec::new())) };
        choice.map = Some(map.name().to_owned());
        let rows = map.derived(PartRows::of);
        for (name, usual) in DrawRows::BANKS.into_iter().zip(rows.most_used.in_order()) {
            let named = |(id, name): (i32, &str)| DrawRow { id, name: name.to_owned() };
            choice.banks.push(DrawBank {
                name,
                param: format!("{}_{name}", params.area),
                usual,
                rows: params.rows_of(name).map(|rows| rows.map(named).collect()),
            });
        }
        let part = |object: &u32| {
            let map = maps.iter().find(|map| map.entity(*object).is_ok())?;
            let rows = map.derived(PartRows::of);
            let (_, of_part) = rows.parts.iter().find(|(part, _)| part == object)?;
            Some(PartDrawRows { name: map.name_of(*object).into_owned(), rows: of_part.in_order() })
        };
        choice.selected = selected.iter().find_map(part);
        let chosen = params.chosen(rows.most_used, self.settings);
        if self.settings.Viewport_Map_DrawParam_Per_Part && self.settings.Viewport_Map_DrawParam_Light_Row < 0 {
            let of_parts = PartLighting::of(self.project, maps, (&params.area, chosen.light))?;
            (choice.lit_parts, choice.lights) = (count(of_parts.of_parts.len()), count(of_parts.sets.len()));
        }
        let mut values = Vec::new();
        if self.with_values {
            let light = params.resolve(chosen);
            values.push(values::values(self.texts, self.game, map.name(), &light, None, self.settings));
        }
        Ok((choice, values))
    }
}

/// The game doesn't look at a box whose name can't have a number, or at another shape
fn is_skipped(places: &Places, game: ProjectType, id: u32) -> bool {
    let has_right_name =
        matches!(places.property(id, "Name"), Some(Value::String(name)) if name.encode_utf16().count() == 10);
    let is_box = matches!(places.property(id, "Shape"), Some(Value::Object(shape)) if shape.ty.name.ends_with("+Box"));
    matches!(game, ProjectType::ER | ProjectType::NR) && !(is_box && has_right_name)
}

/// What `SceneGparam...` of a part says, whatever it is called in the game
fn scene_gparam(map: &OpenMap, object: u32) -> Option<i32> {
    let fields = map.fields(object)?;
    let ty = fields.object_type();
    (0..ty.fields.len()).find_map(|index| match fields.get_at(index)? {
        Value::Object(scene) if scene.ty.name.contains("SceneGparam") => {
            let number = scene.get("GparamSubID_Base").or_else(|| scene.get("Unk18"))?;
            i32::try_from(number.as_integer()?).ok()
        }
        _ => None,
    })
}
