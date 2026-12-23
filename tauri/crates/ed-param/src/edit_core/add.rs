use std::collections::{HashMap, HashSet};

use indexmap::map::Entry;
use indexmap::IndexMap;
use sb_contract::{Action, AppError, ChangedIds, Changes, Description, DocId, Project, Result, Reveal};
use sb_io::encoding::to_lower_invariant;
use sb_params::{Column, DetachedRow, Param, Value};
use sb_settings::{Localization, Settings};

use super::fields::{swap, Put};
use super::text;
use super::values::{integer_range, typed, ParamField};
use super::views::ParamViews;
use crate::assets::ParamAssets;
use crate::bank::{ParamBanks, ParamDoc};

/// How many rows the file of a param can have.
const MOST_ROWS: usize = u16::MAX as usize;

/// Where new rows go.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place {
    /// All of them, in their order, before the row that has this index. They keep their IDs, whether others have them or not.
    At(usize),
    /// Each before the first row with a greater ID.
    ById(IfTaken),
    /// Each behind the first row with its ID, so that a table param has them in one group; a new ID by its order.
    InGroup,
}

/// For a row whose ID the param has already.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IfTaken {
    /// It gets the next free ID, in steps of this, and goes behind the row it was derived from. 0 and less count as 1.
    Next(i32),
    /// It takes the place of the first row with the ID, which keeps its id here, so views go on showing it.
    Replace,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NewNames {
    /// `_1` is added to the name of a row that got another ID or a fixed place.
    Suffix,
    Keep,
}

/// Puts new rows into a param (`AddParamsAction.cs`, `AddRowsToTableGroup.cs`, `AddGeneratedRowsAction.cs`).
pub struct InsertRows {
    doc: DocId,
    rows: Vec<DetachedRow>,
    place: Place,
    names: NewNames,
    /// The fields to add to by as much as the ID of the row moved.
    references: Vec<Column>,
    view: Option<u32>,
    /// What the view had selected.
    before: Vec<u32>,
    done: Option<Done>,
    description: Option<Description>,
}

/// What the first run did.
struct Done {
    /// While the rows are in the param, without their content.
    added: Vec<(usize, u32, DetachedRow)>,
    replaced: Vec<(u32, [Put; 2])>,
    /// The new ones and those that were replaced, in the order of the rows.
    all: Vec<u32>,
}

impl InsertRows {
    /// The rows have the size and byte order of those of the param.
    pub fn new(doc: DocId, rows: Vec<DetachedRow>, place: Place, names: NewNames) -> Self {
        Self {
            doc,
            rows,
            place,
            names,
            references: Vec::new(),
            view: None,
            before: Vec::new(),
            done: None,
            description: None,
        }
    }

    /// Selects the new rows in this view, if it shows the param.
    #[must_use]
    pub fn selected_in(self, view: u32) -> Self {
        Self { view: Some(view), ..self }
    }

    /// Lets references to rows that are copied too follow the copies: these fields go up by as much as the ID did.
    #[must_use]
    pub fn moving(self, references: Vec<Column>) -> Self {
        Self { references, ..self }
    }

    /// How the history calls it, instead of `Add Rows`.
    #[must_use]
    pub fn described(self, description: Description) -> Self {
        Self { description: Some(description), ..self }
    }

    fn plan(&mut self, project: &Project) -> Result<Done> {
        let words = project.shared.get::<Localization>();
        let doc = project.parts.get::<ParamBanks>()?.doc(self.doc).ok_or_else(gone)?;
        let mut plan = Plan::new(doc);
        let added = match self.place {
            Place::ById(IfTaken::Replace) => {
                let new = self.rows.iter().map(|row| row.id).filter(|id| !plan.has(*id));
                new.collect::<HashSet<_>>().len()
            }
            _ => self.rows.len(),
        };
        let count = doc.rows().len() + added;
        if count > MOST_ROWS {
            return Err(AppError::refused(words.format("PARAM_Edit_Too_Many_Rows", &[&doc.name, &count, &MOST_ROWS])));
        }
        let size = doc.param().row_size().unwrap_or(0) as usize;
        if self.rows.iter().any(|row| row.data.len() != size) {
            return Err(AppError::invalid(words.format("PARAM_Edit_Other_Row_Size", &[&doc.name])));
        }
        let too_far = || AppError::invalid(words.get("PARAM_PasteMenu_ID_Out_Of_Range"));
        let mut all = Vec::with_capacity(self.rows.len());
        for (at, mut row) in std::mem::take(&mut self.rows).into_iter().enumerate() {
            let (id, uid) = (row.id, project.new_id());
            let name = row.name.take().unwrap_or_default();
            let suffixed = match self.names {
                NewNames::Suffix if !name.is_empty() => format!("{name}_1"),
                _ => name.clone(),
            };
            row.name = Some(name);
            let is_taken = plan.has(id);
            let index = match self.place {
                Place::At(index) => {
                    row.name = Some(suffixed);
                    index.min(doc.rows().len()) + at
                }
                Place::ById(IfTaken::Replace) if is_taken => {
                    let index = plan.first(id);
                    let old = plan.uids[index];
                    if plan.replace(old, row) {
                        all.push(old);
                    }
                    continue;
                }
                Place::ById(IfTaken::Next(step)) if is_taken => {
                    let step = step.max(1);
                    row.name = Some(suffixed);
                    row.id = id.checked_add(step).ok_or_else(too_far)?;
                    while plan.has(row.id) {
                        row.id = row.id.checked_add(step).ok_or_else(too_far)?;
                    }
                    plan.first(row.id - step) + 1
                }
                Place::InGroup if is_taken => {
                    row.name = Some(suffixed);
                    plan.first(id) + 1
                }
                Place::ById(_) | Place::InGroup => plan.sorted(id),
            };
            let offset = i64::from(row.id) - i64::from(id);
            move_references(doc.param(), &mut row, &self.references, offset)?;
            plan.insert(index, uid, row);
            all.push(uid);
        }
        plan.done(doc, all)
    }

