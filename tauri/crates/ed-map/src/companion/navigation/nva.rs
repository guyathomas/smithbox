//! NVA stores geometry placements in the file object, while the tree shows an object per
//! navmesh and level connector. A model edit must replace both together. Reuse object IDs
//! by NameID (and occurrence) so that insertion or reordering keeps the right item selected.

use crate::session::{history, EntityData, EntityKind, MapSession, MapViews, OpenMap, Placed};
use sb_contract::{Action, AppError, ChangedIds, Changes, Description, DocId, Project, Result};
use sb_edit::Edit;
use sb_fields::Step;
use sb_nav::Nva;
use std::collections::{HashMap, HashSet, VecDeque};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Key {
    Mesh(i32),
    Connector(i32),
}

fn key(nva: &Nva, section: &str, index: usize) -> Option<Key> {
    match section {
        "Navmeshes" => Some(Key::Mesh(nva.navmeshes.as_ref()?.entries.get(index)?.name_id)),
        "LevelConnectors" => Some(Key::Connector(nva.level_connectors.as_ref()?.entries.get(index)?.navmesh_id)),
        _ => None,
    }
}

fn child(map: &OpenMap, root: u32, object: u32) -> Option<Key> {
    let e = map.entity(object).ok()?;
    if !e.children().is_empty() {
        return None;
    }
    let EntityData::Inside { of, path } = e.data() else { return None };
    let [Step::Field(list), .., Step::Index(index)] = path.steps() else { return None };
    if *of != root {
        return None;
    }
    key(map.entity(root).ok()?.data().downcast_ref::<Nva>()?, list, *index)
}

fn entries(file: &Nva) -> impl Iterator<Item = (&'static str, usize)> {
    let meshes = file.navmeshes.as_ref().map_or(0, |s| s.entries.len());
    let connectors = file.level_connectors.as_ref().map_or(0, |s| s.entries.len());
    (0..meshes).map(|i| ("Navmeshes", i)).chain((0..connectors).map(|i| ("LevelConnectors", i)))
}

pub(super) fn replace(
    project: &mut Project,
    map: DocId,
    root: u32,
    file: Nva,
    description: Description,
) -> Result<Changes> {
    let open = project.parts.get::<MapSession>()?.map(map)?;
    let node = open.entity(root)?;
    let mut ids = HashMap::<Key, VecDeque<u32>>::new();
    for &id in node.children() {
        let key = child(open, root, id).ok_or_else(|| AppError::conflict("NVA entries changed during the edit"))?;
        ids.entry(key).or_default().push_back(id);
    }
    let start = open.index_of(root)? + 1;
    let mut children = Vec::new();
    for (index, (section, position)) in entries(&file).enumerate() {
        let key = key(&file, section, position).ok_or_else(|| AppError::internal("Missing NVA entry"))?;
        let id = ids.get_mut(&key).and_then(VecDeque::pop_front).unwrap_or_else(|| project.new_id());
        let path = format!("{section}.Items[{position}]").parse()?;
        let data = EntityData::Inside { of: root, path };
        children.push(Placed {
            id,
            kind: EntityKind::Navmesh,
            data,
            parent: root,
            index: start + index,
            child_index: index,
        });
    }
    let action = Replace { map, root, next: EntityData::object(file), children, description };
    project.execute(history(open.view()), Box::new(action))
}

struct Replace {
    map: DocId,
    root: u32,
    next: EntityData,
    children: Vec<Placed>,
    description: Description,
}

impl Replace {
    fn swap(&mut self, project: &mut Project) -> Result<Changes> {
        let mut edit = project.parts.get_mut::<MapSession>()?.edit(self.map)?;
        let open = edit.map();
        let doc = open.doc_of(self.root)?;
        let children = open.entity(self.root)?.children().to_vec();
        if children.iter().any(|id| child(open, self.root, *id).is_none()) {
            return Err(AppError::conflict("The NVA hierarchy has changed"));
        }
        let removed = edit.remove(&children)?;
        let original = match edit.replace(self.root, self.next.clone()) {
            Ok(value) => value,
            Err(error) => {
                edit.insert(removed)?;
                return Err(error);
            }
        };
        if let Err(error) = edit.insert(self.children.clone()) {
            edit.replace(self.root, original)?;
            edit.insert(removed)?;
            return Err(error);
        }
        let kept: HashSet<_> = self.children.iter().map(|p| p.id).collect();
        let gone: Vec<_> = children.into_iter().filter(|id| !kept.contains(id)).collect();
        if !gone.is_empty() {
            MapViews::deselect(project, &gone);
        }
        self.next = original;
        self.children = removed;
        Ok(Changes { docs: vec![doc], ids: ChangedIds::All, reveal: None })
    }
}

impl Action for Replace {
    fn apply(&mut self, project: &mut Project, _redo: bool) -> Result<Changes> {
        self.swap(project)
    }
    fn undo(&mut self, project: &mut Project) -> Result<Changes> {
        self.swap(project)
    }
    fn describe(&self) -> Description {
        self.description.clone()
    }
}
