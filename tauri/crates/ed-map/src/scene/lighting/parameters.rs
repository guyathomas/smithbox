//! Only the regulation rows used by lighting are read under the project lock. The rest
//! of the work can run off the UI thread alongside resource loading.
use std::collections::{BTreeMap, BTreeSet};

use ed_param::bank::ParamBanks;
use ed_preview::composition::FieldRow;
use sb_contract::{DocId, Project};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Parameters {
    refs: BTreeMap<i32, i32>,
    wet: BTreeSet<i32>,
    weather: BTreeMap<i32, Vec<String>>,
    pub versions: Vec<(DocId, u64)>,
}

impl Parameters {
    pub(crate) fn current(&self, project: &Project) -> bool {
        let Ok(banks) = project.parts.get::<ParamBanks>() else { return self.versions.is_empty() };
        ["GparamRefSettings", "WeatherParam"]
            .into_iter()
            .filter_map(|name| banks.primary.get(name).map(|doc| (doc.id, doc.changes())))
            .eq(self.versions.iter().copied())
    }

    pub fn of(project: &Project) -> Self {
        let mut result = Self::default();
        let Ok(banks) = project.parts.get::<ParamBanks>() else { return result };
        if let Some(doc) = banks.primary.get("GparamRefSettings") {
            result.versions.push((doc.id, doc.changes()));
            for row in FieldRow::all(doc.param()) {
                let Some(target) = row.value("RefTargetMapId").and_then(|v| v.to_i32().ok()) else { continue };
                if target >= 0 {
                    result.refs.entry(row.id()).or_insert(target);
                }
            }
        }
        if let Some(doc) = banks.primary.get("WeatherParam") {
            result.versions.push((doc.id, doc.changes()));
            for row in FieldRow::all(doc.param()) {
                let Some(weather) = row.value("GparamId").and_then(|v| v.to_i32().ok()).filter(|n| *n > 0) else {
                    continue;
                };
                if row.float("WetTime") > 0.0 {
                    result.wet.insert(weather);
                }
                let name = row
                    .name()
                    .filter(|s| !s.trim().is_empty())
                    .map(str::to_string)
                    .unwrap_or_else(|| row.id().to_string());
                let names = result.weather.entry(weather).or_default();
                if !names.contains(&name) {
                    names.push(name);
                }
            }
        }
        result
    }

    pub fn area(&self, map: &str) -> Option<String> {
        let fallback = map.get(..6)?;
        let Some(id) = map
            .get(..12)
            .filter(|s| s.starts_with(['m', 'M']))
            .and_then(|s| s[1..].replace('_', "").parse::<i32>().ok())
        else {
            return Some(fallback.to_ascii_lowercase());
        };
        let target = self.refs.get(&id).copied().unwrap_or(id);
        let aa = target / 1_000_000;
        let bb = if matches!(aa, 60 | 61) { 0 } else { target / 10000 % 100 };
        Some(format!("m{aa:02}_{bb:02}"))
    }

    pub fn wetness(&self, weather: i32) -> f32 {
        if self.wet.contains(&weather) {
            1.0
        } else {
            0.0
        }
    }

    pub fn weather_name(&self, weather: i32) -> Option<String> {
        Some(self.weather.get(&weather)?.join(", "))
    }
}

#[test]
fn area_follows_regulation_redirects_before_collapsing_world_tiles() {
    let params = Parameters {
        refs: BTreeMap::from([(10_01_00_00, 60_50_45_02), (60_40_41_00, 15_01_00_00)]),
        ..Default::default()
    };
    for (source, expected) in
        [("m10_01_00_00", "m60_00"), ("m60_40_41_00", "m15_01"), ("m61_10_55_12", "m61_00"), ("m22_05_00_00", "m22_05")]
    {
        assert_eq!(params.area(source).as_deref(), Some(expected));
    }
}
