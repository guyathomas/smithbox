//! Makes the diff of a step from the regulations before and after it (`RegulationDiffBuilder.cs`).

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use indexmap::IndexMap;
use sb_contract::{AppError, Result, TaskContext};
use sb_params::{DetachedRow, Param};
use sb_settings::localization::Argument;
use sb_settings::Localization;

use super::apply::older_version;
use super::diff::{FieldMove, ParamDiff, RegulationDiff, RemovedParam, RowChange, RowKey};
use super::fields::{empty_param, format, hash, is_zero, row_keys, to_hex, FieldMap, LayoutField, ParamLayout};
use super::loader::{Context, Regulation};
use crate::assets::source::in_parallel;

/// A diff that was tried out: the older version can be made from it and the newer one.
pub struct Built {
    pub diff: RegulationDiff,
    pub json: String,
    /// What the user should know about it.
    pub notes: Vec<String>,
}

/// The older one has to have the lower version. `generator` is `User` for the diffs that are made in the program.
pub fn build(
    older: &Regulation,
    newer: &Regulation,
    generator: &str,
    context: &Context,
    cx: &TaskContext,
) -> Result<Built> {
    let words = &context.words;
    let unreadable = newer.unloaded.iter().filter(|name| older.params.contains_key(*name));
    let mut notes: Vec<_> =
        unreadable.map(|name| words.format("PARAM_Upgrader_Note_Stored_Whole", &[name, &newer.version])).collect();

    let sorted = |names: &mut dyn Iterator<Item = &String>| {
        let mut names: Vec<_> = names.cloned().collect();
        names.sort_unstable();
        names
    };
    let mut diff = RegulationDiff {
        game: context.game.folder().to_owned(),
        from_version: older.version,
        to_version: newer.version,
        generator: generator.to_owned(),
        // Only one that the older version doesn't have at all is new
        added_params: sorted(&mut newer.params.keys().filter(|name| !older.files.contains_key(*name))),
        unloaded_params: sorted(&mut older.unloaded.iter()),
        ..RegulationDiff::default()
    };

    let both = sorted(&mut newer.params.keys().filter(|name| older.params.contains_key(*name)));
    let built = in_parallel(&both, |name| {
        ParamStep::new(name, &older.params[name], &newer.params[name], older.version, context)?.build()
    });
    for built in built {
        let (param, of_param) = built?;
        diff.params.push(param);
        notes.extend(of_param);
    }
    for name in sorted(&mut older.params.keys().filter(|name| !newer.params.contains_key(*name))) {
        let data = STANDARD.encode(older.files.get(&name).map_or(&[][..], Vec::as_slice));
        diff.removed_params.push(RemovedParam { name, data });
    }
    cx.progress(1, 2)?;

    // What is in the file, not what is in memory
    let json = diff.to_json()?;
    verify(older, newer, &RegulationDiff::from_json(json.as_bytes(), words)?, context)?;
    Ok(Built { diff, json, notes })
}

/// Makes the older version and compares it with the real one.
fn verify(older: &Regulation, newer: &Regulation, diff: &RegulationDiff, context: &Context) -> Result<()> {
    let words = &context.words;
    let rebuilt = older_version(&newer.params, diff, context)?;
    let names = |names: Vec<&String>| names.into_iter().map(String::as_str).collect::<Vec<_>>().join(", ");
    let missing = names(older.params.keys().filter(|name| !rebuilt.contains_key(*name)).collect());
    let extra = names(rebuilt.keys().filter(|name| !older.params.contains_key(*name)).collect());
    if !missing.is_empty() || !extra.is_empty() {
        return Err(AppError::internal(words.format("PARAM_Upgrader_Error_Rebuilt_Params", &[&missing, &extra])));
    }
    for (name, param) in &older.params {
        let made = &rebuilt[name];
        let has_rows = param.row_size() == made.row_size() && param.rows().len() == made.rows().len();
        let is_same = |index: usize| {
            param.rows()[index].name == made.rows()[index].name && param.rows_equal(index, made, index).unwrap_or(false)
        };
        if !has_rows || !(0..param.rows().len()).all(is_same) {
            return Err(AppError::internal(words.format("PARAM_Upgrader_Error_Rebuilt_Param", &[name])));
        }
    }
    Ok(())
}

