use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use sb_contract::{AppError, DocId, Result};
use sb_fields::Value;

use super::step::Change;
use crate::entities::{visit_references, Targets};
use crate::session::MapSession;

/// What the references mean before an edit, to correct those that would mean something else afterwards.
pub(super) struct Meanings {
    maps: Vec<(DocId, Arc<Targets<u32>>)>,
    /// Where the objects were.
    homes: HashMap<u32, DocId>,
}

impl Meanings {
    /// For the maps where these changes add, remove, rename, sort or replace objects.
    pub fn of(session: &MapSession, changes: &[Change]) -> Result<Self> {
        let mut docs = Vec::new();
        for change in changes {
            match change {
                Change::Insert { map, .. } | Change::Remove { map, .. } | Change::Order { map, .. } => {
                    docs.push(*map);
                }
                // One that is only added by the step isn't there yet
                Change::Set { object, .. } | Change::Replace { object, .. } => {
                    docs.extend(session.map_of(*object).map(|map| map.id()));
                }
                _ => {}
            }
        }
        docs.sort_unstable();
        docs.dedup();
        let (mut maps, mut homes) = (Vec::new(), HashMap::new());
        for doc in docs {
            let map = session.map(doc)?;
            homes.extend(map.entries().map(|(id, ..)| (id, doc)));
            maps.push((doc, Targets::of(map)));
        }
        Ok(Self { maps, homes })
    }

    /// The new names for references that don't mean what they did. Those to an object that isn't in the map any more,
    /// or is one of `except`, stay as they are. Fails if nothing could refer to an object any more.
    pub fn lost(&self, session: &MapSession, except: &HashSet<u32>) -> Result<Vec<Change>> {
        let mut changes = Vec::new();
        let mut lost = None;
        for (doc, before) in &self.maps {
            let Ok(map) = session.map(*doc) else { continue };
            let after = Targets::of(map);
            let changed = before.changed_in(&after, |id| map.entity(id).is_ok());
            let has_moved = |id: &u32| self.homes.get(id).is_some_and(|home| home != doc);
            if changed.is_empty() && !map.objects().iter().any(has_moved) {
                continue;
            }
            for (object, _, entry) in map.entries() {
                let was_elsewhere = self.homes.get(&object).filter(|home| *home != doc);
                // The references of a new object are taken as those of the map it is in
                let before = was_elsewhere.and_then(|home| self.targets_in(*home)).unwrap_or(before);
                let is_new = !self.homes.contains_key(&object);
                visit_references(entry, &mut |path, scope, name| {
                    if was_elsewhere.is_none() && !changed.concern(scope, name) {
                        return;
                    }
                    let Some(target) = before.find(scope, name).filter(|target| !except.contains(target)) else {
                        return;
                    };
                    let now = after.find(scope, name);
                    // A copy that already names another copy
                    let is_settled = is_new && now.is_some_and(|now| !self.homes.contains_key(&now));
                    if now == Some(target) || is_settled || map.entity(target).is_err() {
                        return;
                    }
                    let target = (target, map.name_of(target));
                    match after.text_for(scope, target.0, &target.1) {
                        Some(name) => {
                            changes.push(Change::Set { object, path: path.to_vec().into(), value: Value::String(name) })
                        }
                        // One that got another class is no target for this field, and it keeps the name as in the C#
                        None if !after.is_meant(scope, target.0, &target.1) => {}
                        None => {
                            lost.get_or_insert_with(|| (map.name_of(object).into_owned(), target.1.into_owned()));
                        }
                    }
                });
            }
        }
        let Some((referrer, name)) = lost else { return Ok(changes) };
        Err(AppError::refused(format!(
            "\"{referrer}\" couldn't find the object that it refers to by the name \"{name}\""
        )))
    }

    fn targets_in(&self, map: DocId) -> Option<&Targets<u32>> {
        self.maps.iter().find(|(doc, _)| *doc == map).map(|(_, targets)| targets.as_ref())
    }
}
