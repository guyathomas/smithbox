//! Merge deltas in source order against the game's regulation. A version is *one distinct value*,
//! even when several mods use it. Row deletions, whole table groups and field choices are separate.
use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use indexmap::{IndexMap, IndexSet};
use sb_contract::{AppError, Project, ProjectType, Result};
use sb_params::{Column, Param};
use sb_settings::{Localization, Settings};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::assets::ParamAssets;
use crate::bank::{version_text, ParamBanks, ParamDoc};
use crate::delta_patcher::{
    convert_position_rows, position_map, DeltaPatch, DeltaState, FieldDelta, GroupDelta, ParamDelta, RowDelta,
    RowWriter,
};
use crate::edit_core::row_groups;

/// Only maps are copied. Param bytes are shared until edited. Analyses need no project lock.
#[derive(Clone)]
pub struct Base {
    pub game: ProjectType,
    pub version: u64,
    pub vanilla: IndexMap<String, ParamDoc>,
    pub tables: IndexSet<String>,
    pub words: Arc<Localization>,
}

impl Base {
    pub fn of(project: &Project) -> Result<Self> {
        let banks = project.parts.get::<ParamBanks>()?;
        Ok(Self {
            game: project.parts.get::<sb_project::project_model::ProjectModel>()?.descriptor.project_type,
            version: banks.primary.version(),
            vanilla: banks.vanilla.docs().map(|doc| (doc.name.clone(), doc.clone())).collect(),
            tables: project.parts.get::<ParamAssets>()?.table_params.clone(),
            words: project.shared.get::<Localization>(),
        })
    }

    pub fn patch(&self, tag: String) -> DeltaPatch {
        DeltaPatch { project_type: self.game as i32, param_version: self.version, tag: Some(tag), params: Vec::new() }
    }

    /// `sources` is earliest first. Refuse incompatible patches before inspecting any fields.
    pub fn analyse(&self, sources: Vec<(String, DeltaPatch)>, strategy: Strategy) -> Result<Plan> {
        let words = &self.words;
        if sources.len() < 2 {
            return Err(AppError::invalid(words.get("PARAM_AutoMerge_Missing_Two_Delta_Patches")));
        }
        let version = |v: u64| version_text(v).unwrap_or_else(|| v.to_string());
        let mut errors = Vec::new();
        for (name, patch) in &sources {
            if patch.project_type != self.game as i32 {
                errors.push(words.format(
                    "PARAM_AutoMerge_Invalid_Project_Type",
                    &[name, &patch.project_type, &self.game.to_string()],
                ));
            }
            if patch.param_version != self.version {
                errors.push(words.format(
                    "PARAM_AutoMerge_Invalid_Param_Version",
                    &[name, &version(patch.param_version), &version(self.version)],
                ));
            }
        }
        if !errors.is_empty() {
            return Err(AppError::invalid(errors.join("\n")));
        }
        let patch = self.patch(words.format("PARAM_AutoMerge_Patch_Tag", &[&sources.len()]));
        let mut plan = Plan {
            summary: Summary { sources: sources.len(), ..Summary::default() },
            strategy,
            patch,
            conflicts: Vec::new(),
        };
        let mut by_param = BTreeMap::<String, Vec<(Source, ParamDelta)>>::new();
        for (order, (name, patch)) in sources.into_iter().enumerate() {
            let source = Source { order, name: Arc::from(name) };
            for mut delta in patch.params {
                if self.tables.contains(&delta.name) && !delta.rows.is_empty() {
                    // Old table patches were numbered against the game's rows, including the first ID zero.
                    if let Some(doc) = self.vanilla.get(&delta.name) {
                        delta = convert_position_rows(&delta, doc.param())?;
                    } else {
                        let mut added = BTreeMap::<i32, Vec<RowDelta>>::new();
                        for row in std::mem::take(&mut delta.rows) {
                            if row.state != DeltaState::Deleted {
                                added.entry(row.id).or_default().push(row)
                            }
                        }
                        for (id, mut rows) in added {
                            if delta.groups.iter().any(|g| g.id == id) {
                                continue;
                            }
                            rows.sort_by_key(|r| r.index);
                            delta.groups.push(GroupDelta { id, state: DeltaState::Added, rows });
                        }
                    }
                }
                by_param.entry(delta.name.clone()).or_default().push((source.clone(), delta));
            }
        }
        for (name, inputs) in by_param {
            let vanilla = self.vanilla.get(&name).map(ParamDoc::param);
            let delta = plan.merge_param(name, inputs, vanilla, words)?;
            if !delta.rows.is_empty() || !delta.groups.is_empty() {
                plan.patch.params.push(delta)
            }
        }
        Ok(plan)
    }
}

