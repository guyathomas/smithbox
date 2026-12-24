//! Undo and redo, when a cutscene was edited in another view since.
//!
//! A step knows the content from before and after it. To undo it, what it changed gets its old value back, and everything
//! else stays as it is now. That works down to single events: only when the same one was changed since, it can't be done.

use std::collections::{HashMap, HashSet};
use std::hash::Hash;
use std::sync::Arc;

use indexmap::IndexMap;

use super::content::{Content, Cut, Event, Link, Resource, Timeline};

/// Something that a step changes was changed by another one since.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Conflict;

type Result<T> = std::result::Result<T, Conflict>;

/// Does to `now` what makes `to` of `from`. The answer is also the ids of the parts that changed.
pub fn merge(from: &Content, to: &Content, now: &Content) -> Result<(Content, Vec<u32>)> {
    let mut ids = Vec::new();
    let merged = Content {
        header: value(&from.header, &to.header, &now.header)?,
        resources: list(&from.resources, &to.resources, &now.resources, &mut ids)?,
        cuts: list(&from.cuts, &to.cuts, &now.cuts, &mut ids)?,
        havok: match Arc::ptr_eq(&from.havok, &to.havok) {
            true => now.havok.clone(),
            false => Arc::new(map(&from.havok, &to.havok, &now.havok)?),
        },
        cameras: match Arc::ptr_eq(&from.cameras, &to.cameras) {
            true => now.cameras.clone(),
            false => {
                let by_id = |content: &Content| -> IndexMap<String, _> {
                    content.cameras.iter().map(|(id, keys)| (id.to_owned(), keys.clone())).collect()
                };
                let mut cameras = (*now.cameras).clone();
                let merged = map(&by_id(from), &by_id(to), &by_id(now))?;
                let gone: Vec<_> = now.cameras.iter().map(|(id, _)| id.to_owned()).collect();
                for id in gone.iter().filter(|id| !merged.contains_key(*id)) {
                    cameras.set(id, None);
                }
                for (id, keys) in merged {
                    cameras.set(&id, Some(keys));
                }
                let (from, to) = (&from.cameras.baked, &to.cameras.baked);
                cameras.baked.retain(|id| to.contains(id) || !from.contains(id));
                cameras.baked.extend(to.difference(from).cloned());
                Arc::new(cameras)
            }
        },
    };
    // Such as an event that got a resource which this takes away
    if Faults::of(&merged).is_worse_than(&Faults::of(now)) {
        return Err(Conflict);
    }
    Ok((merged, ids))
}

fn is_same<T: PartialEq>(a: &Arc<T>, b: &Arc<T>) -> bool {
    Arc::ptr_eq(a, b) || a == b
}

/// A value that is changed as a whole.
fn value<T: PartialEq + Clone>(from: &T, to: &T, now: &T) -> Result<T> {
    if from == to {
        Ok(now.clone())
    } else if now == from || now == to {
        Ok(to.clone())
    } else {
        Err(Conflict)
    }
}

fn map<K, V>(from: &IndexMap<K, V>, to: &IndexMap<K, V>, now: &IndexMap<K, V>) -> Result<IndexMap<K, V>>
where
    K: Hash + Eq + Clone,
    V: PartialEq + Clone,
{
    let mut merged = now.clone();
    for key in from.keys().chain(to.keys().filter(|key| !from.contains_key(*key))) {
        match value(&from.get(key), &to.get(key), &now.get(key))? {
            Some(value) => drop(merged.insert(key.clone(), value.clone())),
            None => drop(merged.shift_remove(key)),
        }
    }
    Ok(merged)
}

trait Part: PartialEq + Sized {
    fn id(&self) -> u32;
    fn merge(from: &Self, to: &Self, now: &Self, ids: &mut Vec<u32>) -> Result<Self>;
}

