use std::collections::{HashMap, HashSet};

use ed_param::bank::ParamBanks;
use sb_contract::{Project, ProjectType, Result};
use sb_maps::read::{entity_id, MapEntry};
use sb_msb::ParamId;
use sb_project::project_model::ProjectModel;
use sb_settings::{Localization, Settings};
use serde::Serialize;
use ts_rs::TS;

use super::connects::check_connects;
use crate::entities::{own_field, visit_references, Places, Targets};
use crate::placement_rules::variations::{self, Appearance, RandomAppear};
use crate::session::{EntityData, EntityKind, MapSession, OpenMap};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, TS)]
pub enum Severity {
    /// The map can't be saved, or the game can't use it.
    Error,
    /// Probably a mistake.
    Warning,
}

/// What is wrong, in the order it is listed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, TS)]
pub enum ProblemKind {
    BrokenReference,
    DS2DuplicateID,
    DuplicateName,
    DuplicateEntityID,
    MissingParamRow,
    ConnectCollision,
    SessionPlacement,
}

/// Something wrong with an object of a map (`MapCheckIssue`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
pub struct Problem {
    pub map: String,
    pub object: u32,
    pub kind: ProblemKind,
    pub severity: Severity,
    /// The field with a broken reference, such as `PartNames[2]`. The user can clear it.
    pub path: Option<String>,
    /// A line in the user's language.
    pub message: String,
}

/// Param rows that map objects name, by the field that has the ID.
const PARAM_FIELDS: [(&str, &str); 4] = [
    ("ThinkParamID", "NpcThinkParam"),
    ("NPCParamID", "NpcParam"),
    ("CharaInitID", "CharaInitParam"),
    ("ChameleonParamID", "MapMimicryEstablishmentParam"),
];

/// Looks for what keeps open maps from being saved or is probably a mistake (`MapCheck.Run`): in all of them, or in those
/// with these names. Errors come first, and then it goes by map, kind and the order of the objects.
pub fn check_maps(project: &Project, names: Option<&[String]>) -> Result<Vec<Problem>> {
    let is_wanted = |map: &&OpenMap| names.is_none_or(|names| names.iter().any(|name| name == map.name()));
    let words = project.shared.get::<Localization>();
    let mut problems = Vec::new();
    for map in project.parts.get::<MapSession>()?.maps().iter().filter(is_wanted) {
        let mut check = Check { project, map, words: &words, problems: &mut problems };
        check.references();
        check.duplicate_names();
        check.duplicate_entity_ids();
        check.param_rows();
        check_connects(&mut check)?;
        check.session_placement()?;
        check.row_ids();
    }
    problems.sort_by(|a, b| (a.severity, &a.map, a.kind).cmp(&(b.severity, &b.map, b.kind)));
    Ok(problems)
}

/// Whether the user's settings keep a map with these from being saved.
pub fn stops_save(project: &Project, problems: &[Problem]) -> bool {
    let is_strict = project.shared.get::<Settings>().map_editor.MapEditor_SaveCheck_Stop_On_Warnings;
    problems.iter().any(|problem| is_strict || problem.severity == Severity::Error)
}

/// The check of one map.
pub(super) struct Check<'a> {
    pub project: &'a Project,
    pub map: &'a OpenMap,
    pub words: &'a Localization,
    problems: &'a mut Vec<Problem>,
}

impl<'a> Check<'a> {
    pub fn add(&mut self, object: u32, kind: ProblemKind, severity: Severity, message: String) {
        let map = self.map.name().to_owned();
        self.problems.push(Problem { map, object, kind, severity, path: None, message });
    }

