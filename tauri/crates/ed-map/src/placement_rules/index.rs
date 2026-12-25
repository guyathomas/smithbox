use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use sb_contract::{Project, Result, TaskContext};
use sb_maps::read::{entity_id, entries, maps, MapReader};
use sb_msb::MsbEntry;
use sb_project::project_model::names::culture_key;
use sb_project::project_model::ProjectModel;
use sb_settings::{Localization, Settings};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::variations::{scenario_keys, Appearance};
use super::PlacementRules;
use crate::session::{EntityKind, MapSession};

/// A part that not every session has.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct SessionPart {
    pub map: String,
    pub name: String,
    /// `Asset` or `Enemy`.
    pub class: String,
    /// 0 when it has none.
    #[ts(type = "number")]
    pub entity_id: i64,
    pub appearance: Appearance,
    /// The keys of its scenario: of the place, of the condition, and the step.
    pub scenario: Option<[i32; 3]>,
}

/// The parts of all maps that not every session has, as they were when somebody looked last (`NrPlacementIndex`).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SessionParts {
    /// By the names of their maps, and in the order of those.
    pub parts: Vec<SessionPart>,
    /// In milliseconds since 1970.
    pub scanned_at: f64,
    /// The maps that were looked at.
    maps: Vec<String>,
}

/// Which parts to list.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum PartsWith {
    /// Those with this row of `RandomAppearParam`.
    RandomAppear(i32),
    /// Those with these three keys of `ScenarioPlacementParam`.
    Scenario([i32; 3]),
}

impl SessionPart {
    /// `None` for a part that is the same in every session.
    fn of(map: &str, part: &dyn MsbEntry) -> Option<Self> {
        let appearance = Appearance::of(part)?;
        let scenario = scenario_keys(part);
        if appearance.variation < 0 && appearance.random_appear == 0 && scenario.is_none() {
            return None;
        }
        Some(Self {
            map: map.to_owned(),
            name: part.name().to_owned(),
            class: part.kind().name.to_owned(),
            entity_id: entity_id(part).unwrap_or_default(),
            appearance,
            scenario,
        })
    }
}

impl SessionParts {
    /// `None` before the first scan.
    pub fn of(project: &Project) -> Result<Option<Arc<Self>>> {
        Ok(project.parts.get::<PlacementRules>()?.session_parts.clone())
    }

    pub fn with<'a>(&'a self, wanted: &'a PartsWith) -> impl Iterator<Item = &'a SessionPart> {
        self.parts.iter().filter(move |part| match wanted {
            PartsWith::RandomAppear(row) => part.appearance.random_appear == *row,
            PartsWith::Scenario(keys) => part.scenario == Some(*keys),
        })
    }

    /// How many parts of a map are there only in some of its variations, and among them in this one. `None` when the
    /// project doesn't have the map.
    pub fn count_in_variation(&self, map: &str, variation: i32) -> Option<usize> {
        let is_map = |name: &String| name.eq_ignore_ascii_case(map);
        let has = |part: &&SessionPart| part.appearance.variations(&part.map).any(|own| own == variation);
        let count = || self.parts.iter().filter(|part| is_map(&part.map)).filter(has).count();
        self.maps.iter().any(is_map).then(count)
    }
}

/// Looks through all maps: those that are open as they are in the editor, the others as they are saved. Nothing follows
/// the edits after it, until it runs again. A map that can't be read is left out.
pub fn scan(cx: &TaskContext) -> Result<()> {
    let (model, settings) =
        cx.read(|project| Ok((project.parts.get::<ProjectModel>()?.clone(), project.shared.get::<Settings>())))?;
    let text = sb_core::app_host::text(cx.shared());
    let words = cx.shared().get::<Localization>();
    let reader = MapReader::new(&model, &settings, &text);
    let mut all = maps(&model);
    all.sort_by_cached_key(|map| culture_key(&map.name));
    let mut parts = Vec::new();
    for (done, map) in all.iter().enumerate() {
        cx.progress(done, all.len())?;
        cx.message(words.format("PARAM_RandomAppear_Scanning", &[&done, &all.len()]));
        let open = cx.read(|project| {
            let open = project.parts.get::<MapSession>()?.find(&map.name);
            let of = |(_, entity): (u32, &crate::session::Entity)| SessionPart::of(&map.name, entity.entry()?);
            Ok(open.map(|open| open.of_kind(EntityKind::Part).filter_map(of).collect::<Vec<_>>()))
        })?;
        if let Some(open) = open {
            parts.extend(open);
            continue;
        }
        // The list of maps also has some without a file
        if !model.files.fs().exists(&map.path) {
            continue;
        }
        match reader.read(map) {
            Ok(file) => parts.extend(entries(file.parts()).filter_map(|part| SessionPart::of(&map.name, part))),
            Err(error) => tracing::error!("The parts of {} aren't listed: {error}", map.name),
        }
    }
    let scanned_at = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0.0, |time| time.as_secs_f64() * 1000.0);
    let maps = all.into_iter().map(|map| map.name).collect();
    let found = SessionParts { parts, scanned_at: scanned_at.floor(), maps };
    cx.edit(|project| {
        project.parts.get_mut::<PlacementRules>()?.session_parts = Some(Arc::new(found));
        Ok(())
    })
}