/// The parts that aren't in both `from` and `to` are taken out or put in, after the one they follow in `to`.
fn list<T: Part>(from: &[Arc<T>], to: &[Arc<T>], now: &[Arc<T>], ids: &mut Vec<u32>) -> Result<Vec<Arc<T>>> {
    let is_untouched = from.len() == to.len() && from.iter().zip(to).all(|(from, to)| Arc::ptr_eq(from, to));
    if is_untouched {
        return Ok(now.to_vec());
    }
    let by_id =
        |list: &[Arc<T>]| -> HashMap<u32, Arc<T>> { list.iter().map(|part| (part.id(), part.clone())).collect() };
    let (old, new) = (by_id(from), by_id(to));
    let mut merged = Vec::with_capacity(to.len());
    for part in now {
        let id = part.id();
        match (old.get(&id), new.get(&id)) {
            (Some(from), Some(to)) if is_same(from, to) => merged.push(part.clone()),
            (Some(from), Some(to)) => {
                ids.push(id);
                merged.push(match is_same(from, part) {
                    true => to.clone(),
                    false => Arc::new(T::merge(from, to, part, ids)?),
                });
            }
            // Taken out
            (Some(from), None) if is_same(from, part) => ids.push(id),
            (Some(_), None) => return Err(Conflict),
            // Put in already
            (None, Some(to)) if !is_same(to, part) => return Err(Conflict),
            (None, _) => merged.push(part.clone()),
        }
    }
    let is_here: HashSet<_> = now.iter().map(|part| part.id()).collect();
    let mut after = None;
    for part in to {
        let id = part.id();
        match old.get(&id) {
            None if !is_here.contains(&id) => {
                let place = after.and_then(|after| merged.iter().position(|part| part.id() == after));
                merged.insert(place.map_or(0, |place| place + 1), part.clone());
                ids.push(id);
            }
            // Changed here and taken out elsewhere
            Some(from) if !is_here.contains(&id) && !is_same(from, part) => return Err(Conflict),
            Some(_) if !is_here.contains(&id) => continue,
            _ => {}
        }
        after = Some(id);
    }
    Ok(merged)
}

impl Part for Resource {
    fn id(&self) -> u32 {
        self.id
    }

    fn merge(from: &Self, to: &Self, now: &Self, _ids: &mut Vec<u32>) -> Result<Self> {
        Ok(Self {
            id: now.id,
            parent: value(&from.parent, &to.parent, &now.parent)?,
            data: value(&from.data, &to.data, &now.data)?,
        })
    }
}

impl Part for Cut {
    fn id(&self) -> u32 {
        self.id
    }

    fn merge(from: &Self, to: &Self, now: &Self, ids: &mut Vec<u32>) -> Result<Self> {
        Ok(Self {
            id: now.id,
            name: value(&from.name, &to.name, &now.name)?,
            unk44: value(&from.unk44, &to.unk44, &now.unk44)?,
            duration: value(&from.duration, &to.duration, &now.duration)?,
            timelines: list(&from.timelines, &to.timelines, &now.timelines, ids)?,
        })
    }
}

impl Part for Timeline {
    fn id(&self) -> u32 {
        self.id
    }

    fn merge(from: &Self, to: &Self, now: &Self, ids: &mut Vec<u32>) -> Result<Self> {
        Ok(Self {
            id: now.id,
            parent: value(&from.parent, &to.parent, &now.parent)?,
            parameters: value(&from.parameters, &to.parameters, &now.parameters)?,
            events: list(&from.events, &to.events, &now.events, ids)?,
        })
    }
}

impl Part for Event {
    fn id(&self) -> u32 {
        self.id
    }

    fn merge(from: &Self, to: &Self, now: &Self, _ids: &mut Vec<u32>) -> Result<Self> {
        Ok(Self {
            id: now.id,
            resource: value(&from.resource, &to.resource, &now.resource)?,
            data: value(&from.data, &to.data, &now.data)?,
        })
    }
}

/// What no edit leaves behind on its own, but two that don't know of each other could.
struct Faults {
    /// Links to something that isn't there.
    lost_links: usize,
    /// Events with the number of another one.
    same_numbers: usize,
    same_names: usize,
}

impl Faults {
    fn of(content: &Content) -> Self {
        let resources: HashSet<_> = content.resources.iter().map(|resource| resource.id).collect();
        let is_lost = |link: Link, ids: &HashSet<u32>| link.id().is_some_and(|id| !ids.contains(&id));
        let mut lost_links = content.resources.iter().filter(|resource| is_lost(resource.parent, &resources)).count();
        let (mut numbers, mut names) = (HashSet::new(), HashSet::new());
        let (mut same_numbers, mut same_names) = (0, 0);
        for cut in &content.cuts {
            let timelines: HashSet<_> = cut.timelines.iter().map(|timeline| timeline.id).collect();
            lost_links += cut.timelines.iter().filter(|timeline| is_lost(timeline.parent, &timelines)).count();
            lost_links += cut.events().filter(|event| is_lost(event.resource, &resources)).count();
            same_numbers += cut.events().filter(|event| !numbers.insert(event.data.id)).count();
            same_names += usize::from(!names.insert(cut.name.to_ascii_lowercase()));
        }
        Self { lost_links, same_numbers, same_names }
    }

    fn is_worse_than(&self, other: &Self) -> bool {
        self.lost_links > other.lost_links
            || self.same_numbers > other.same_numbers
            || self.same_names > other.same_names
    }
}
