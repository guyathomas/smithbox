//! Demon's Souls uses per-area DrawParam banks. Map pieces determine the scene's
//! defaults. Each other part can select a separate directional light row.
mod read;

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use ed_param::bank::{ParamBanks, ParamDoc};
use sb_contract::{DocId, Project};
use sb_fields::Value;
use sb_render::scene_pipeline::{LightingSet, SceneLight};
use sb_settings::ViewportSettings;

use super::environment::Environment;
use super::groups::field;
use super::snapshot::MapObjects;
use crate::entities::Role;
use crate::session::{EntityKind, OpenMap};

const BANKS: [&str; 6] = ["LightBank", "ToneMapBank", "ShadowBank", "ToneCorrectBank", "FogBank", "PointLightBank"];
const IDS: [&str; 5] = ["LightID", "ToneMapID", "ShadowID", "ToneCorrectID", "FogID"];

#[derive(Default)]
struct Row {
    name: String,
    values: BTreeMap<String, f32>,
}

#[derive(Default)]
struct Area {
    rows: [BTreeMap<i32, Row>; 6],
}

impl Area {
    fn read(&mut self, index: usize, doc: &ParamDoc) {
        let param = doc.param();
        let columns: Vec<_> = param
            .columns()
            .iter()
            .filter_map(|column| Some((param.field(column)?.internal_name.to_ascii_lowercase(), column)))
            .collect();
        for (i, row) in param.rows().iter().enumerate() {
            let mut values = BTreeMap::new();
            for (name, col) in &columns {
                if let Some(v) = param.value(i, col).ok().and_then(|v| v.to_f32().ok()) {
                    values.entry(name.clone()).or_insert(v);
                }
            }
            self.rows[index].entry(row.id).or_insert(Row { name: row.name.clone().unwrap_or_default(), values });
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub(super) struct Options {
    selected: [i32; 5],
    per_part: bool,
    points: bool,
}

impl From<&ViewportSettings> for Options {
    fn from(v: &ViewportSettings) -> Self {
        Self {
            selected: [
                v.Viewport_Map_DrawParam_Light_Row,
                v.Viewport_Map_DrawParam_ToneMap_Row,
                v.Viewport_Map_DrawParam_Shadow_Row,
                v.Viewport_Map_DrawParam_ToneCorrect_Row,
                v.Viewport_Map_DrawParam_Fog_Row,
            ],
            per_part: v.Viewport_Map_DrawParam_Per_Part,
            points: v.Viewport_Map_DrawParam_Point_Lights,
        }
    }
}

#[derive(Default, PartialEq)]
pub(super) struct Parts {
    area: String,
    name: String,
    defaults: [i32; 5],
    lights: Vec<(u32, i32)>,
    by_part: BTreeMap<u32, [i32; 5]>,
    points: Vec<(PointId, i32)>,
}

#[derive(Clone, Copy, PartialEq)]
pub(super) struct PointId {
    pub region: u32,
    pub event: u32,
    pub part: Option<u32>,
}

pub(super) struct Point {
    pub id: PointId,
    pub light: SceneLight,
}

fn most_used(counts: &BTreeMap<i32, u32>) -> i32 {
    counts.iter().min_by_key(|(id, n)| (std::cmp::Reverse(**n), **id)).map_or(0, |(&id, _)| id)
}

impl Parts {
    pub fn of(map: &OpenMap) -> Self {
        let mut parts = Self {
            area: map.name().get(..3).unwrap_or_default().to_ascii_lowercase(),
            name: map.name().to_ascii_lowercase(),
            ..Default::default()
        };
        let mut counts: [BTreeMap<i32, u32>; 5] = Default::default();
        let mut by_name = BTreeMap::new();
        let mut collisions = BTreeMap::new();
        let int = |id, name| i32::try_from(field(map.fields(id)?, name)?.as_integer()?).ok();
        let reference = |id, name| match field(map.fields(id)?, name)? {
            Value::String(s) if !s.is_empty() => Some(s),
            _ => None,
        };
        for (id, entity) in map.of_kind(EntityKind::Part) {
            let name = map.name_of(id).into_owned();
            by_name.entry(name.clone()).or_insert(id);
            if entity.role() == Some(Role::Collision) {
                collisions.entry(name).or_insert_with(|| int(id, IDS[0]).unwrap_or_default());
            }
        }
        for (id, entity) in map.of_kind(EntityKind::Part) {
            let inherited = match entity.role() {
                Some(Role::Enemy | Role::DummyEnemy) => {
                    reference(id, "CollisionName").and_then(|name| collisions.get(&name).copied())
                }
                _ => None,
            };
            let light = inherited.or_else(|| int(id, IDS[0])).unwrap_or_default();
            let mut rows = IDS.map(|name| int(id, name).unwrap_or_default());
            rows[0] = light;
            parts.by_part.insert(id, rows);
            parts.lights.push((id, light));
            if entity.role() == Some(Role::MapPiece) {
                for (column, value) in counts.iter_mut().zip(rows) {
                    *column.entry(value).or_default() += 1;
                }
            }
        }
        parts.defaults = counts.map(|hist| most_used(&hist));
        let regions: Vec<_> = map.of_kind(EntityKind::Region).map(|(id, _)| id).collect();
        for (event, _) in map.of_kind(EntityKind::Event) {
            let Some(index) = int(event, "PointLightID") else {
                continue;
            };
            let Some(&region) = regions.get(index as usize) else {
                continue;
            };
            let Some(row) = int(event, "PointLightBankID").filter(|i| *i >= 0) else {
                continue;
            };
            let part = reference(event, "PartName").and_then(|s| by_name.get(&s).copied());
            parts.points.push((PointId { region, event, part }, row));
        }
        parts
    }
}

#[derive(Default)]
pub(super) struct Banks {
    pub versions: Vec<(DocId, u64)>,
    areas: BTreeMap<String, Area>,
}

impl Banks {
    /// Read numeric fields once after a row edit. Visibility and selection changes
    /// only compare document versions.
    pub fn refresh(&mut self, project: &Project, maps: &[Arc<MapObjects>]) {
        let areas: BTreeSet<_> = maps.iter().filter_map(|map| map.draw.as_ref().map(|d| d.area.as_str())).collect();
        let mut docs = vec![];
        if let Ok(banks) = project.parts.get::<ParamBanks>() {
            for area in areas {
                for (index, name) in BANKS.iter().enumerate() {
                    if let Some(doc) = banks.primary.get(&format!("{area}_{name}")) {
                        docs.push((area, index, doc));
                    }
                }
            }
        }
        if docs.iter().map(|(_, _, d)| (d.id, d.changes())).eq(self.versions.iter().copied()) {
            return;
        }
        self.versions.clear();
        self.areas.clear();
        for (area, index, doc) in docs {
            self.versions.push((doc.id, doc.changes()));
            self.areas.entry(area.to_string()).or_default().read(index, doc);
        }
    }

    pub fn apply(&self, maps: &[Arc<Parts>], options: &Options, enabled: bool, target: &mut Environment) {
        if options.points {
            for parts in maps {
                let Some(bank) = self.areas.get(&parts.area) else {
                    continue;
                };
                for &(id, row) in &parts.points {
                    if let Some(row) = bank.rows[5].get(&row) {
                        target.points.push(Point { id, light: row.point() });
                    }
                }
            }
        }
        let Some((first, area)) = maps
            .iter()
            .filter_map(|map| Some((map, self.areas.get(&map.area)?)))
            .filter(|(_, area)| !area.rows[0].is_empty())
            .min_by_key(|(map, _)| &map.name)
        else {
            return;
        };
        target.details.map = Some(first.name.clone());
        target.details.most_used = first.defaults;
        target.details.by_part =
            Arc::new(maps.iter().flat_map(|map| map.by_part.iter().map(|(&k, &v)| (k, v))).collect());
        target.details.draw_rows =
            area.rows[..5].iter().map(|rows| rows.iter().map(|(&id, row)| (id, row.name.clone())).collect()).collect();
        if !enabled {
            return;
        }
        let rows = std::array::from_fn(|i| {
            let row = options.selected[i];
            if row >= 0 && area.rows[i].contains_key(&row) {
                row
            } else {
                first.defaults[i]
            }
        });
        target.selected = Some(area.resolve(&first.area, rows));
        if !options.per_part || options.selected[0] >= 0 {
            return;
        }
        let mut sets = BTreeMap::new();
        for map in maps {
            let Some(bank) = self.areas.get(&map.area) else {
                continue;
            };
            for &(id, light) in &map.lights {
                if (map.area == first.area && light == rows[0]) || !bank.rows[0].contains_key(&light) {
                    continue;
                }
                let set = *sets.entry((&map.area, light)).or_insert_with(|| {
                    if target.part_lighting.len() >= LightingSet::MAX - 1 {
                        return 0;
                    }
                    let resolved = bank.resolve(&map.area, [light, 0, 0, 0, 0]);
                    target.part_lighting.push(resolved.light);
                    target.part_lighting.len() as u8
                });
                if set > 0 {
                    target.part_sets.insert(id, set);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ties_choose_the_smallest_row_and_duplicates_share_a_light_set() {
        assert_eq!(most_used(&BTreeMap::from([(1, 2), (7, 4), (9, 4)])), 7);
        let mut area = Area::default();
        for i in [7, 9] {
            area.rows[0].insert(i, Row::default());
        }
        let banks = Banks { areas: BTreeMap::from([("m01".into(), area)]), ..Default::default() };
        let maps = [Arc::new(Parts {
            area: "m01".into(),
            defaults: [7, 0, 0, 0, 0],
            lights: vec![(1, 7), (2, 9), (3, 9), (4, 10)],
            ..Default::default()
        })];
        let mut options = Options::from(&ViewportSettings::default());
        let mut target = Environment::default();
        banks.apply(&maps, &options, true, &mut target);
        assert_eq!(target.details.most_used, [7, 0, 0, 0, 0]);
        assert_eq!(target.part_lighting.len(), 1);
        assert_eq!(target.part_sets, BTreeMap::from([(2, 1), (3, 1)]));
        options.selected = [989; 5];
        let mut stale = Environment::default();
        banks.apply(&maps, &options, true, &mut stale);
        assert_eq!(target.selected.as_ref().unwrap().file, stale.selected.as_ref().unwrap().file);
        options.selected[0] = 9;
        let mut manual = Environment::default();
        banks.apply(&maps, &options, true, &mut manual);
        assert!(manual.part_sets.is_empty());
        assert!(manual.selected.unwrap().file.starts_with("m01 Light 9,"));
    }
}
