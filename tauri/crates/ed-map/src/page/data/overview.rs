//! What a map holds, shown while no type is chosen (`MsbEntryView.Overview.cs`).

use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};

use sb_contract::list::VanillaStatus;
use sb_contract::{DocId, Project, Result};
use sb_maps::read::entity_id;
use sb_settings::Localization;
use serde::Serialize;
use ts_rs::TS;

use super::super::contents;
use super::checked::{problems, ModelUses};
use crate::check_search::{is_compared, vanilla_status, Problem, Severity};
use crate::entities::Places;
use crate::placement_rules::variations::{lot_counts, small_base_id, Appearance, RandomAppear};
use crate::session::{EntityKind, OpenMap};

const SHOWN_PROBLEMS: usize = 15;
const SHOWN_GAPS: usize = 5;
const SHOWN_MODELS: usize = 10;

/// An object to go to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "MapDataObject")]
pub struct NamedObject {
    pub object: u32,
    pub text: String,
}

/// Entity IDs that nothing uses, between some that are used.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "MapDataGap")]
pub struct Gap {
    pub from: u32,
    pub to: u32,
}

/// A variation of a map in Nightreign.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "MapDataVariation")]
pub struct Variation {
    pub variation: i32,
    pub parts: u32,
    /// How many of the lot results pick it. Null for a map that they don't place.
    pub lots: Option<u32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "MapDataRandomRow")]
pub struct RandomRow {
    pub row: i32,
    pub parts: u32,
    /// How many of a hundred sessions have the parts. Null when the param has no such row.
    pub slots: Option<u32>,
}

/// Which sessions of Nightreign have the parts of a map.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "MapDataPlacement")]
pub struct PlacedParts {
    pub parts: u32,
    /// Those that are there in every variation.
    pub always: u32,
    pub variations: Vec<Variation>,
    pub random: Vec<RandomRow>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "MapDataOverview")]
pub struct Overview {
    pub map: DocId,
    pub parts: u32,
    pub regions: u32,
    pub events: u32,
    pub models: u32,
    /// How many were added and changed since the game's own map. Null until that is read.
    pub added: Option<u32>,
    pub modified: Option<u32>,
    pub errors: u32,
    pub warnings: u32,
    /// The first ones, with errors before warnings.
    pub problems: Vec<NamedObject>,
    pub placement: Option<PlacedParts>,
    /// How many entity IDs are used, and the lowest and the highest.
    pub ids: u32,
    pub first_id: u32,
    pub last_id: u32,
    /// The widest ones.
    pub gaps: Vec<Gap>,
    pub unused_models: u32,
    /// The first of those that no part places.
    pub unused: Vec<NamedObject>,
    /// The models with the most parts, with their number.
    pub most_used: Vec<NamedObject>,
}

/// `Error: ` or `Warning: ` before what is wrong.
pub(super) fn line(words: &Localization, problem: &Problem) -> String {
    let key = match problem.severity {
        Severity::Error => "MAPDAT_Issue_Error",
        Severity::Warning => "MAPDAT_Issue_Warning",
    };
    words.format(key, &[&problem.message])
}