#[derive(Clone)]
struct Source {
    order: usize,
    name: Arc<str>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, Serialize, TS)]
#[ts(rename = "ParamMergeStrategy")]
pub enum Strategy {
    #[default]
    StopOnConflict,
    PreferFirst,
    PreferLast,
}

impl Strategy {
    pub fn resolution(self) -> Resolution {
        match self {
            Strategy::StopOnConflict => Resolution::Unresolved,
            Strategy::PreferFirst => Resolution::UseEarlier,
            Strategy::PreferLast => Resolution::UseLater,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize, Serialize, TS)]
#[serde(tag = "kind")]
#[ts(rename = "ParamResolution")]
pub enum Resolution {
    #[default]
    Unresolved,
    UseEarlier,
    UseLater,
    Manual {
        value: String,
    },
    UseSource {
        index: usize,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "ParamConflictKind")]
pub enum Kind {
    FieldValue,
    RowState,
    RowGroup,
}

#[derive(Debug, Clone)]
enum Change {
    Group(GroupDelta),
    Row(RowDelta),
    Field,
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(rename = "ParamCandidate")]
pub struct Candidate {
    pub sources: Vec<String>,
    pub value: String,
    pub deleted: bool,
    #[serde(skip)]
    change: Change,
    #[serde(skip)]
    last: usize,
}

impl Candidate {
    fn new(source: &Source, value: String, change: Change) -> Self {
        let deleted = match &change {
            Change::Row(row) => row.state == DeltaState::Deleted,
            Change::Group(group) => group.deletes(),
            Change::Field => false,
        };
        Self { value, change, deleted, sources: vec![source.name.to_string()], last: source.order }
    }

    fn also(&mut self, source: &Source) {
        self.sources.push(source.name.to_string());
        self.last = source.order;
    }
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "ParamMergeConflict")]
pub struct Conflict {
    pub kind: Kind,
    pub param: String,
    pub id: i32,
    pub index: i32,
    pub row_name: String,
    pub field: String,
    pub vanilla: Option<String>,
    pub candidates: Vec<Candidate>,
    pub resolution: Resolution,
    pub parent: Option<usize>,
    #[serde(skip)]
    column: Option<Column>,
}

impl Conflict {
    pub fn selected(&self) -> Option<&Candidate> {
        let i = match self.resolution {
            Resolution::UseSource { index } => index,
            Resolution::UseEarlier => 0,
            Resolution::UseLater => {
                // The latest *source* can belong to the first candidate.
                let mut best = 0;
                for (at, candidate) in self.candidates.iter().enumerate() {
                    if candidate.last > self.candidates[best].last {
                        best = at
                    }
                }
                best
            }
            _ => return None,
        };
        self.candidates.get(i)
    }

    pub fn valid(&self) -> bool {
        match &self.resolution {
            Resolution::Manual { value } => {
                self.kind == Kind::FieldValue && self.column.as_ref().is_none_or(|col| col.parse_value(value).is_ok())
            }
            _ => self.selected().is_some(),
        }
    }

    pub fn field_name(&self, project: &Project) -> String {
        let annotation = || {
            let assets = project.parts.get::<ParamAssets>().ok()?;
            let banks = project.parts.get::<ParamBanks>().ok()?;
            let ty = banks.vanilla.get(&self.param)?.param().param_type.as_deref()?;
            let settings = project.shared.get::<Settings>();
            Some(&assets.annotation(ty, &self.field, &settings.param_editor.ParamEditor_Annotation_Language)?.name)
        };
        annotation().filter(|name| !name.trim().is_empty()).unwrap_or(&self.field).clone()
    }
}

