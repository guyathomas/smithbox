use std::collections::{HashMap, HashSet};

use sb_contract::{AppError, Project, Result};

use super::rows::params_of;
use super::texts::text;
use crate::generators::LoadedGenerators;
use crate::session::{Entity, EntityData, EntityKind, FileKind, MapSession, OpenMap, Placed};

/// The objects that an action can take, each once: those with a place in a map, not nodes and models
/// (`GetPlacedEntities`). An error when none is there any more.
pub(super) fn placed_objects(session: &MapSession, objects: &[u32]) -> Result<Vec<u32>> {
    let mut seen = HashSet::new();
    let there: Vec<_> = objects.iter().filter_map(|id| Some((*id, session.entity(*id).ok()?))).collect();
    if there.is_empty() && !objects.is_empty() {
        return Err(AppError::not_found("The objects aren't in a map any more"));
    }
    let is_placed = |entity: &Entity| {
        entity.file().is_none()
            && !matches!(entity.kind(), EntityKind::Models | EntityKind::MapRoot | EntityKind::Editor)
    };
    let placed = there.into_iter().filter(|(id, entity)| is_placed(entity) && seen.insert(*id));
    Ok(placed.map(|(id, _)| id).collect())
}

/// Refuses objects that are only a view of something that has to change with them: the meshes of a nav mesh are in what
/// its file holds.
pub(super) fn check_own(entity: &Entity) -> Result<()> {
    match entity.data() {
        EntityData::Entry(_) | EntityData::Object(_) | EntityData::Rows { .. } => Ok(()),
        _ => Err(AppError::unsupported(format!("This can't be done with objects of the kind {:?} yet", entity.kind()))),
    }
}

/// Where an object goes in a map that it wasn't in (`MapPlacement.GetDefaultParent`): what is in the MSB under the
/// root, what is placed in Dark Souls II under the map offset, anything else under the node of a file of its kind, which is `node` or the only one.
pub(super) fn home_for(project: &Project, map: &OpenMap, kind: EntityKind, node: Option<u32>) -> Result<u32> {
    if !params_of(kind).is_empty() {
        LoadedGenerators::check(project, map)?;
        let is_placed = matches!(kind, EntityKind::DS2Generator | EntityKind::DS2EventLocation);
        return Ok(if is_placed { map.offset() } else { map.root() });
    }
    if kind.is_msb() {
        return Ok(map.root());
    }
    let mut nodes = map.files().iter().filter(|file| Some(file.kind) == file_of(kind)).filter_map(|file| file.node);
    let found = match node {
        Some(node) => nodes.find(|other| *other == node),
        // Lights are often in several files
        None if kind == EntityKind::Light => None,
        None => nodes.next(),
    };
    // C# puts it under the map offset then, where it isn't saved
    found.ok_or_else(|| match kind {
        EntityKind::Light => AppError::refused(text(project, "MAP_Move_No_Target_BTL")),
        _ => AppError::refused(format!("The map {} has no file for objects of the kind {kind:?}", map.name())),
    })
}

/// The file that objects are in, unless they are in the MSB or inside other objects.
fn file_of(kind: EntityKind) -> Option<FileKind> {
    Some(match kind {
        EntityKind::Light => FileKind::BTL,
        EntityKind::LightAtlas => FileKind::BTAB,
        EntityKind::LightProbeVolume => FileKind::BTPB,
        EntityKind::AutoInvadePoint => FileKind::AIP,
        EntityKind::MultiPlayerWall => FileKind::MPW,
        EntityKind::FogVolume => FileKind::FVB,
        EntityKind::MapLimitArea => FileKind::MSLD,
        EntityKind::AssetConfiguration => FileKind::ACB,
        _ => return None,
    })
}

/// Works out where objects are after they were put into a map one after the other.
pub(super) struct Placing<'a> {
    map: &'a OpenMap,
    objects: ListPlaces,
    children: HashMap<u32, ListPlaces>,
    new: Vec<Placed>,
}

/// Where something goes in a list.
#[derive(Debug, Clone, Copy)]
pub(super) enum Place {
    /// Right after another one, before what was put there earlier.
    After(u32),
    End,
}

#[derive(Default)]
struct ListPlaces {
    after: HashMap<u32, Vec<u32>>,
    end: Vec<u32>,
}

impl<'a> Placing<'a> {
    pub fn new(map: &'a OpenMap) -> Self {
        Self { map, objects: ListPlaces::default(), children: HashMap::new(), new: Vec::new() }
    }

    pub fn map(&self) -> &'a OpenMap {
        self.map
    }

    /// Puts an object into the list of the map, and among the children of its parent.
    pub fn add(&mut self, id: u32, kind: EntityKind, data: EntityData, place: Place, parent: (u32, Place)) {
        let (parent, child_place) = parent;
        self.objects.add(id, place);
        self.children.entry(parent).or_default().add(id, child_place);
        self.new.push(Placed { id, index: 0, parent, child_index: 0, kind, data });
    }

    /// The objects with their indices, once those that are removed before are gone.
    pub fn finish(self, removed: &HashSet<u32>) -> Vec<Placed> {
        let indices = self.objects.indices(self.map.objects(), removed);
        let mut child_indices = HashMap::new();
        for (parent, places) in &self.children {
            let children = self.map.entity(*parent).map_or(&[][..], Entity::children);
            child_indices.extend(places.indices(children, removed));
        }
        let index_in = |indices: &HashMap<u32, usize>, id: u32| indices.get(&id).copied().unwrap_or_default();
        let mut placed = self.new;
        for object in &mut placed {
            object.index = index_in(&indices, object.id);
            object.child_index = index_in(&child_indices, object.id);
        }
        placed
    }
}

impl ListPlaces {
    fn add(&mut self, id: u32, place: Place) {
        match place {
            Place::After(other) => self.after.entry(other).or_default().push(id),
            Place::End => self.end.push(id),
        }
    }

    /// The indices of all that was added.
    fn indices(&self, list: &[u32], removed: &HashSet<u32>) -> HashMap<u32, usize> {
        let mut indices = HashMap::new();
        let mut index = 0;
        let old = list.iter().filter(|id| !removed.contains(id)).map(|id| (*id, false));
        let mut waiting = Vec::new();
        for first in old.chain(self.end.iter().map(|id| (*id, true))) {
            waiting.push(first);
            while let Some((id, is_new)) = waiting.pop() {
                if is_new {
                    indices.insert(id, index);
                }
                index += 1;
                waiting.extend(self.after.get(&id).into_iter().flatten().map(|id| (*id, true)));
            }
        }
        indices
    }
}
