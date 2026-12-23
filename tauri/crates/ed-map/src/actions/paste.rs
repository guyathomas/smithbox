use std::collections::HashMap;

use sb_contract::{AppError, DocId, Part, Project, Result};
use sb_io::{Matrix4x4, Vector3};
use sb_maps::query_core::RandomSource;
use sb_settings::{Localization, Settings};

use super::add::Added;
use super::copier::{check_alone, links_among, Copier, Link, NamesOf};
use super::duplicate::DuplicateOptions;
use super::ids::IdOptions;
use super::loose::Loose;
use super::places::{home_for, placed_objects, Place};
use super::random::RandomTurn;
use super::step::{MapStep, Placement};
use super::texts;
use crate::entities::Places;
use crate::session::{EntityData, EntityKind, FileKind, MapSession, OpenMap};

/// Objects to [`paste`] later, whatever happens to the originals until then. The clipboard of the Map Editor is one of
/// these in the [`parts`](Project::parts), for all views.
#[derive(Debug, Clone, Default)]
pub struct CopiedObjects {
    objects: Vec<Copied>,
    links: Vec<Link>,
}

#[derive(Debug, Clone)]
struct Copied {
    kind: EntityKind,
    data: EntityData,
    /// The name of the map it is from, which can be opened again until then.
    map: String,
    parent_world: Matrix4x4,
}

/// Copies objects as they are now (`DuplicateToMapAction.OnCopy`).
pub fn copy_objects(session: &MapSession, objects: &[u32]) -> Result<CopiedObjects> {
    let objects = placed_objects(session, objects)?;
    let copy = |object: &u32| {
        let map = session.map_of(*object)?;
        check_alone(map, *object)?;
        let entity = map.entity(*object)?;
        // What has its place in params can't be copied
        let parent_world = Places::new(map, None).parent_world(*object)?;
        Ok(Copied { kind: entity.kind(), data: entity.data().clone(), map: map.name().to_owned(), parent_world })
    };
    Ok(CopiedObjects {
        objects: objects.iter().map(copy).collect::<Result<_>>()?,
        links: links_among(session, &objects)?,
    })
}

impl CopiedObjects {
    pub(super) const NOTHING: Self = Self { objects: Vec::new(), links: Vec::new() };

    pub fn len(&self) -> usize {
        self.objects.len()
    }

    pub fn is_empty(&self) -> bool {
        self.objects.is_empty()
    }

    /// The names of the maps that they are from, each once.
    pub fn maps(&self) -> Vec<&str> {
        let mut maps: Vec<&str> = Vec::new();
        for Copied { map, .. } in &self.objects {
            if !maps.contains(&map.as_str()) {
                maps.push(map);
            }
        }
        maps
    }

    /// One by its name, or else how many there are.
    pub fn describe(&self, project: &Project) -> String {
        describe(project, self.objects.iter())
    }
}

impl Part for CopiedObjects {}

fn describe<'a>(project: &Project, objects: impl Iterator<Item = &'a Copied>) -> String {
    let name = |object: &Copied| Loose::copy_of(&object.data).map(|data| data.name()).unwrap_or_default();
    let names: Vec<_> = objects.map(name).collect();
    texts::name_loose(project, &names.iter().map(String::as_str).collect::<Vec<_>>())
}

/// How copied objects are pasted.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PasteOptions {
    /// The node of the file for lights, instead of the first one of the map.
    pub node: Option<u32>,
    pub ids: IdOptions,
    pub turn: Option<RandomTurn>,
    /// The center of the copies comes to this point in the world.
    pub at: Option<Vector3>,
    /// Without a point, they go where the originals were in the world.
    pub keep_world: bool,
}

impl PasteOptions {
    /// What the user set in the Duplicate tool. `orb` is where he places things, if there is a viewport. The settings
    /// say whether it counts for a paste.
    pub fn from_settings(settings: &Settings, orb: Option<Vector3>) -> Self {
        let options = DuplicateOptions::from_settings(settings, None);
        Self {
            node: None,
            ids: options.ids,
            turn: options.turn,
            at: orb.filter(|_| settings.map_editor.MapEditor_Paste_At_Placement_Orb),
            keep_world: options.keep_world,
        }
    }
}