#[derive(Debug, Clone, Default, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "ParamMergeSummary")]
pub struct Summary {
    pub sources: usize,
    pub safe_rows: usize,
    pub safe_fields: usize,
    pub identical_fields: usize,
    pub safe_groups: usize,
    pub identical_groups: usize,
}

#[derive(Debug, Clone)]
pub struct Plan {
    pub strategy: Strategy,
    pub summary: Summary,
    pub conflicts: Vec<Conflict>,
    // Always stores the first candidates. Rebuild from these each time to keep choices reversible.
    patch: DeltaPatch,
}

impl Plan {
    pub fn superseded(&self, conflict: &Conflict) -> bool {
        conflict.parent.and_then(|p| self.conflicts[p].selected()).is_some_and(|candidate| candidate.deleted)
    }

    pub fn unresolved(&self) -> usize {
        self.conflicts.iter().filter(|c| !self.superseded(c) && !c.valid()).count()
    }

    pub fn choose(&mut self, index: usize, resolution: Resolution) -> Result<()> {
        let conflict = self.conflicts.get_mut(index).ok_or_else(|| AppError::not_found("No such conflict"))?;
        match resolution {
            Resolution::Manual { .. } if conflict.kind != Kind::FieldValue => {
                return Err(AppError::invalid("A row or group needs a source"))
            }
            Resolution::UseSource { index } if index >= conflict.candidates.len() => {
                return Err(AppError::invalid("No such source"))
            }
            _ => {}
        }
        conflict.resolution = resolution;
        Ok(())
    }

    pub fn set_strategy(&mut self, strategy: Strategy) {
        self.strategy = strategy;
        for conflict in &mut self.conflicts {
            conflict.resolution = strategy.resolution()
        }
    }

    pub(super) fn check_resolved(&self) -> Result<()> {
        if self.unresolved() != 0 {
            return Err(AppError::invalid("There are unresolved conflicts"));
        }
        Ok(())
    }

    /// Never write out an unresolved merge. Reset the whole rows and groups before changing particular fields.
    pub fn resolved(&self) -> Result<DeltaPatch> {
        self.check_resolved()?;
        let mut patch = self.patch.clone();
        // Drop no-op full exports before resolving row conflicts. A selected Keep can restore
        // a row deleted in the project even when all its fields match the game.
        for delta in &mut patch.params {
            delta.rows.retain(|row| row.state != DeltaState::Modified || !row.fields.is_empty());
        }
        let params: HashMap<_, _> =
            patch.params.iter_mut().enumerate().map(|(index, p)| (p.name.clone(), index)).collect();
        for fields in [false, true] {
            for c in &self.conflicts {
                if fields != (c.kind == Kind::FieldValue) || self.superseded(c) {
                    continue;
                }
                let delta = &mut patch.params[params[&c.param]];
                match c.selected().map(|s| &s.change) {
                    Some(Change::Group(selected)) => {
                        let at = delta.groups.binary_search_by_key(&c.id, |g| g.id).unwrap_or_else(|at| at);
                        if delta.groups.get(at).is_some_and(|g| g.id == c.id) {
                            delta.groups[at] = selected.clone()
                        } else {
                            delta.groups.insert(at, selected.clone())
                        }
                    }
                    Some(Change::Row(selected)) => {
                        let at = delta
                            .rows
                            .binary_search_by_key(&(c.id, c.index), |r| (r.id, r.index))
                            .unwrap_or_else(|at| at);
                        if delta.rows.get(at).is_some_and(|r| (r.id, r.index) == (c.id, c.index)) {
                            delta.rows[at] = selected.clone()
                        } else {
                            delta.rows.insert(at, selected.clone())
                        }
                    }
                    _ => {
                        let value = match &c.resolution {
                            Resolution::Manual { value } => value,
                            _ => &c.selected().ok_or_else(|| AppError::invalid("No value selected"))?.value,
                        };
                        let at = delta
                            .rows
                            .binary_search_by_key(&(c.id, c.index), |r| (r.id, r.index))
                            .map_err(|_| AppError::internal("Missing merge row"))?;
                        let row = &mut delta.rows[at];
                        if row.state == DeltaState::Deleted {
                            continue;
                        }
                        let target = row
                            .fields
                            .iter_mut()
                            .find(|f| f.field.as_ref() == c.field)
                            .ok_or_else(|| AppError::internal("Missing merge field"))?;
                        target.value.clone_from(value);
                    }
                }
            }
        }
        patch.params.retain(|delta| !delta.rows.is_empty() || !delta.groups.is_empty());
        Ok(patch)
    }