    fn put(&mut self, project: &mut Project) -> Result<Changes> {
        let done =
            self.done.as_mut().ok_or_else(|| AppError::internal("Rows were added again before the first time"))?;
        let mut doc = project.parts.get_mut::<ParamBanks>()?.edit(self.doc)?;
        if let Some((row, _)) = done.replaced.iter().find(|(row, _)| doc.doc().index(*row).is_none()) {
            return Err(AppError::not_found("A row to replace isn't there any more").with_details(row.to_string()));
        }
        doc.insert(done.added.clone())?;
        for (row, puts) in &mut done.replaced {
            for put in puts {
                *put = swap(&mut doc, *row, put)?;
            }
        }
        for (.., row) in &mut done.added {
            *row = DetachedRow { id: 0, name: None, data: Vec::new() };
        }
        let all = done.all.clone();
        let reveal = ParamViews::showing(project, self.view, self.doc).map(|(view, shown)| {
            self.before = selection(shown);
            Reveal { editor: "param", view, objects: all.clone() }
        });
        Ok(Changes { docs: vec![self.doc], ids: ChangedIds::These(all), reveal })
    }
}

/// The active row first.
fn selection(view: &super::ParamView) -> Vec<u32> {
    let active = view.active_row();
    let others = view.rows().iter().copied().filter(|row| Some(*row) != active);
    active.into_iter().chain(others).collect()
}

/// The rows of a param while others are put in. The param itself changes only when everything is known to work.
struct Plan {
    uids: Vec<u32>,
    ids: Vec<i32>,
    counts: HashMap<i32, usize>,
    is_sorted: bool,
    new: HashMap<u32, DetachedRow>,
    replaced: IndexMap<u32, DetachedRow>,
}

impl Plan {
    fn new(doc: &ParamDoc) -> Self {
        let ids: Vec<_> = doc.param().rows().iter().map(|row| row.id).collect();
        let mut counts = HashMap::with_capacity(ids.len());
        for id in &ids {
            *counts.entry(*id).or_default() += 1;
        }
        let is_sorted = ids.is_sorted();
        Self { uids: doc.rows().to_vec(), ids, counts, is_sorted, new: HashMap::new(), replaced: IndexMap::new() }
    }

    fn has(&self, id: i32) -> bool {
        self.counts.contains_key(&id)
    }

    /// The index of the first row with an ID that is there.
    fn first(&self, id: i32) -> usize {
        match self.is_sorted {
            true => self.ids.partition_point(|other| *other < id),
            false => self.ids.iter().position(|other| *other == id).unwrap_or(self.ids.len()),
        }
    }

    /// Before the first row with a greater ID.
    fn sorted(&self, id: i32) -> usize {
        match self.is_sorted {
            true => self.ids.partition_point(|other| *other <= id),
            false => self.ids.iter().position(|other| *other > id).unwrap_or(self.ids.len()),
        }
    }

    fn insert(&mut self, index: usize, uid: u32, row: DetachedRow) {
        self.is_sorted &= index.checked_sub(1).is_none_or(|before| self.ids[before] <= row.id)
            && self.ids.get(index).is_none_or(|after| row.id <= *after);
        *self.counts.entry(row.id).or_default() += 1;
        self.uids.insert(index, uid);
        self.ids.insert(index, row.id);
        self.new.insert(uid, row);
    }

    /// Whether the row was neither new nor replaced before.
    fn replace(&mut self, uid: u32, row: DetachedRow) -> bool {
        if let Some(new) = self.new.get_mut(&uid) {
            *new = row;
            return false;
        }
        match self.replaced.entry(uid) {
            Entry::Occupied(mut old) => {
                old.insert(row);
                false
            }
            Entry::Vacant(place) => {
                place.insert(row);
                true
            }
        }
    }