fn placement(project: &Project, map: &OpenMap) -> Option<PlacedParts> {
    let (mut parts, mut always) = (0, 0);
    let mut variations: BTreeMap<i32, u32> = BTreeMap::new();
    let mut random: BTreeMap<i32, u32> = BTreeMap::new();
    for (_, _, entry) in map.entries().filter(|(_, kind, _)| *kind == EntityKind::Part) {
        let Some(appearance) = Appearance::of(entry) else { continue };
        parts += 1;
        always += u32::from(appearance.variation < 0);
        for variation in appearance.variations(map.name()) {
            *variations.entry(variation).or_default() += 1;
        }
        if appearance.random_appear != 0 {
            *random.entry(appearance.random_appear).or_default() += 1;
        }
    }
    if parts == 0 {
        return None;
    }
    // A small base that no lot result places has no counts to show
    let base = small_base_id(map.name());
    let lots: Option<BTreeMap<i32, u32>> = base.and_then(|base| {
        let counts = lot_counts(project)?.into_iter().filter(|((map, _), _)| *map == base);
        let counts: BTreeMap<_, _> = counts.map(|((_, variation), count)| (variation, count as u32)).collect();
        (!counts.is_empty()).then_some(counts)
    });
    // Those that are picked but that no part has: the base is empty then
    for variation in lots.iter().flat_map(|lots| lots.keys()) {
        variations.entry(*variation).or_default();
    }
    let lots_of = |variation: &i32| Some(lots.as_ref()?.get(variation).copied().unwrap_or_default());
    let table = RandomAppear::of(project);
    Some(PlacedParts {
        parts,
        always,
        variations: variations
            .iter()
            .map(|(variation, parts)| Variation { variation: *variation, parts: *parts, lots: lots_of(variation) })
            .collect(),
        random: random
            .into_iter()
            .map(|(row, parts)| RandomRow { row, parts, slots: table.as_ref().and_then(|table| table.count(row)) })
            .collect(),
    })
}

/// Null when the view shows no open map.
pub(super) fn overview(project: &Project, view: u32) -> Result<Option<Overview>> {
    let Some(map) = contents::shown(project, view)? else { return Ok(None) };
    let words = project.shared.get::<Localization>();
    let places = Places::of(project, map);
    let count = |kind| map.of_kind(kind).count() as u32;

    let problems = problems(project, map, true)?;
    let errors = problems.all.iter().filter(|problem| problem.severity == Severity::Error).count();
    let shown = problems.all.iter().take(SHOWN_PROBLEMS).map(|problem| NamedObject {
        object: problem.object,
        text: format!("{}: {}", places.shown_name(problem.object), line(&words, problem)),
    });

    let ids = map.entries().filter_map(|(_, _, entry)| u32::try_from(entity_id(entry)?).ok());
    let ids: BTreeSet<u32> = ids.filter(|id| *id > 0).collect();
    let next = ids.iter().zip(ids.iter().skip(1)).filter(|(id, next)| *next - *id > 1);
    let mut gaps: Vec<_> = next.map(|(id, next)| Gap { from: id + 1, to: next - 1 }).collect();
    gaps.sort_by_key(|gap| Reverse(gap.to - gap.from));
    gaps.truncate(SHOWN_GAPS);

    let uses = ModelUses::of(map);
    let models = map.models().iter().map(|model| (*model, uses.parts(&map.name_of(*model)).len()));
    let (unused, mut used): (Vec<_>, Vec<_>) = models.partition(|(_, uses)| *uses == 0);
    used.sort_by_key(|(_, uses)| Reverse(*uses));

    let status = |status: VanillaStatus| {
        let is_it = |id: &&u32| vanilla_status(project, map, **id) == status;
        is_compared(project, map).then(|| map.objects().iter().filter(is_it).count() as u32)
    };
    Ok(Some(Overview {
        map: map.id(),
        parts: count(EntityKind::Part),
        regions: count(EntityKind::Region),
        events: count(EntityKind::Event),
        models: map.models().len() as u32,
        added: status(VanillaStatus::Added),
        modified: status(VanillaStatus::Modified),
        errors: errors as u32,
        warnings: (problems.all.len() - errors) as u32,
        problems: shown.collect(),
        placement: placement(project, map),
        ids: ids.len() as u32,
        first_id: ids.first().copied().unwrap_or_default(),
        last_id: ids.last().copied().unwrap_or_default(),
        gaps,
        unused_models: unused.len() as u32,
        unused: unused
            .iter()
            .take(SHOWN_MODELS)
            .map(|(object, _)| NamedObject { object: *object, text: map.name_of(*object).into_owned() })
            .collect(),
        most_used: used
            .iter()
            .take(SHOWN_MODELS)
            .map(|(object, uses)| NamedObject { object: *object, text: format!("{} ({uses})", map.name_of(*object)) })
            .collect(),
    }))
}
