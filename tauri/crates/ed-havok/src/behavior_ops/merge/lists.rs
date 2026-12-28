//! List changes are independent decisions. A group's entry can be new, changed, restored,
//! removed or moved. A move only permutes entries all three graphs share.
use std::collections::HashMap;

use sb_contract::Result;

use super::compare::Compare;
use super::index::Entry;
use super::plan::{Action, Change, Owner, Plan, Rule};
use super::tree::{Kind, Side, Tree};

fn differs(a: &Side, l: &Tree, b: &Side, r: &Tree) -> Result<bool> {
    Ok(match (&l.kind, &r.kind) {
        (Kind::Ref(left), Kind::Ref(right)) => a.object(left)? != b.object(right)?,
        _ => l != r,
    })
}

fn by_key<'a>(order: &'a [Entry], items: &'a [Tree]) -> HashMap<&'a Entry, &'a Tree> {
    order.iter().zip(items).collect()
}

impl Compare<'_> {
    pub fn lists(
        &self,
        plan: &mut Plan,
        owner: &Owner,
        path: &str,
        base: Option<&Tree>,
        mine: &Tree,
        theirs: &Tree,
    ) -> Result<()> {
        let (Kind::List(our_order, ours, _), Kind::List(order, their, append)) = (&mine.kind, &theirs.kind) else {
            return Ok(());
        };
        let Some(list) = mine.place.as_ref() else { return Ok(()) };
        let (base_order, b) = match base.map(|b| &b.kind) {
            Some(Kind::List(order, items, _)) => (order.as_ref(), by_key(order, items)),
            _ => (&[][..], HashMap::new()),
        };
        let m = by_key(our_order, ours);
        let t = by_key(order, their);
        for (at, (key, entry)) in order.iter().zip(their).enumerate() {
            let label = format!("{path}[{key}]");
            let old = b.get(key).copied();
            if let Some(ours) = m.get(key) {
                self.fields(plan, owner, &label, old, ours, entry)?;
            } else if base.is_some() {
                let Some(source) = &entry.place else { continue };
                if let Some(old) = old {
                    if !differs(&self.base, old, &self.theirs, entry)? {
                        continue;
                    }
                }
                let state = path == "states"
                    && matches!(owner,Owner::Object(p,_) if self.mine.file.class_name(p)=="hkbStateMachine");
                let action = Action::Insert {
                    source: source.clone(),
                    list: list.clone(),
                    order: order.clone(),
                    at,
                    append: *append,
                    state,
                };
                let rule = Rule::Optional(old.is_none());
                let values =
                    [old.map(|old| old.text(&self.base)).unwrap_or_default(), "—".into(), entry.text(&self.theirs)];
                plan.changes.push(Change { owner: owner.clone(), path: label, values, action, rule });
            }
        }
        let common = |keys: &[Entry]| {
            keys.iter()
                .filter(|k| b.contains_key(*k) && m.contains_key(*k) && t.contains_key(*k))
                .cloned()
                .collect::<Vec<_>>()
        };
        if !append && !base_order.is_empty() {
            let old = common(base_order);
            let from = common(our_order);
            let to = common(order);
            if old.len() > 1 && to != old && to != from {
                let text = |order: &[Entry]| order.iter().map(ToString::to_string).collect::<Vec<_>>().join(" → ");
                let values = [text(&old), text(&from), text(&to)];
                let action = Action::Reorder { list: list.clone(), order: to };
                plan.changes.push(Change {
                    owner: owner.clone(),
                    path: path.into(),
                    values,
                    action,
                    rule: Rule::Optional(old == from),
                });
            }
        }
        for key in base_order.iter().filter(|k| !t.contains_key(*k)) {
            let Some(ours) = m.get(key) else { continue };
            let Some(item) = &ours.place else { continue };
            let changed = differs(&self.base, b[key], &self.mine, ours)?;
            let values = [b[key].text(&self.base), ours.text(&self.mine), "—".into()];
            let action = Action::Remove { item: item.clone() };
            plan.changes.push(Change {
                owner: owner.clone(),
                path: format!("{path}[{key}]"),
                values,
                action,
                rule: Rule::Optional(!changed),
            });
        }
        Ok(())
    }
}
