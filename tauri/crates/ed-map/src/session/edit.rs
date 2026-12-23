use std::collections::{HashMap, HashSet};

use sb_contract::{AppError, DocId, Result};
use sb_fields::{FieldPath, Object, Value};

use super::entity::{Entity, EntityData};
use super::open_map::{no_fields, OpenMap, Placed};
use super::{nested, EntityKind};

/// The value that a field of an object gets.
#[derive(Debug, Clone, PartialEq)]
pub struct NewValue {
    pub object: u32,
    pub path: FieldPath,
    pub value: Value,
}

/// Changes a map. For actions only: nothing here can be undone by itself, and an action has to name what it touched in its
/// `Changes` ([`OpenMap::changes_of`]). A call that fails has changed nothing.
pub struct MapEdit<'a> {
    pub(super) map: &'a mut OpenMap,
    pub(super) homes: &'a mut HashMap<u32, DocId>,
}

impl MapEdit<'_> {
    pub fn map(&self) -> &OpenMap {
        self.map
    }

    /// Runs a change of fields on the object that has them, with the path from there.
    fn fields<R>(
        &mut self,
        id: u32,
        path: &FieldPath,
        change: impl FnOnce(&mut dyn Object, &FieldPath) -> sb_fields::Result<R>,
    ) -> Result<R> {
        let (owner, path) = match &self.map.entity(id)?.data {
            EntityData::Inside { of, path: inside } => (*of, nested::join(inside, path)),
            _ => (id, path.clone()),
        };
        let owner = self.map.entities.get_mut(&owner).and_then(|entity| entity.data.own_mut());
        let result = change(owner.ok_or_else(no_fields)?, &path)?;
        self.map.changes += 1;
        Ok(result)
    }

    /// Sets a field, converted to its type, and gives the old value.
    pub fn set(&mut self, id: u32, path: &FieldPath, value: Value) -> Result<Value> {
        self.fields(id, path, |object, path| path.set(object, value))
    }

    /// Adds an item to a list, a new one without a value.
    pub fn insert_item(&mut self, id: u32, path: &FieldPath, index: usize, value: Option<Value>) -> Result<()> {
        self.fields(id, path, |object, path| path.insert(object, index, value))
    }

    pub fn remove_item(&mut self, id: u32, path: &FieldPath, index: usize) -> Result<Value> {
        self.fields(id, path, |object, path| path.remove(object, index))
    }

    /// Puts something else in the place of what an object holds, such as a dummy enemy for an enemy, and gives what it was.
    /// An entry has to be one of this game and of the same list.
    pub fn replace(&mut self, id: u32, data: EntityData) -> Result<EntityData> {
        let entity = self.map.entity(id)?;
        self.check(entity.kind, &data)?;
        let old = self.map.entities.get_mut(&id).map(|entity| std::mem::replace(&mut entity.data, data));
        self.map.changes += 1;
        old.ok_or_else(|| AppError::internal("An object left the map while it was changed"))
    }

    fn check(&self, kind: EntityKind, data: &EntityData) -> Result<()> {
        let fits = match data {
            EntityData::Entry(entry) => {
                self.map.rest.accepts(entry.as_ref()) && entity_kind(entry.param()) == Some(kind)
            }
            EntityData::Inside { of, path } => {
                self.map.entities.get(of).and_then(|e| e.data.own()).and_then(|o| nested::find(o, path)).is_some()
            }
            EntityData::Object(_) | EntityData::Rows { .. } => true,
            EntityData::File(_) => false,
        };
        if fits {
            return Ok(());
        }
        Err(AppError::invalid("This object can't be in this map"))
    }

    /// Puts objects in, each with the index it has **afterwards**. This is what [`remove`](Self::remove) gives, so it
    /// undoes that. The ids are new ones of the project, or those that the objects had, also in another map.
    pub fn insert(&mut self, objects: Vec<Placed>) -> Result<()> {
        if objects.is_empty() {
            return Ok(());
        }
        let ids: HashSet<u32> = objects.iter().map(|object| object.id).collect();
        if ids.len() != objects.len() || ids.iter().any(|id| self.homes.contains_key(id)) {
            return Err(AppError::internal("An object that is added has the id of another"));
        }
        let mut children: HashMap<u32, Vec<(usize, u32)>> = HashMap::new();
        for object in &objects {
            if !ids.contains(&object.parent) {
                self.map.entity(object.parent)?;
            }
            // What is inside another object can come back together with it
            match &object.data {
                EntityData::Inside { of, .. } if ids.contains(of) => {}
                data => self.check(object.kind, data)?,
            }
            children.entry(object.parent).or_default().push((object.child_index, object.id));
        }
        let mut order: Vec<_> = objects.iter().map(|object| (object.index, object.id)).collect();
        let order = merged(&self.map.objects, &mut order)?;
        let mut lists = Vec::with_capacity(children.len());
        for (parent, mut added) in children {
            let old = self.map.entities.get(&parent).map_or(&[][..], |parent| parent.children.as_slice());
            lists.push((parent, merged(old, &mut added)?));
        }
        if has_cycle(&objects) {
            return Err(AppError::internal("Objects that are added are under each other"));
        }

        // Everything that could fail was checked
        for Placed { id, parent, kind, data, .. } in objects {
            self.homes.insert(id, self.map.id);
            let entity = Entity { kind, data, parent: Some(parent), children: Vec::new(), file: None };
            self.map.entities.insert(id, entity);
        }
        for (parent, children) in lists {
            if let Some(parent) = self.map.entities.get_mut(&parent) {
                parent.children = children;
            }
        }
        self.map.objects = order;
        self.map.changes += 1;
        Ok(())
    }

    /// Takes objects out, with everything under them, and gives them with the places they had, for
    /// [`insert`](Self::insert). Their ids stay theirs.
    pub fn remove(&mut self, ids: &[u32]) -> Result<Vec<Placed>> {
        let mut removed = HashSet::new();
        let mut waiting = ids.to_vec();
        while let Some(id) = waiting.pop() {
            let entity = self.map.entity(id)?;
            if entity.parent.is_none() || entity.file.is_some() || id == self.map.offset {
                return Err(AppError::invalid("This object can't be removed"));
            }
            if removed.insert(id) {
                waiting.extend(&entity.children);
            }
        }
        let is_missing = |of: &u32| removed.contains(of);
        let is_inside = |entity: &Entity| matches!(&entity.data, EntityData::Inside { of, .. } if is_missing(of));
        if self.map.entities.iter().any(|(id, entity)| !removed.contains(id) && is_inside(entity)) {
            return Err(AppError::internal("Something else shows a part of an object that is removed"));
        }

        let mut parents: HashSet<u32> = HashSet::new();
        for id in &removed {
            parents.extend(self.map.entity(*id)?.parent);
        }
        let mut child_indices = HashMap::with_capacity(removed.len());
        for parent in &parents {
            for (index, child) in self.map.entity(*parent)?.children.iter().enumerate() {
                child_indices.insert(*child, index);
            }
        }
        let mut objects = Vec::with_capacity(removed.len());
        for (index, id) in self.map.objects.iter().enumerate() {
            if !removed.contains(id) {
                continue;
            }
            self.homes.remove(id);
            if let Some(Entity { kind, data, parent: Some(parent), .. }) = self.map.entities.remove(id) {
                let child_index = child_indices.get(id).copied().unwrap_or_default();
                objects.push(Placed { id: *id, index, parent, child_index, kind, data });
            }
        }
        self.map.objects.retain(|id| !removed.contains(id));
        for parent in &parents {
            if let Some(parent) = self.map.entities.get_mut(parent) {
                parent.children.retain(|id| !removed.contains(id));
            }
        }
        self.map.changes += 1;
        Ok(objects)
    }

    /// Puts all objects in this order, which has to have each of them once, and gives the old one.
    pub fn reorder(&mut self, order: Vec<u32>) -> Result<Vec<u32>> {
        let ids: HashSet<_> = order.iter().collect();
        if order.len() != self.map.objects.len()
            || ids.len() != order.len()
            || !self.map.objects.iter().all(|id| ids.contains(id))
        {
            return Err(AppError::internal("An order of objects leaves some out"));
        }
        self.map.changes += 1;
        Ok(std::mem::replace(&mut self.map.objects, order))
    }

    /// Puts an object under another one, at this index among its children afterwards. Gives where it was.
    pub fn set_parent(&mut self, id: u32, parent: u32, index: usize) -> Result<(u32, usize)> {
        let old_index = self.map.child_index(id)?;
        let Some(old) = self.map.entity(id)?.parent else {
            return Err(AppError::invalid("This object can't be moved"));
        };
        let mut above = Some(parent);
        while let Some(next) = above {
            if next == id {
                return Err(AppError::invalid("An object can't be under itself"));
            }
            above = self.map.entity(next)?.parent;
        }
        let count = self.map.entity(parent)?.children.len() - usize::from(old == parent);
        if index > count {
            return Err(AppError::internal("An object was moved to a place that doesn't fit"));
        }
        if let Some(old) = self.map.entities.get_mut(&old) {
            old.children.remove(old_index);
        }
        if let Some(parent) = self.map.entities.get_mut(&parent) {
            parent.children.insert(index, id);
        }
        if let Some(entity) = self.map.entities.get_mut(&id) {
            entity.parent = Some(parent);
        }
        self.map.changes += 1;
        Ok((old, old_index))
    }
}