/// Puts copies of copied objects into a map (`DuplicateToMapAction.PasteInto`), as when they are
/// [duplicated](super::duplicate) into it, and selects them. Their ids are in the order in which the objects were
/// copied. `None` when none were.
pub fn paste(
    project: &Project,
    copied: &CopiedObjects,
    map: DocId,
    options: &PasteOptions,
    random: &mut dyn RandomSource,
) -> Result<Option<Added>> {
    let map = project.parts.get::<MapSession>()?.map(map)?;
    let words = project.shared.get::<Localization>();
    let name = words.format("MAP_Clipboard_History_Paste", &[&copied.describe(project), &map.name()]);
    let into = copied.objects.iter().enumerate().map(|(index, _)| (index, map)).collect();
    paste_into(project, copied, into, name, options, random)
}

/// What [`paste_back`] did.
pub struct PastedBack {
    /// One step for each view that has some of the maps.
    pub steps: Vec<Added>,
    /// How many objects aren't pasted, because their map isn't open.
    pub skipped: usize,
}

/// Puts copies back into the maps that the objects are from (`PasteIntoSourceMaps`). At the orb, those of each map are
/// placed by themselves.
pub fn paste_back(
    project: &Project,
    copied: &CopiedObjects,
    options: &PasteOptions,
    random: &mut dyn RandomSource,
) -> Result<PastedBack> {
    let session: &MapSession = project.parts.get()?;
    let mut views: Vec<(u32, Vec<(usize, &OpenMap)>)> = Vec::new();
    let mut skipped = 0;
    for name in copied.maps() {
        let from_it = copied.objects.iter().enumerate().filter(|(_, object)| object.map == name);
        let Some(map) = session.find(name) else {
            skipped += from_it.count();
            continue;
        };
        let into = from_it.map(|(index, _)| (index, map));
        match views.iter_mut().find(|(view, _)| *view == map.view()) {
            Some((_, others)) => others.extend(into),
            None => views.push((map.view(), into.collect())),
        }
    }
    let mut steps = Vec::with_capacity(views.len());
    for (_, into) in views {
        let objects = into.iter().filter_map(|(index, _)| copied.objects.get(*index));
        let words = project.shared.get::<Localization>();
        let name = words.format("MAP_Clipboard_History_Paste_Source", &[&describe(project, objects)]);
        steps.extend(paste_into(project, copied, into, name, options, random)?);
    }
    Ok(PastedBack { steps, skipped })
}

/// Pastes some of the objects, by index, each into a map of the same view.
fn paste_into(
    project: &Project,
    copied: &CopiedObjects,
    into: Vec<(usize, &OpenMap)>,
    name: String,
    options: &PasteOptions,
    random: &mut dyn RandomSource,
) -> Result<Option<Added>> {
    let Some(view) = into.first().map(|(_, map)| map.view()) else { return Ok(None) };
    let mut copier = Copier::new(project, NamesOf::Map);
    let (mut frames, mut indices) = (Vec::new(), HashMap::new());
    let mut by_map: Vec<(DocId, Vec<u32>)> = Vec::new();
    for (index, map) in into {
        let missing = || AppError::internal("A copied object is missing");
        let Copied { kind, data, parent_world, .. } = copied.objects.get(index).ok_or_else(missing)?;
        let first_light = || map.files().iter().find(|file| file.kind == FileKind::BTL)?.node;
        let node = options.node.or_else(first_light).filter(|_| *kind == EntityKind::Light);
        let parent = (home_for(project, map, *kind, node)?, Place::End);
        indices.insert(index, copier.count());
        let copy = copier.copy(map, *kind, data, None, parent)?;
        frames.push((copy, *parent_world));
        match by_map.last_mut() {
            Some((other, copies)) if *other == map.id() => copies.push(copy),
            _ => by_map.push((map.id(), vec![copy])),
        }
    }
    let link = |Link { referrer, path, target }: &Link| {
        Some(Link { referrer: *indices.get(referrer)?, path: path.clone(), target: *indices.get(target)? })
    };
    copier.link(&copied.links.iter().filter_map(link).collect::<Vec<_>>(), 0)?;
    copier.change_ids(&options.ids)?;
    if let Some(turn) = options.turn {
        copier.change_each(|_, _, copy| turn.apply(copy, random))?;
    }

    let copies = copier.ids();
    let Some(mut step) = MapStep::new(view, copier.finish(), name) else { return Ok(None) };
    match options.at {
        Some(point) => {
            for (_, objects) in by_map {
                step = step.placing(Placement::Around { objects, point });
            }
        }
        None if options.keep_world => step = step.placing(Placement::InWorld(frames)),
        None => {}
    }
    Ok(Some(Added { step: step.selecting(copies.clone(), Vec::new()).keeping_references([]), objects: copies }))
}