    fn merge_param(
        &mut self,
        name: String,
        inputs: Vec<(Source, ParamDelta)>,
        vanilla: Option<&Param>,
        words: &Localization,
    ) -> Result<ParamDelta> {
        let mut rows = BTreeMap::<(i32, i32), Vec<(Source, RowDelta)>>::new();
        let mut groups = BTreeMap::<i32, Vec<(Source, GroupDelta)>>::new();
        let positions = vanilla.map(position_map).unwrap_or_default();
        for (source, delta) in inputs {
            for mut row in delta.rows {
                let key = (row.id, row.index);
                if row.state == DeltaState::Deleted {
                    row.fields.clear();
                } else if let Some((param, &at)) = vanilla.zip(positions.get(&key)) {
                    if row.state == DeltaState::Added {
                        row.fields.retain(|f| value_of(param, at, &f.field).as_ref() != Some(&f.value));
                    }
                    row.state = DeltaState::Modified;
                } else {
                    row.state = DeltaState::Added;
                }
                rows.entry(key).or_default().push((source.clone(), row));
            }
            for group in delta.groups {
                groups.entry(group.id).or_default().push((source.clone(), group))
            }
        }
        let mut delta = ParamDelta { name, ..Default::default() };
        if !groups.is_empty() {
            let old = vanilla.map(row_groups).unwrap_or_default();
            let writer = vanilla.map(RowWriter::new);
            for (id, changes) in groups {
                let base = writer
                    .as_ref()
                    .zip(old.get(&id))
                    .map(|(w, rows)| w.group(id, rows, DeltaState::Modified))
                    .transpose()?;
                if let Some(group) = self.merge_group(&delta.name, id, changes, base, words) {
                    delta.groups.push(group)
                }
            }
        }
        for (key, changes) in rows {
            let row = self.merge_row(&delta.name, key, changes, vanilla, positions.get(&key).copied(), words);
            delta.rows.push(row);
        }
        Ok(delta)
    }

    fn merge_group(
        &mut self,
        param: &str,
        id: i32,
        changes: Vec<(Source, GroupDelta)>,
        base: Option<GroupDelta>,
        words: &Localization,
    ) -> Option<GroupDelta> {
        let mut candidates: Vec<Candidate> = Vec::new();
        for (source, mut group) in changes {
            if group.deletes() {
                if base.is_none() {
                    continue;
                }
                group.state = DeltaState::Deleted;
                group.rows.clear();
            } else if let Some(old) = &base {
                if group.has_same_content(old) {
                    continue;
                }
                group.state = DeltaState::Modified;
            } else {
                group.state = DeltaState::Added;
            }
            if let Some(candidate) = candidates
                .iter_mut()
                .find(|candidate| matches!(&candidate.change, Change::Group(g) if g.has_same_content(&group)))
            {
                candidate.also(&source);
            } else {
                let text = if group.deletes() {
                    words.get("PARAM_AutoMerge_Group_Description_Deleted").to_owned()
                } else {
                    words.format(
                        "PARAM_AutoMerge_Group_Description",
                        &[&format!("{:?}", group.state), &group.rows.len()],
                    )
                };
                candidates.push(Candidate::new(&source, text, Change::Group(group)));
            }
        }
        let Change::Group(first) = &candidates.first()?.change else { return None };
        let result = first.clone();
        if candidates.len() == 1 {
            self.summary.safe_groups += 1;
            self.summary.identical_groups += candidates[0].sources.len() - 1;
        } else {
            let row_name = candidates
                .iter()
                .find_map(|c| match &c.change {
                    Change::Group(g) => g.rows.first()?.name.clone().filter(|name| !name.is_empty()),
                    _ => None,
                })
                .unwrap_or_default();
            self.conflicts.push(Conflict {
                kind: Kind::RowGroup,
                param: param.to_owned(),
                id,
                index: 0,
                row_name,
                field: String::new(),
                vanilla: None,
                candidates,
                resolution: self.strategy.resolution(),
                parent: None,
                column: None,
            });
        }
        Some(result)
    }