/// A param that both versions have.
struct ParamStep<'a> {
    name: &'a str,
    older: &'a Param,
    newer: &'a Param,
    older_layout: ParamLayout,
    newer_layout: ParamLayout,
    older_keys: Vec<RowKey>,
    newer_keys: Vec<RowKey>,
    /// Where the rows are that both have, in the older order.
    shared: Vec<(usize, usize)>,
    words: &'a Localization,
    notes: Vec<String>,
}

impl<'a> ParamStep<'a> {
    fn new(
        name: &'a str,
        older: &'a Arc<Param>,
        newer: &'a Arc<Param>,
        older_version: u64,
        context: &'a Context,
    ) -> Result<Self> {
        let older_layout = ParamLayout::of(older);
        let def = older.applied_paramdef().ok_or_else(|| AppError::internal("A param was read without a paramdef"))?;
        let made = empty_param(def, older_version, newer)?.row_size().unwrap_or(0);
        if made != older_layout.row_size {
            let message = context
                .words
                .format("PARAM_Upgrader_Error_Row_Size", &[&name, &made, &older_version, &older_layout.row_size]);
            return Err(AppError::invalid(message));
        }
        let (older_keys, newer_keys) = (row_keys(older), row_keys(newer));
        let places: HashMap<_, _> = newer_keys.iter().copied().zip(0..).collect();
        let shared = older_keys.iter().zip(0..).filter_map(|(key, index)| Some((index, *places.get(key)?)));
        Ok(Self {
            name,
            older,
            newer,
            older_layout,
            newer_layout: ParamLayout::of(newer),
            shared: shared.collect(),
            older_keys,
            newer_keys,
            words: &context.words,
            notes: Vec::new(),
        })
    }

    fn note(&mut self, key: &str, arguments: &[&dyn Argument]) {
        let arguments: Vec<_> = [&self.name as &dyn Argument].iter().chain(arguments).copied().collect();
        self.notes.push(self.words.format(key, &arguments));
    }

    fn build(mut self) -> Result<(ParamDiff, Vec<String>)> {
        let type_of = |param: &Param| param.param_type.clone().unwrap_or_default();
        let mut diff = ParamDiff {
            name: self.name.to_owned(),
            param_type: type_of(self.older),
            from_row_size: self.older_layout.row_size,
            to_row_size: self.newer_layout.row_size,
            to_hash: hash(self.newer)?,
            ..ParamDiff::default()
        };
        let newer_type = type_of(self.newer);
        if diff.param_type != newer_type {
            self.note("PARAM_Upgrader_Note_Type_Changed", &[&diff.param_type, &newer_type]);
        }
        if !self.older_layout.is_same(&self.newer_layout) {
            diff.field_moves = self.moves()?;
        }
        let map = FieldMap::new(&self.older_layout, &self.newer_layout, &diff.field_moves);

        let older: HashSet<_> = self.older_keys.iter().collect();
        diff.added_rows = self.newer_keys.iter().filter(|key| !older.contains(key)).copied().collect();
        diff.changed_rows = self.changed_rows(&map)?;
        diff.removed_rows = self.removed_rows()?;
        diff.order = self.order(&diff.removed_rows);
        if !map.is_identical {
            diff.field_defaults = self.defaults(&map)?;
        }
        if !diff.changed_rows.is_empty() {
            diff.value_remaps = self.remaps(&map)?;
        }
        Ok((diff, self.notes))
    }

    fn changed_rows(&self, map: &FieldMap) -> Result<Vec<RowChange>> {
        let mut changes = Vec::new();
        for &(older, newer) in &self.shared {
            let (older_name, newer_name) = (&self.older.rows()[older].name, &self.newer.rows()[newer].name);
            let row = self.newer.row_data(newer)?;
            if map.is_identical && older_name == newer_name && self.older.row_data(older)? == row {
                continue;
            }
            let made = DetachedRow {
                id: self.older_keys[older].id,
                name: newer_name.clone(),
                data: map.to_older(row, &self.newer_layout, &self.older_layout)?,
            };
            changes.extend(self.change(older, made)?);
        }
        Ok(changes)
    }