/// What kind of object an entry of a list is.
pub(super) fn entity_kind(param: sb_msb::ParamId) -> Option<EntityKind> {
    use sb_msb::ParamId;
    Some(match param {
        ParamId::Models => EntityKind::Models,
        ParamId::Parts => EntityKind::Part,
        ParamId::Regions => EntityKind::Region,
        ParamId::Events => EntityKind::Event,
        ParamId::PartsPoses => EntityKind::PartPose,
        _ => return None,
    })
}

/// A list with others put in, each at the index it has afterwards.
fn merged(old: &[u32], added: &mut [(usize, u32)]) -> Result<Vec<u32>> {
    added.sort_unstable();
    let len = old.len() + added.len();
    if added.windows(2).any(|pair| pair[0].0 == pair[1].0) || added.last().is_some_and(|(index, _)| *index >= len) {
        return Err(AppError::internal("Objects were added at places that don't fit"));
    }
    let mut result = Vec::with_capacity(len);
    let mut kept = old.iter().copied();
    for (index, id) in added {
        result.extend(kept.by_ref().take(*index - result.len()));
        result.push(*id);
    }
    result.extend(kept);
    Ok(result)
}

/// Whether following the parents of the added objects comes back to one of them.
fn has_cycle(objects: &[Placed]) -> bool {
    let parents: HashMap<u32, u32> = objects.iter().map(|object| (object.id, object.parent)).collect();
    parents.keys().any(|id| {
        let mut above = parents.get(id);
        for _ in 0..parents.len() {
            match above {
                Some(next) => above = parents.get(next),
                None => return false,
            }
        }
        above.is_some()
    })
}