    fn merge_row(
        &mut self,
        param: &str,
        (id, index): (i32, i32),
        changes: Vec<(Source, RowDelta)>,
        vanilla: Option<&Param>,
        old_index: Option<usize>,
        words: &Localization,
    ) -> RowDelta {
        let old = vanilla.zip(old_index);
        let state = if old.is_some() { DeltaState::Modified } else { DeltaState::Added };
        let mut deleted = None;
        let mut kept = None;
        let mut values: IndexMap<Arc<str>, Vec<Candidate>> = IndexMap::new();
        let mut name = String::new();
        for (source, row) in changes {
            if row.state == DeltaState::Deleted {
                add_row_source(&mut deleted, &source, row);
                continue;
            }
            if name.is_empty() && row.name.as_ref().is_some_and(|n| !n.trim().is_empty()) {
                name = row.name.unwrap_or_default()
            }
            add_row_source(&mut kept, &source, RowDelta::default());
            for field in row.fields {
                let candidates = values.entry(field.field).or_default();
                if let Some(candidate) = candidates.iter_mut().find(|c| c.value == field.value) {
                    candidate.also(&source)
                } else {
                    candidates.push(Candidate::new(&source, field.value, Change::Field))
                }
            }
        }
        let Some((kept_order, mut keep)) = kept else {
            self.summary.safe_rows += 1;
            if let Some((_, Candidate { change: Change::Row(row), .. })) = deleted {
                return row;
            }
            unreachable!("an empty row is never collected")
        };
        let row_name = if name.is_empty() {
            old.and_then(|(p, r)| p.rows()[r].name.clone()).unwrap_or_default()
        } else {
            name.clone()
        };
        let mut row = RowDelta { id, index, name: Some(name), fields: Vec::with_capacity(values.len()), state };
        let parent = deleted.as_ref().map(|_| self.conflicts.len());
        let mut fields = Vec::new();
        for (field, candidates) in values {
            row.fields.push(FieldDelta { field: field.clone(), value: candidates[0].value.clone() });
            if candidates.len() == 1 {
                self.summary.safe_fields += 1;
                self.summary.identical_fields += candidates[0].sources.len() - 1;
            } else {
                fields.push(Conflict {
                    kind: Kind::FieldValue,
                    param: param.to_owned(),
                    id,
                    index,
                    row_name: row_name.clone(),
                    field: field.to_string(),
                    vanilla: old.and_then(|(p, r)| value_of(p, r, &field)),
                    column: vanilla.and_then(|p| p.column(&field)).copied(),
                    candidates,
                    resolution: self.strategy.resolution(),
                    parent,
                });
            }
        }
        if let Some((delete_order, mut delete)) = deleted {
            delete.value = words.get("PARAM_AutoMerge_Row_Description_Deleted").to_owned();
            delete.change = Change::Row(RowDelta {
                id,
                index,
                name: row.name.clone(),
                state: DeltaState::Deleted,
                fields: Vec::new(),
            });
            keep.value =
                words.format("PARAM_AutoMerge_Row_Description_Kept", &[&format!("{state:?}"), &row.fields.len()]);
            keep.change = Change::Row(row.clone());
            let candidates = if delete_order <= kept_order { vec![delete, keep] } else { vec![keep, delete] };
            self.conflicts.push(Conflict {
                kind: Kind::RowState,
                param: param.to_owned(),
                id,
                index,
                row_name,
                field: String::new(),
                vanilla: None,
                candidates,
                resolution: self.strategy.resolution(),
                parent: None,
                column: None,
            });
        } else {
            self.summary.safe_rows += 1
        }
        self.conflicts.extend(fields);
        row
    }
}

fn value_of(param: &Param, row: usize, name: &str) -> Option<String> {
    Some(param.value(row, param.column(name)?).ok()?.to_string())
}

fn add_row_source(target: &mut Option<(usize, Candidate)>, source: &Source, row: RowDelta) {
    if let Some((_, candidate)) = target {
        candidate.also(source);
    } else {
        *target = Some((source.order, Candidate::new(source, String::new(), Change::Row(row))));
    }
}
