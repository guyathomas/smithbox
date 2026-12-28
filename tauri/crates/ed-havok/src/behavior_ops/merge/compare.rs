//! Three-way comparison of a behavior graph, independent of its object numbers and the
//! positions of names in the string data.
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;

use sb_contract::{AppError, Result};
use sb_havok::HavokDocument;

use super::index::Key;
use super::plan::{Action, Change, Owner, Plan, Rule};
use super::tree::{Kind, Side, Tree};
use crate::behavior_core::{Behavior, Symbols};
use crate::doc_model::{for_each_child, HavokMeta, IndexRole};

pub(super) fn analyse(base: Behavior, mine: Behavior, source: Arc<HavokDocument>, meta: &HavokMeta) -> Result<Plan> {
    let symbols =
        Arc::new(Symbols::new(&source).ok_or_else(|| AppError::invalid("The selected file has no behavior graph."))?);
    let incoming = Behavior::new(&source, &symbols);
    let cmp = Compare { base: Side::new(base, meta), mine: Side::new(mine, meta), theirs: Side::new(incoming, meta) };
    let aliases = cmp
        .theirs
        .index
        .places
        .iter()
        .filter_map(|(key, p)| Some((p.as_object()?, cmp.mine.index.places.get(key)?.as_object()?)))
        .collect();
    let mut plan =
        Plan { source: source.clone(), symbols: symbols.clone(), aliases, changes: Vec::new(), notes: Vec::new() };
    cmp.names(&mut plan)?;
    cmp.objects(&mut plan)?;
    Ok(plan)
}

pub(super) struct Compare<'a> {
    pub base: Side<'a>,
    pub mine: Side<'a>,
    pub theirs: Side<'a>,
}

fn name_change(owner: Owner, action: Action, rule: Rule) -> Change {
    Change { owner, path: String::new(), values: Default::default(), action, rule }
}