    fn done(mut self, doc: &ParamDoc, all: Vec<u32>) -> Result<Done> {
        let rows = self.uids.iter().enumerate();
        let added = rows.filter_map(|(index, uid)| Some((index, *uid, self.new.remove(uid)?))).collect();
        let size = doc.param().row_size().unwrap_or(0) as usize;
        let puts = |(uid, row): (u32, DetachedRow)| (uid, [Put::Bytes(0..size, row.data), Put::Name(row.name)]);
        Ok(Done { added, replaced: self.replaced.into_iter().map(puts).collect(), all })
    }
}

/// -1 is no reference. A field where the new ID doesn't fit keeps the old one.
fn move_references(param: &Param, row: &mut DetachedRow, fields: &[Column], by: i64) -> Result<()> {
    if by == 0 {
        return Ok(());
    }
    // What isn't a number of an ID stays as it is
    let rounded = |value: f64| Some(value.round_ties_even()).filter(|v| v.abs() < 1e18).map(|v| v as i64);
    for column in fields {
        let value = column.read(&row.data, param.big_endian)?;
        let old = match &value {
            Value::Bytes(_) => continue,
            Value::Text(text) => sb_params::parse_integer::<i64>(text).ok(),
            Value::F32(value) => rounded((*value).into()),
            Value::F64(value) => rounded(*value),
            value => value.to_string().parse().ok(),
        };
        let Some(old) = old.filter(|old| *old != -1) else { continue };
        let field = ParamField::Column(*column);
        let Some(new) = old.checked_add(by) else { continue };
        if integer_range(&field).is_some_and(|(min, max)| !(min..=max).contains(&new)) {
            continue;
        }
        if let Ok(new) = typed(&field, Value::Text(new.to_string())) {
            column.write(&mut row.data, param.big_endian, &new)?;
        }
    }
    Ok(())
}

impl Action for InsertRows {
    fn apply(&mut self, project: &mut Project, _redo: bool) -> Result<Changes> {
        if self.done.is_none() {
            let rows = self.rows.clone();
            match self.plan(project) {
                Ok(done) => {
                    self.done = Some(done);
                    let name = || Description::new(text(project, "PARAM_Action_Name_Add_Rows"));
                    self.description.get_or_insert_with(name);
                }
                Err(error) => {
                    self.rows = rows;
                    return Err(error);
                }
            }
        }
        self.put(project)
    }

    fn undo(&mut self, project: &mut Project) -> Result<Changes> {
        let done = self.done.as_mut().ok_or_else(|| AppError::internal("Rows that weren't added can't be removed"))?;
        let mut doc = project.parts.get_mut::<ParamBanks>()?.edit(self.doc)?;
        if done.replaced.iter().any(|(row, _)| doc.doc().index(*row).is_none()) {
            return Err(AppError::not_found("A row that was replaced isn't there any more"));
        }
        let uids: Vec<_> = done.added.iter().map(|(_, uid, _)| *uid).collect();
        done.added = doc.remove(&uids)?;
        for (row, puts) in &mut done.replaced {
            for put in puts {
                *put = swap(&mut doc, *row, put)?;
            }
        }
        let all = done.all.clone();
        // Unless the user selected something else since
        let view = ParamViews::showing(project, self.view, self.doc);
        let view = view.filter(|(_, shown)| selection(shown) == all).map(|(view, _)| view);
        ParamViews::deselect(project, &done.added);
        let view = view.filter(|_| !self.before.is_empty());
        let reveal = view.map(|view| Reveal { editor: "param", view, objects: self.before.clone() });
        Ok(Changes { docs: vec![self.doc], ids: ChangedIds::These(all), reveal })
    }

    fn describe(&self) -> Description {
        self.description.clone().unwrap_or_default()
    }
}

/// The fields whose references a duplicate moves, by the kinds that are ticked in the settings (`ParamRowDuplicate.cs`).
pub(super) fn enabled_references(project: &Project, param: &Param) -> Vec<Column> {
    let settings = project.shared.get::<Settings>();
    let s = &settings.param_editor;
    let kinds = [
        ("attack", s.Param_Toolbar_Duplicate_AffectAttackField),
        ("bullet", s.Param_Toolbar_Duplicate_AffectBulletField),
        ("behavior", s.Param_Toolbar_Duplicate_AffectBehaviorField),
        ("speffect", s.Param_Toolbar_Duplicate_AffectSpEffectField),
        ("source", s.Param_Toolbar_Duplicate_AffectSourceField),
    ];
    let is_enabled = |kind: &String| {
        let kind = to_lower_invariant(kind.trim());
        kinds.iter().any(|(name, is_on)| *is_on && *name == kind)
    };
    let meta = project.parts.get::<ParamAssets>().ok();
    let Some(meta) = meta.and_then(|assets| assets.meta(param.param_type.as_deref()?)) else { return Vec::new() };
    let targets = |column: &&Column| meta.fields.get(column.field_index()).map(|field| &field.deep_copy_targets);
    let moves = |column: &&Column| targets(column).is_some_and(|kinds| kinds.iter().any(is_enabled));
    param.columns().iter().filter(moves).copied().collect()
}

fn gone() -> AppError {
    AppError::not_found("The param isn't open any more")
}
