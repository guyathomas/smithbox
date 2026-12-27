//! What the check before a save says about the entries of a map, and how many objects use each (`MsbEntryView.Checks.cs`).

use std::collections::HashMap;
use std::sync::Arc;

use sb_contract::{Project, Result};
use sb_maps::read::entity_id;
use sb_settings::Localization;

use super::super::Lists;
use crate::check_search::{check_maps, Problem, ProblemKind, Severity};
use crate::entities::{Places, References};
use crate::session::{EntityKind, OpenMap};

/// Kept until the map changes, as a check looks at every entry.
#[derive(Debug, Clone)]
pub(in super::super) struct Checked {
    changes: u64,
    problems: Arc<Problems>,
}

#[derive(Debug)]
pub(super) struct Problems {
    /// In the order of the check: errors come first.
    pub all: Vec<Problem>,
    /// By object, as positions in `all`.
    by_object: HashMap<u32, Vec<usize>>,
}

/// `again` also when the map didn't change: the params it looks at may have.
pub(super) fn problems(project: &Project, map: &OpenMap, again: bool) -> Result<Arc<Problems>> {
    let lists = project.parts.get::<Lists>()?;
    let known = lists.checked.lock().get(&map.id().0).filter(|known| known.changes == map.changes() && !again).cloned();
    if let Some(known) = known {
        return Ok(known.problems);
    }
    let mut all = check_maps(project, Some(&[map.name().to_owned()]))?;
    add_first_duplicates(project, map, &mut all);
    all.sort_by_key(|problem| problem.severity);
    let mut by_object: HashMap<u32, Vec<usize>> = HashMap::new();
    for (at, problem) in all.iter().enumerate() {
        by_object.entry(problem.object).or_default().push(at);
    }
    let problems = Arc::new(Problems { all, by_object });
    let mut checked = lists.checked.lock();
    checked.retain(|map, _| {
        project.parts.get::<crate::session::MapSession>().is_ok_and(|maps| maps.map(sb_contract::DocId(*map)).is_ok())
    });
    checked.insert(map.id().0, Checked { changes: map.changes(), problems: problems.clone() });
    Ok(problems)
}

/// The check names every object after the first with the same entity ID. Here the first one gets the warning too, as it
/// is as wrong as they are.
fn add_first_duplicates(project: &Project, map: &OpenMap, problems: &mut Vec<Problem>) {
    let id_of = |object: u32| entity_id(map.fields(object)?);
    let mut others: HashMap<i64, u32> = HashMap::new();
    for problem in problems.iter().filter(|problem| problem.kind == ProblemKind::DuplicateEntityID) {
        if let Some(id) = id_of(problem.object) {
            others.entry(id).or_insert(problem.object);
        }
    }
    let words = project.shared.get::<Localization>();
    let places = Places::of(project, map);
    for object in map.objects() {
        let kind = map.entity(*object).map(|entity| entity.kind());
        if !matches!(kind, Ok(EntityKind::Part | EntityKind::Region | EntityKind::Event)) {
            continue;
        }
        // The first with an ID settles it: all others have their warning
        let Some((id, other)) = id_of(*object).and_then(|id| others.remove_entry(&id)) else { continue };
        let message = words.format("MAP_SaveCheck_Issue_Duplicate_Entity_ID", &[&id, &places.shown_name(other)]);
        problems.push(Problem {
            map: map.name().to_owned(),
            object: *object,
            kind: ProblemKind::DuplicateEntityID,
            severity: Severity::Warning,
            path: None,
            message,
        });
    }
}

impl Problems {
    pub fn of(&self, object: u32) -> impl Iterator<Item = &Problem> {
        self.by_object.get(&object).into_iter().flatten().map(|at| &self.all[*at])
    }

    /// The worst that is wrong with an object.
    pub fn severity(&self, object: u32) -> Option<Severity> {
        self.of(object).map(|problem| problem.severity).min()
    }
}

/// The parts that place each model, by its name.
#[derive(Debug)]
pub(super) struct ModelUses(HashMap<String, Vec<u32>>);

impl ModelUses {
    pub fn of(map: &OpenMap) -> Arc<Self> {
        map.derived(|map| {
            let mut uses: HashMap<String, Vec<u32>> = HashMap::new();
            for (id, _) in map.of_kind(EntityKind::Part) {
                if let Some(model) = map.value(id, "ModelName").ok().and_then(|name| name.as_str().map(str::to_owned)) {
                    uses.entry(model).or_default().push(id);
                }
            }
            uses.remove("");
            Self(uses)
        })
    }

    pub fn parts(&self, model: &str) -> &[u32] {
        self.0.get(model).map_or(&[], Vec::as_slice)
    }
}

/// The objects that refer to an entry: for a model the parts that place it.
pub(super) struct Uses {
    references: Arc<References>,
    models: Arc<ModelUses>,
}

impl Uses {
    pub fn new(map: &OpenMap) -> Self {
        Self { references: References::of(map), models: ModelUses::of(map) }
    }

    pub fn of(&self, map: &OpenMap, object: u32) -> &[u32] {
        match map.entity(object).map(|entity| entity.kind()) {
            Ok(EntityKind::Models) => self.models.parts(&map.name_of(object)),
            _ => self.references.to(object),
        }
    }
}