impl Compare<'_> {
    fn names(&self, plan: &mut Plan) -> Result<()> {
        let (b, m, t) = (&self.base.index, &self.mine.index, &self.theirs.index);
        for name in t.distinct(IndexRole::Event) {
            if t.events[name] <= *b.events.get(name).unwrap_or(&0) {
                continue;
            }
            if !m.events.contains_key(name) {
                plan.changes.push(name_change(Owner::Event(name.clone()), Action::AddEvent, Rule::Always));
            } else if m.events[name] < t.events[name] {
                plan.notes.push(format!(
                    "The other file has extra copies of event {name}. References use the existing copies."
                ));
            }
        }
        for name in b.distinct(IndexRole::Event).filter(|name| m.events.contains_key(*name)) {
            match t.events.get(name) {
                None => plan.changes.push(name_change(
                    Owner::Event(name.clone()),
                    Action::DeleteEvent,
                    Rule::Optional(false),
                )),
                Some(n) if *n < b.events[name] => {
                    plan.notes.push(format!("Only some copies of event {name} were removed. They are kept."))
                }
                _ => (),
            }
        }
        for name in t.distinct(IndexRole::Variable) {
            let owner = Owner::Variable(name.clone());
            let i = t.vars[name];
            let base = b.vars.get(name).map(|&index| self.base.variable(index)).transpose()?;
            let theirs = self.theirs.variable(i)?;
            if base.as_ref() == Some(&theirs) {
                continue;
            }
            match m.vars.get(name) {
                None if self.theirs.file.snapshot_variable(i).is_some() => {
                    let rule = if base.is_none() { Rule::Always } else { Rule::Optional(false) };
                    plan.changes.push(name_change(owner, Action::AddVariable(i), rule));
                }
                None => plan.notes.push(format!("Variable {name} has no complete initial value.")),
                Some(&ours) => {
                    let mine = self.mine.variable(ours)?;
                    if self.mine.file.variable_type(ours) != self.theirs.file.variable_type(i) {
                        // Never apply a type edit independently of the corresponding initial
                        // value. A scalar becomes a list index for a vector or pointer.
                        let label = |side: &Side, n: i32| {
                            side.file.variable_type(n).map(|ty| ty.to_string()).unwrap_or_default()
                        };
                        let values = [
                            b.vars.get(name).map(|&n| label(&self.base, n)).unwrap_or_default(),
                            label(&self.mine, ours),
                            label(&self.theirs, i),
                        ];
                        let action = Action::Retype(i);
                        let rule = if base.as_ref() == Some(&mine) { Rule::Always } else { Rule::Conflict };
                        plan.changes.push(Change {
                            owner,
                            action,
                            rule,
                            values,
                            path: "Definition and initial value".into(),
                        });
                    } else {
                        self.fields(plan, &owner, "", base.as_ref(), &mine, &theirs)?;
                    }
                }
            }
        }
        for name in b.distinct(IndexRole::Variable) {
            if m.vars.contains_key(name) && !t.vars.contains_key(name) {
                plan.changes.push(name_change(
                    Owner::Variable(name.clone()),
                    Action::DeleteVariable,
                    Rule::Optional(false),
                ));
            }
        }
        Ok(())
    }

    fn objects(&self, plan: &mut Plan) -> Result<()> {
        let (b, m, t) = (&self.base.index, &self.mine.index, &self.theirs.index);
        let mut unmatched = Vec::new();
        let mut repeated = HashSet::new();
        for key in b.objects.iter().chain(&m.objects).chain(&t.objects) {
            if key.copy > 0 && repeated.insert((key.class, &key.name)) {
                plan.notes.push(format!("Repeated {} {} objects are paired in encounter order.", key.class, key.name));
            }
        }
        for key in &t.objects {
            let changed = b.places.contains_key(key);
            if !changed && !m.places.contains_key(key) {
                unmatched.push((key, false));
                continue;
            }
            let theirs = self.theirs.object(key)?;
            let base = changed.then(|| self.base.object(key)).transpose()?;
            if base.as_ref() == Some(&theirs) && (!theirs.names_in_lists() || !m.places.contains_key(key)) {
                continue;
            }
            let Some(place) = m.places.get(key) else {
                unmatched.push((key, true));
                continue;
            };
            let mine = self.mine.object(key)?;
            let owner = Owner::Object(place.clone(), key.to_string().into());
            self.fields(plan, &owner, "", base.as_ref(), &mine, &theirs)?;
        }
        self.notes(plan, unmatched);
        Ok(())
    }

    fn notes(&self, plan: &mut Plan, unmatched: Vec<(&Key, bool)>) {
        let (b, m, t) = (&self.base, &self.mine, &self.theirs);
        let mut pending = Vec::new();
        let doc = t.file.document;
        for change in &plan.changes {
            if let Action::Insert { source, .. } | Action::Field { source, .. } = &change.action {
                pending.push(source.clone());
            }
        }
        let mut covered = HashSet::new();
        while let Some(place) = pending.pop() {
            if let Some(items) = place.items(doc) {
                pending.extend((0..items.len()).map(|i| place.item(i)));
                continue;
            }
            let Some(target) = place.target(doc) else { continue };
            if !covered.insert(target.clone())
                || t.index.named.get(&target).is_some_and(|k| m.index.places.contains_key(k))
            {
                continue;
            }
            if let Some(record) = t.file.record(&target) {
                for_each_child(doc, &target, record, |child, _| pending.push(child));
            }
        }
        let mut added = BTreeMap::new();
        for (key, restore) in unmatched {
            if covered.contains(&t.index.places[key]) {
                continue;
            }
            if restore {
                plan.notes.push(format!(
                    "The other file changed {key}, which this project removed. No list entry can restore it."
                ));
            } else {
                *added.entry(key.class).or_insert(0) += 1;
            }
        }
        for (class, n) in added {
            plan.notes
                .push(format!("{n} added {class} objects have no incoming reference or list entry to bring them in."));
        }
        let mut removed = BTreeMap::new();
        for key in b.index.objects.iter().filter(|k| !t.index.places.contains_key(k)) {
            *removed.entry(key.class).or_insert(0) += 1;
        }
        for (class, n) in removed {
            plan.notes.push(format!(
                "{n} {class} objects are absent in the other file. Review list removals and references."
            ));
        }
        let base_ids: HashSet<_> = b.file.symbols.selectors.iter().map(|p| b.file.int(p, "animId")).collect();
        let ours: HashMap<_, _> = m
            .file
            .symbols
            .selectors
            .iter()
            .filter(|p| m.index.named.get(*p).is_none_or(|k| !b.index.places.contains_key(k)))
            .map(|p| (m.file.int(p, "animId"), m.file.text(p, "name")))
            .collect();
        for p in t.file.symbols.selectors.iter().filter(|p| covered.contains(*p)) {
            let id = t.file.int(p, "animId");
            if let Some(name) = ours.get(&id).filter(|_| !base_ids.contains(&id)) {
                plan.notes.push(format!(
                    "Selectors {} and {name} both use new animation ID {id}. Check that they refer to the same move.",
                    t.file.text(p, "name")
                ));
            }
        }
    }

    pub fn fields(
        &self,
        plan: &mut Plan,
        owner: &Owner,
        path: &str,
        base: Option<&Tree>,
        mine: &Tree,
        theirs: &Tree,
    ) -> Result<()> {
        if mine == theirs || (base == Some(theirs) && !theirs.names_in_lists()) {
            return Ok(());
        }
        match (&mine.kind, &theirs.kind, base.map(|b| &b.kind)) {
            (Kind::Object(a, m), Kind::Object(b, t), old)
                if a == b && old.is_none_or(|old| matches!(old,Kind::Object(c,_) if c==b)) =>
            {
                let old = match old {
                    Some(Kind::Object(_, v)) => Some(v),
                    _ => None,
                };
                for (i, (label, value)) in t.iter().enumerate() {
                    let Some((_, ours)) = m.get(i).filter(|(name, _)| name == label) else { continue };
                    let old = old.and_then(|v| v.get(i)).filter(|(name, _)| name == label).map(|(_, v)| v);
                    let label = label.strip_prefix("m_").unwrap_or(label);
                    let path = if path.is_empty() { label.to_owned() } else { format!("{path}.{label}") };
                    self.fields(plan, owner, &path, old, ours, value)?;
                }
                return Ok(());
            }
            (Kind::Vector(m), Kind::Vector(t), old)
                if m.len() == t.len() && old.is_none_or(|o| matches!(o,Kind::Vector(b) if b.len()==t.len())) =>
            {
                for (i, (ours, theirs)) in m.iter().zip(t).enumerate() {
                    let old = match old {
                        Some(Kind::Vector(b)) => b.get(i),
                        _ => None,
                    };
                    self.fields(plan, owner, &format!("{path}[{i}]"), old, ours, theirs)?;
                }
                return Ok(());
            }
            (Kind::List(..), Kind::List(..), Some(Kind::List(..)) | None) => {
                return self.lists(plan, owner, path, base, mine, theirs)
            }
            _ => (),
        }
        if base == Some(theirs) {
            return Ok(());
        }
        // A changed shape is a single replacement, with all changes below it included. An area
        // whose shape only we changed has nowhere safe to put individual incoming fields.
        let scalar = |tree: &Tree| matches!(tree.kind, Kind::Value(_) | Kind::Number(..));
        let shape = |tree: &Tree| match &tree.kind {
            Kind::Object(name, ..) => Some((*name, 0)),
            Kind::Vector(v) => Some(("#", v.len())),
            Kind::List(..) => Some(("list", 0)),
            _ => None,
        };
        let stable = scalar(theirs) && scalar(mine);
        let can_replace = base.is_some_and(|base| {
            if scalar(theirs) {
                return !scalar(base) && !scalar(mine);
            }
            shape(theirs).is_none() || shape(theirs) != shape(base)
        });
        if let (Some(source), Some(destination)) = (&theirs.place, &mine.place) {
            if stable || can_replace {
                let values = [
                    base.map(|tree| tree.text(&self.base)).unwrap_or_else(|| "—".into()),
                    mine.text(&self.mine),
                    theirs.text(&self.theirs),
                ];
                let action = Action::Field { source: source.clone(), destination: destination.clone() };
                let rule = if base == Some(mine) { Rule::Always } else { Rule::Conflict };
                plan.changes.push(Change { owner: owner.clone(), path: path.into(), values, action, rule });
                return Ok(());
            }
        }
        plan.notes.push(format!("{} · {path} has incompatible structure. The project keeps its value.", owner.text()));
        Ok(())
    }
}