    fn removed_rows(&self) -> Result<Vec<RowChange>> {
        let mut shared = self.shared.iter().map(|(older, _)| *older).peekable();
        let mut removed = Vec::new();
        for (index, key) in self.older_keys.iter().enumerate() {
            if shared.next_if_eq(&index).is_some() {
                continue;
            }
            let change = self.change(index, self.older.new_row(key.id, None))?;
            removed.push(RowChange {
                position: index as i32,
                ..change.unwrap_or_else(|| RowChange { id: key.id, index: key.index, ..RowChange::default() })
            });
        }
        Ok(removed)
    }

    /// What turns a row into one of the older param. `None` when it is that already.
    fn change(&self, older: usize, mut made: DetachedRow) -> Result<Option<RowChange>> {
        let (key, row) = (self.older_keys[older], self.older.row_data(older)?);
        let name = &self.older.rows()[older].name;
        let mut change = RowChange { id: key.id, index: key.index, ..RowChange::default() };
        if *name != made.name {
            change.name_changed = true;
            change.name.clone_from(name);
        }
        let mut fields = IndexMap::new();
        for field in &self.older_layout.fields {
            if !field.is_same(row, field, &made.data)? {
                let text = format(&field.read(row)?);
                field.write(&mut made.data, &field.parse(&text)?)?;
                fields.insert(field.key.clone(), text);
            }
        }
        if made.data != row {
            // Something that no field covers, or a text with more behind its end
            change.data = Some(to_hex(row));
        } else if !fields.is_empty() {
            change.fields = Some(fields);
        }
        let has_changes = change.name_changed || change.data.is_some() || change.fields.is_some();
        Ok(has_changes.then_some(change))
    }

    /// The rows in the older order, when they don't come out in it by themselves.
    fn order(&mut self, removed: &[RowChange]) -> Option<Vec<RowKey>> {
        let older: HashSet<_> = self.older_keys.iter().collect();
        let mut made: Vec<_> = self.newer_keys.iter().filter(|key| older.contains(key)).copied().collect();
        for row in removed {
            made.insert((row.position as usize).min(made.len()), row.key());
        }
        if made == self.older_keys {
            return None;
        }
        self.note("PARAM_Upgrader_Note_Reordered", &[]);
        Some(self.older_keys.clone())
    }

    /// Whether a field has the same values as one of the newer param, in all rows that both have.
    fn has_same_values(&self, older: &LayoutField, newer: &LayoutField) -> Result<bool> {
        for &(older_row, newer_row) in &self.shared {
            if !older.is_same(self.older.row_data(older_row)?, newer, self.newer.row_data(newer_row)?)? {
                return Ok(false);
            }
        }
        Ok(true)
    }

