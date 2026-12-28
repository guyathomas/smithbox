//! Import graph fragments with a single identity map for the whole merge. Pointers to live
//! named objects retain local edits. Embedded records (transitions, bindings and event
//! properties) also need their numeric references translated.
use std::collections::{HashMap, HashSet};

use sb_contract::{AppError, Result};
use sb_havok::{Items, ObjectId, Record, Value};

use crate::behavior_core::{int, same, Behavior, Copier};
use crate::behavior_ops::{AnimationName, Operation};
use crate::doc_model::{gone, IndexRole, Place, Step};

use super::index::state_key;
use super::plan::Plan;

pub(super) struct Imports<'a> {
    pub incoming: Behavior<'a>,
    aliases: &'a HashMap<ObjectId, ObjectId>,
    pub copies: HashMap<ObjectId, ObjectId>,
    /// Indexed by source state so a reference can name a state to be inserted later.
    pub ids: HashMap<Place, i32>,
}

#[derive(Default)]
pub(super) struct Added {
    pub copies: Vec<(ObjectId, ObjectId)>,
    pub dropped: usize,
}

impl<'a> Imports<'a> {
    pub fn new(plan: &'a Plan) -> Self {
        Self {
            incoming: Behavior::new(&plan.source, &plan.symbols),
            aliases: &plan.aliases,
            copies: HashMap::new(),
            ids: HashMap::new(),
        }
    }

    fn number(&self, live: Behavior, source: &Place, role: IndexRole, index: i32) -> Result<i32> {
        let file = self.incoming;
        if role == IndexRole::State {
            let Some(machine) = file.owning_state_machine(source) else { return Ok(index) };
            let Some(live_id) = machine.as_object().and_then(|id| self.aliases.get(&id)) else {
                // The machine itself was imported. Its IDs are local to it.
                return Ok(index);
            };
            let Some(state) = file.state(&machine, index) else { return Ok(index) };
            if let Some(id) = self.ids.get(&state) {
                return Ok(*id);
            }
            let name = state_key(file, &machine, index).ok_or_else(gone)?;
            let live_machine = Place::from(*live_id);
            return live
                .state_names(&live_machine)
                .filter(|(_, n)| *n == name.0.as_ref())
                .nth(name.1)
                .map(|(id, _)| id)
                .ok_or_else(|| AppError::refused(format!("Missing state {name} in {}.", live.label(&live_machine))));
        }
        let names = file.names(role).unwrap_or_default();
        let Some(name) = names.get(index) else { return Ok(-1) };
        let occurrence = names.occurrence_of(index);
        live.names(role)
            .and_then(|names| names.index_of(name, occurrence))
            .ok_or_else(|| AppError::refused(format!("Missing {role:?} {name}.")))
    }

    /// Replace a variable at its current index so all existing bindings keep pointing at
    /// that variable. Compact an obsolete list slot only when no other word references it.
    pub fn retype(&self, op: &mut Operation, name: &str, source: i32) -> Result<Added> {
        let live = op.behavior;
        let file = self.incoming;
        let index = live.find_variable(name).ok_or_else(gone)?;
        let lists = op.variable_lists()?;
        let info = file.variable_info(source).and_then(|p| file.record(&p)).ok_or_else(gone)?;
        let mut word = file.variable_value(source).and_then(|p| file.record(&p)).cloned().ok_or_else(gone)?;
        let ty = file.variable_type(source).ok_or_else(gone)?;
        if let Some(old) = live.listed_value(index) {
            op.delete_listed_value(index, &old, &lists.words)?;
        }
        let mut changed = Added::default();
        if let Some((field, _)) = ty.value_list() {
            let destination = op.list(&lists.values, field).ok_or_else(gone)?;
            let original = file.listed_value(source).ok_or_else(gone)?;
            let (value, added) = self.import(op, &original)?;
            let slot = op.draft.push(&destination, value)?;
            word.set("value", slot as i64)?;
            changed = added;
        }
        if let (Some(dest), Some(source)) = (live.variable_bounds(index), file.variable_bounds(source)) {
            op.draft.set(&dest, file.record(&source).ok_or_else(gone)?.clone())?;
        }
        op.draft.set_item(&lists.infos, index as usize, info.clone())?;
        op.draft.set_item(&lists.words, index as usize, word)?;
        Ok(changed)
    }

    /// A single value of an existing object. A changed clip name also needs to update the
    /// corresponding animation list (in the character document for Dark Souls III).
    pub fn field(&self, op: &mut Operation, source: &Place, dest: &Place) -> Result<Added> {
        if let Some((owner, Step::Field(n))) = source.split_last() {
            let record = self.incoming.record(&owner).ok_or_else(gone)?;
            let ty = record.ty();
            let field = &*ty.fields()[n as usize].name;
            if &*ty.identity == "hkbClipGenerator" && field == "animationName" {
                let (live, _) = dest.split_last().ok_or_else(gone)?;
                let animation = self.incoming.text(&owner, field);
                clip(op, &live, animation)?;
                op.draft.set(dest, animation)?;
                return Ok(Added::default());
            }
            if let Some((_, role)) = op
                .context
                .meta
                .index_fields(self.incoming.document.profile.sdk, ty)
                .iter()
                .copied()
                .find(|(field, _)| *field == n as usize)
            {
                if let Some(id) = int(record, field) {
                    let role = self.incoming.role_in(&owner, role);
                    op.draft.set(dest, self.number(op.behavior, &owner, role, id)?)?;
                    return Ok(Added::default());
                }
            }
        }
        let (value, added) = self.import(op, source)?;
        op.draft.set(dest, value)?;
        Ok(added)
    }