    /// The parts, regions and events, in the order of the map.
    fn entries(&self) -> impl Iterator<Item = (u32, &'a dyn MapEntry)> + use<'a> {
        let is_object = |kind| matches!(kind, EntityKind::Part | EntityKind::Region | EntityKind::Event);
        self.map.entries().filter(move |(_, kind, _)| is_object(*kind)).map(|(id, _, entry)| (id, entry))
    }

    fn shown_name(&self, object: u32) -> String {
        Places::of(self.project, self.map).shown_name(object)
    }

    /// A save looks every name up, and fails at the first that nobody has.
    fn references(&mut self) {
        let targets = Targets::of(self.map);
        for (object, entry) in self.entries() {
            visit_references(entry, &mut |steps, scope, name| {
                if targets.can_save(scope, name) {
                    return;
                }
                let path = sb_fields::FieldPath::from(steps.to_vec()).to_string();
                let message = self.words.format("MAP_SaveCheck_Issue_Broken_Reference", &[&path, &name]);
                self.add(object, ProblemKind::BrokenReference, Severity::Error, message);
                if let Some(problem) = self.problems.last_mut() {
                    problem.path = Some(path);
                }
            });
        }
    }

    /// Only names that something refers to: the games' maps share many others.
    fn duplicate_names(&mut self) {
        let mut referenced: HashSet<(ParamId, String)> = HashSet::new();
        for (_, entry) in self.entries() {
            visit_references(entry, &mut |_, scope, name| {
                referenced.insert((scope.list(), name.to_owned()));
            });
        }
        let mut first = HashMap::new();
        for (object, entry) in self.entries().filter(|(_, entry)| !entry.name().is_empty()) {
            let key = (entry.param(), entry.name().to_owned());
            if !referenced.contains(&key) {
                continue;
            }
            if let Some(original) = first.get(&key) {
                let original = self.shown_name(*original);
                let message = self.words.format("MAP_SaveCheck_Issue_Duplicate_Name", &[&key.1, &original]);
                self.add(object, ProblemKind::DuplicateName, Severity::Warning, message);
            } else {
                first.insert(key, object);
            }
        }
    }

    /// The games' maps have some, and events can mean all of them.
    fn duplicate_entity_ids(&mut self) {
        let mut first = HashMap::new();
        for (object, entry) in self.entries() {
            let Some(id) = entity_id(entry).filter(|id| *id > 0) else { continue };
            if let Some(original) = first.get(&id) {
                let original = self.shown_name(*original);
                let message = self.words.format("MAP_SaveCheck_Issue_Duplicate_Entity_ID", &[&id, &original]);
                self.add(object, ProblemKind::DuplicateEntityID, Severity::Warning, message);
            } else {
                first.insert(id, object);
            }
        }
    }

    /// Nothing without the params.
    fn param_rows(&mut self) {
        let Ok(params) = self.project.parts.get::<ParamBanks>() else { return };
        let params = PARAM_FIELDS.map(|(field, param)| (field, param, params.primary.get(param)));
        for (object, entry) in self.entries() {
            for (field, param, doc) in &params {
                let value = || entry.get_at(own_field(&entry.object_type(), field)?)?.as_integer();
                let (Some(doc), Some(id)) = (doc, value()) else { continue };
                let Some(id) = i32::try_from(id).ok().filter(|id| *id != -1) else { continue };
                if doc.rows_with_id(id).next().is_none() {
                    let field = format!("{field} ({param})");
                    let message = self.words.format("MAP_SaveCheck_Issue_Missing_Param_Row", &[&field, &id]);
                    self.add(object, ProblemKind::MissingParamRow, Severity::Warning, message);
                }
            }
        }
    }

    /// Nightreign: what makes that a part is never there, or that the game ignores.
    fn session_placement(&mut self) -> Result<()> {
        if self.project.parts.get::<ProjectModel>()?.descriptor.project_type != ProjectType::NR {
            return Ok(());
        }
        let map = self.map.name();
        let slots = RandomAppear::of(self.project);
        for (object, entry) in self.entries().filter(|(_, entry)| entry.param() == ParamId::Parts) {
            let words = self.words;
            let mut add = |message| self.add(object, ProblemKind::SessionPlacement, Severity::Warning, message);

            let also_plus_10 =
                sb_fields::get(entry, variations::ALSO_PLUS_10).ok().and_then(|value| value.as_integer());
            let is_asset = entry.kind().name == "Asset";
            if also_plus_10.is_some_and(|value| value != 0) && !(is_asset && variations::allows_plus_10(map)) {
                add(words.get("MAP_SaveCheck_Issue_Placement_Plus10_Ignored").to_owned());
            }
            if let Some(keys) = variations::stored_scenario_keys(entry) {
                if keys.contains(&-1) && keys != [-1; 3] {
                    let [place, condition, step] = keys;
                    add(words.format("MAP_SaveCheck_Issue_Placement_Scenario_Partial", &[&place, &condition, &step]));
                }
            }
            let Some(appearance) = Appearance::of(entry) else { continue };
            if appearance.variation > 0 && !variations::has_variations(map) {
                add(words.format("MAP_SaveCheck_Issue_Placement_Variation_Fixed", &[&appearance.variation]));
            }
            let row = appearance.random_appear;
            if let Some(slots) = slots.as_ref().filter(|_| row != 0) {
                match slots.count(row) {
                    Some(0) => add(words.format("MAP_SaveCheck_Issue_Placement_Random_No_Slots", &[&row])),
                    None => add(words.format("MAP_SaveCheck_Issue_Placement_Random_Missing", &[&row])),
                    Some(_) => {}
                }
            }
        }
        Ok(())
    }

    /// Dark Souls II: the params that are saved with a map can't have an ID twice.
    fn row_ids(&mut self) {
        let mut found = HashSet::new();
        for object in self.map.objects() {
            let Ok(entity) = self.map.entity(*object) else { continue };
            if !matches!(entity.data(), EntityData::Rows { .. }) {
                continue;
            }
            let id = Places::of(self.project, self.map).property(*object, "ID");
            let Some(id) = id.and_then(|id| id.as_integer()) else { continue };
            let kind = entity.kind();
            if !found.insert((kind, id)) {
                let message =
                    self.words.format("MAP_SaveCheck_Issue_DS2_Duplicate_ID", &[&format!("{kind:?}"), &(id as i64)]);
                self.add(*object, ProblemKind::DS2DuplicateID, Severity::Error, message);
            }
        }
    }
}