    fn is_unused(&self, older: &LayoutField) -> Result<bool> {
        for &(row, _) in &self.shared {
            if !is_zero(&older.read(self.older.row_data(row)?)?) {
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// An older field moved when the newer version doesn't have it, but another one with exactly its values.
    fn moves(&mut self) -> Result<Vec<FieldMove>> {
        if self.shared.is_empty() {
            return Ok(Vec::new());
        }
        let mut by_target: IndexMap<String, Vec<String>> = IndexMap::new();
        for index in 0..self.older_layout.fields.len() {
            let from = &self.older_layout.fields[index];
            if self.newer_layout.counterpart(from).is_some() || self.is_unused(from)? {
                continue;
            }
            let mut targets = self.targets(from)?;
            if targets.len() > 1 {
                // `X_old` for `X` and the like
                let is_similar = |to: &&String| to.starts_with(&from.key) || from.key.starts_with(to.as_str());
                let similar: Vec<_> = targets.iter().filter(is_similar).cloned().collect();
                if similar.len() == 1 {
                    targets = similar;
                }
            }
            let from = from.key.clone();
            match &targets[..] {
                [] => {}
                [to] => by_target.entry(to.clone()).or_default().push(from),
                _ => self.note("PARAM_Upgrader_Note_Several_Targets", &[&from, &targets.join(", ")]),
            }
        }
        let mut moves = Vec::new();
        for (to, mut from) in by_target {
            if from.len() > 1 {
                self.note("PARAM_Upgrader_Note_Several_Sources", &[&from.join(", "), &to]);
            } else if let Some(from) = from.pop() {
                self.note("PARAM_Upgrader_Note_Moved", &[&from, &to]);
                moves.push(FieldMove { from, to });
            }
        }
        Ok(moves)
    }

    /// The newer fields with the values of an older one.
    fn targets(&self, from: &LayoutField) -> Result<Vec<String>> {
        let mut targets = Vec::new();
        for to in self.newer_layout.fields.iter().filter(|to| to.has_shape_of(from)) {
            if !self.has_same_values(from, to)? {
                continue;
            }
            // One that has always had these values isn't where they went
            let before = self.older_layout.counterpart(to).map(|index| &self.older_layout.fields[index]);
            let is_old = before.map(|before| self.has_same_values(before, to)).transpose()?.unwrap_or(false);
            if !is_old {
                targets.push(to.key.clone());
            }
        }
        Ok(targets)
    }

    /// For each new field, the value that at least half of the rows have. Rows start with zeroes, so one of those isn't there.
    fn defaults(&self, map: &FieldMap) -> Result<IndexMap<String, String>> {
        let mut defaults = IndexMap::new();
        let count = self.newer.rows().len();
        for (field, older) in self.newer_layout.fields.iter().zip(&map.older) {
            if older.is_some() {
                continue;
            }
            let mut counts: IndexMap<String, usize> = IndexMap::new();
            for row in 0..count {
                *counts.entry(format(&field.read(self.newer.row_data(row)?)?)).or_default() += 1;
            }
            // Of equal ones the first
            let most = counts.into_iter().rev().max_by_key(|(_, count)| *count);
            if let Some((value, _)) = most.filter(|(_, most)| most * 2 >= count) {
                if !is_zero(&field.parse(&value)?) {
                    defaults.insert(field.key.clone(), value);
                }
            }
        }
        Ok(defaults)
    }

    /// Values that nearly all rows had and that became another one in nearly all of them, such as 0 for "none" that became -1.
    fn remaps(&mut self, map: &FieldMap) -> Result<IndexMap<String, IndexMap<String, String>>> {
        let mut remaps = IndexMap::new();
        let mut notes = Vec::new();
        for (newer, older) in self.newer_layout.fields.iter().zip(&map.older) {
            let Some(older) = older.map(|older| &self.older_layout.fields[older]) else { continue };
            let older_row = |index: usize| self.older.row_data(self.shared[index].0);
            let newer_row = |index: usize| self.newer.row_data(self.shared[index].1);
            let all: Vec<_> = (0..self.shared.len()).collect();
            let had = most(&all, |a, b| older.is_same(older_row(a)?, older, older_row(b)?))?;
            // The change of a few rows is one of the balance
            if had.len() < 20 || had.len() * 10 < all.len() * 9 {
                continue;
            }
            let have = most(&had, |a, b| newer.is_same(newer_row(a)?, newer, newer_row(b)?))?;
            if have.len() * 100 < had.len() * 95 {
                continue;
            }
            let (from, to) = (format(&older.read(older_row(had[0])?)?), format(&newer.read(newer_row(have[0])?)?));
            if from != to {
                let arguments: [&dyn Argument; 6] = [&self.name, &newer.key, &from, &to, &have.len(), &all.len()];
                notes.push(self.words.format("PARAM_Upgrader_Note_Remapped", &arguments));
                remaps.insert(newer.key.clone(), IndexMap::from([(from, to)]));
            }
        }
        self.notes.append(&mut notes);
        Ok(remaps)
    }
}

/// Those that are the same, when they are more than half of all. (The vote of Boyer and Moore: formatting and counting every
/// value would take much longer.)
fn most(all: &[usize], is_same: impl Fn(usize, usize) -> Result<bool>) -> Result<Vec<usize>> {
    let Some(mut candidate) = all.first().copied() else { return Ok(Vec::new()) };
    let mut votes = 0_usize;
    for &one in all {
        if votes == 0 {
            candidate = one;
        }
        match is_same(candidate, one)? {
            true => votes += 1,
            false => votes -= 1,
        }
    }
    let mut same = Vec::with_capacity(all.len());
    for &one in all {
        if is_same(candidate, one)? {
            same.push(one);
        }
    }
    same.truncate(if same.len() * 2 > all.len() { same.len() } else { 0 });
    Ok(same)
}