    pub fn import(&self, op: &mut Operation, source: &Place) -> Result<(Value, Added)> {
        let instead = |id| self.aliases.get(&id).or_else(|| self.copies.get(&id)).copied();
        let mut copier = Copier::to_other_file(self.incoming.document, instead);
        let mut value = clone_value(&mut copier, op, self.incoming, source)?;
        let mut lost = HashSet::new();
        let mut fix = Fix { imports: self, op, copier: &copier, lost: &mut lost };
        fix.value(source, &mut value)?;
        let mut copies: Vec<_> = copier.copies().collect();
        // Animation path allocation follows creation order even when hash seeds differ.
        copies.sort_by_key(|(_, copy)| *copy);
        for &(from, to) in &copies {
            let at = Place::from(to);
            let mut record = fix.op.record(&at).ok_or_else(gone)?.clone();
            fix.record(&from.into(), &mut record)?;
            *fix.op.draft.new_mut(&at).ok_or_else(gone)? = record;
            if self.incoming.class_name(&from.into()) == "hkbClipGenerator" {
                clip(fix.op, &at, self.incoming.text(&from.into(), "animationName"))?;
            }
        }
        if !lost.is_empty() {
            op.leave_out_bindings(&copier, &lost)?;
        }
        Ok((value, Added { copies, dropped: lost.len() }))
    }
}

fn clip(op: &mut Operation, place: &Place, animation: &str) -> Result<()> {
    let b = op.behavior;
    let known = b.symbols.clips.iter().find(|p| **p != *place && same(b.text(p, "animationName"), animation));
    if op.record(place).and_then(|r| r.get("animationInternalId")).is_none() {
        return if known.is_none() { op.list_in_character_file(animation) } else { Ok(()) };
    }
    let number = match known {
        Some(p) => i64::from(b.int(p, "animationInternalId")),
        None => {
            let category = AnimationName::parse(animation)
                .ok_or_else(|| op.refuse("HAVOK_BehaviorActions_Error_Clip_Animation_Name", &[&animation]))?
                .category;
            op.animation_number(animation, category)?
        }
    };
    op.draft.set_field(place, "animationInternalId", number)
}

fn clone_value(copier: &mut Copier, op: &mut Operation, file: Behavior, source: &Place) -> Result<Value> {
    if let Some(target) = source.target(file.document) {
        return copier.copy(&mut op.draft, &target);
    }
    let mut value = source.value(file.document).ok_or_else(gone)?;
    if let Value::Array(array) = &mut value {
        match &mut array.items {
            Items::Records(records) => {
                for (i, record) in records.iter_mut().enumerate() {
                    let Value::Record(copy) = copier.copy(&mut op.draft, &source.item(i))? else { return Err(gone()) };
                    *record = *copy;
                }
            }
            Items::Values(values) => {
                for (i, entry) in values.iter_mut().enumerate() {
                    *entry = clone_value(copier, op, file, &source.item(i))?;
                }
            }
            _ => (),
        }
    }
    Ok(value)
}

struct Fix<'a, 'b, 'c> {
    imports: &'a Imports<'a>,
    op: &'b mut Operation<'c>,
    copier: &'b Copier<'a>,
    lost: &'b mut HashSet<Place>,
}

impl Fix<'_, '_, '_> {
    fn value(&mut self, place: &Place, value: &mut Value) -> Result<()> {
        match value {
            Value::Record(record) => self.record(place, record)?,
            Value::Array(array) => match &mut array.items {
                Items::Records(records) => {
                    for (i, record) in records.iter_mut().enumerate() {
                        self.record(&place.item(i), record)?;
                    }
                }
                Items::Values(values) => {
                    for (i, value) in values.iter_mut().enumerate() {
                        self.value(&place.item(i), value)?;
                    }
                }
                _ => (),
            },
            _ => (),
        }
        Ok(())
    }

    fn record(&mut self, place: &Place, record: &mut Record) -> Result<()> {
        let file = self.imports.incoming;
        let ty = record.ty();
        let original = file.record(place).ok_or_else(gone)?;
        for &(n, role) in &*self.op.context.meta.index_fields(file.document.profile.sdk, ty) {
            let name = &ty.fields()[n].name;
            let Some(index) = int(original, name) else { continue };
            let role = file.role_in(place, role);
            match self.imports.number(self.op.behavior, place, role, index) {
                Ok(id) => record.set(name, id)?,
                Err(error)
                    if matches!(role, IndexRole::Variable | IndexRole::CharacterProperty)
                        && record.get("memberPath").is_some() =>
                {
                    let Some(copy) = self.copier.copy_of(place) else { return Err(error) };
                    self.lost.insert(copy);
                }
                Err(error) => return Err(error),
            }
        }
        if let Some(&id) = self.imports.ids.get(place) {
            record.set("stateId", id)?;
        }
        for (n, field) in ty.fields().iter().enumerate().filter(|(_, field)| field.is_serialized()) {
            if let Some(value @ (Value::Array(_) | Value::Record(_))) = record.get_mut(&field.name) {
                self.value(&place.then(Step::Field(n as u16)), value)?;
            }
        }
        Ok(())
    }
}
