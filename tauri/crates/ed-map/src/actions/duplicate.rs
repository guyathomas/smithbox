use std::borrow::Cow;
use std::collections::{HashMap, HashSet};

use sb_contract::{AppError, DocId, Project, Result};
use sb_fields::{FieldPath, Value};
use sb_settings::Localization;

use super::delete::by_map;
use super::loose::Loose;
use super::names::UsedNames;
use super::places::{check_own, home_for, placed_objects, Place, Placing};
use super::references::{references_among, Names};
use super::step::{Change, MapStep};
use super::texts;
use crate::session::{EntityData, EntityKind, MapSession, OpenMap};

/// Where copies go. By default each goes right after its original.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DuplicateOptions {
    /// The map that all copies go into. They follow the last object of their class there, at the end of the tree.
    pub map: Option<DocId>,
    /// The node of the file for copies of lights, instead of that of the original.
    pub node: Option<u32>,
    /// After the last object of their class also in the same map.
    pub at_end: bool,
}

/// A step that makes copies.
pub struct Copies {
    pub step: MapStep,
    /// Each original with its copy, in the order they were given.
    pub pairs: Vec<(u32, u32)>,
}

/// Duplicates objects (`EntDuplicateAction`). Every copy gets a name that nothing in its map has, and is selected then.
/// `None` when none of the objects can be duplicated.
///
/// Copies refer to each other where the originals did. The C# leaves them referring to the originals. A name that an
/// object has of itself stays, as `Toolbar_Duplicate_Increment_PartNames` is for those.
///
/// Entity IDs and the like are those of the originals. What changes them, or moves the copies, runs after the step in
/// the same [`group`](sb_edit::Edit::group), with the ids in `pairs`.
pub fn duplicate(project: &Project, objects: &[u32], options: &DuplicateOptions) -> Result<Option<Copies>> {
    let session: &MapSession = project.parts.get()?;
    let objects = placed_objects(session, objects)?;
    let Some(first) = objects.first() else { return Ok(None) };
    let mut copier = Copier::new(project);
    for object in &objects {
        let map = session.map_of(*object)?;
        let entity = map.entity(*object)?;
        check_alone(map, *object)?;
        let target = options.map.map_or(Ok(map), |target| session.map(target))?;
        let node = options.node.filter(|_| entity.kind() == EntityKind::Light);
        let parent = match (node, entity.parent()) {
            (None, Some(parent)) if options.map.is_none() => (parent, Place::After(*object)),
            _ => (home_for(project, target, entity.kind(), node)?, Place::End),
        };
        let place = (target.id() == map.id() && !options.at_end).then_some(Place::After(*object));
        copier.copy(target, entity.kind(), entity.data(), place, parent)?;
    }
    copier.link(&links_among(session, &objects)?)?;

    let name = match options.map {
        Some(map) => texts::about_map(project, "MAP_History_Duplicate_To_Map", &objects, session.map(map)?)?,
        None => texts::about(project, "MAP_History_Duplicate", &objects)?,
    };
    let copies = copier.ids();
    let step = MapStep::new(session.map_of(*first)?.view(), copier.finish(), name);
    let pairs = objects.iter().copied().zip(copies.iter().copied()).collect();
    Ok(step.map(|step| Copies { step: step.selecting(copies, objects).keeping_references([]), pairs }))
}

/// Objects to [`paste`] later, whatever happens to the originals until then.
#[derive(Debug, Clone)]
pub struct CopiedObjects {
    objects: Vec<(EntityKind, EntityData)>,
    links: Vec<Link>,
}

/// A reference between two objects of a list, by their indices.
#[derive(Debug, Clone)]
struct Link {
    referrer: usize,
    path: FieldPath,
    target: usize,
}

/// Copies objects as they are now (`DuplicateToMapAction.OnCopy`).
pub fn copy_objects(session: &MapSession, objects: &[u32]) -> Result<CopiedObjects> {
    let objects = placed_objects(session, objects)?;
    let copy = |object: &u32| {
        let map = session.map_of(*object)?;
        check_alone(map, *object)?;
        let entity = map.entity(*object)?;
        Ok((entity.kind(), entity.data().clone()))
    };
    Ok(CopiedObjects {
        objects: objects.iter().map(copy).collect::<Result<_>>()?,
        links: links_among(session, &objects)?,
    })
}

/// Puts copies of copied objects into a map (`DuplicateToMapAction.PasteInto`), as when they are
/// [duplicated](duplicate) into it. `node` is that of the file for lights. The step comes with the ids of the copies,
/// in the order in which they were copied.
pub fn paste(
    project: &Project,
    copied: &CopiedObjects,
    map: DocId,
    node: Option<u32>,
) -> Result<Option<(MapStep, Vec<u32>)>> {
    let map = project.parts.get::<MapSession>()?.map(map)?;
    let mut copier = Copier::new(project);
    let mut names = Vec::with_capacity(copied.objects.len());
    for (kind, data) in &copied.objects {
        let node = node.filter(|_| *kind == EntityKind::Light);
        let parent = (home_for(project, map, *kind, node)?, Place::End);
        names.push(Loose::copy_of(data)?.name());
        copier.copy(map, *kind, data, None, parent)?;
    }
    copier.link(&copied.links)?;

    let names: Vec<_> = names.iter().map(String::as_str).collect();
    let words = project.shared.get::<Localization>();
    let name = words.format("MAP_Clipboard_History_Paste", &[&texts::name_loose(project, &names), &map.name()]);
    let copies = copier.ids();
    let step = MapStep::new(map.view(), copier.finish(), name);
    Ok(step.map(|step| (step.selecting(copies.clone(), Vec::new()).keeping_references([]), copies)))
}

/// Refuses what can't be copied by itself.
fn check_alone(map: &OpenMap, object: u32) -> Result<()> {
    let entity = map.entity(object)?;
    check_own(entity)?;
    if entity.children().is_empty() {
        return Ok(());
    }
    Err(AppError::unsupported("Objects with others under them can't be duplicated yet"))
}

/// The references that objects have to each other, but not to themselves.
fn links_among(session: &MapSession, objects: &[u32]) -> Result<Vec<Link>> {
    let indices: HashMap<_, _> = objects.iter().enumerate().map(|(index, object)| (*object, index)).collect();
    let mut links = Vec::new();
    for (map, objects) in by_map(session, objects)? {
        for reference in references_among(map, &Names::of(map), &objects) {
            let (referrer, target) = (indices.get(&reference.referrer), indices.get(&reference.target));
            if let (Some(referrer), Some(target)) =
                (referrer, target.filter(|_| reference.target != reference.referrer))
            {
                links.push(Link { referrer: *referrer, path: reference.path, target: *target });
            }
        }
    }
    Ok(links)
}

/// Makes the copies of one step.
struct Copier<'a> {
    project: &'a Project,
    targets: Vec<Target<'a>>,
    copies: Vec<Copy>,
}

struct Copy {
    id: u32,
    kind: EntityKind,
    data: Loose,
    /// The index of its target.
    target: usize,
    place: Place,
    parent: (u32, Place),
}

/// A map that gets copies.
struct Target<'a> {
    map: &'a OpenMap,
    names: UsedNames,
    /// By the name of the class, also with the copies.
    last_of_class: HashMap<Cow<'static, str>, u32>,
}

impl<'a> Copier<'a> {
    fn new(project: &'a Project) -> Self {
        Self { project, targets: Vec::new(), copies: Vec::new() }
    }

    /// Without a place it goes after the last object of its class.
    fn copy(
        &mut self,
        map: &'a OpenMap,
        kind: EntityKind,
        data: &EntityData,
        place: Option<Place>,
        parent: (u32, Place),
    ) -> Result<()> {
        let at = match self.targets.iter().position(|target| target.map.id() == map.id()) {
            Some(at) => at,
            None => {
                self.targets.push(Target::new(map));
                self.targets.len() - 1
            }
        };
        let mut data = Loose::copy_of(data)?;
        let id = self.project.new_id();
        let class = data.get().object_type().name.clone();
        let place = match self.targets.get_mut(at) {
            Some(target) => {
                let name = target.names.for_copy(&data.name());
                data.set_name(name)?;
                target.place(id, class, place)
            }
            None => Place::End,
        };
        self.copies.push(Copy { id, kind, data, target: at, place, parent });
        Ok(())
    }

    /// Lets the copies refer to each other as their originals do.
    fn link(&mut self, links: &[Link]) -> Result<()> {
        for Link { referrer, path, target } in links {
            let name = self.copies.get(*target).map(|copy| copy.data.name()).filter(|name| !name.is_empty());
            if let (Some(name), Some(referrer)) = (name, self.copies.get_mut(*referrer)) {
                path.set(referrer.data.get_mut()?, Value::String(name))?;
            }
        }
        Ok(())
    }

    fn ids(&self) -> Vec<u32> {
        self.copies.iter().map(|copy| copy.id).collect()
    }

    /// One change for each map.
    fn finish(self) -> Vec<Change> {
        let mut placings: Vec<_> = self.targets.iter().map(|target| Placing::new(target.map)).collect();
        for Copy { id, kind, data, target, place, parent } in self.copies {
            if let Some(placing) = placings.get_mut(target) {
                placing.add(id, kind, data.into_data(), place, parent);
            }
        }
        let insert =
            |placing: Placing| Change::Insert { map: placing.map().id(), objects: placing.finish(&HashSet::new()) };
        placings.into_iter().map(insert).collect()
    }
}

impl<'a> Target<'a> {
    fn new(map: &'a OpenMap) -> Self {
        let class = |id: &u32| Some((map.fields(*id)?.object_type().name.clone(), *id));
        Self { map, names: UsedNames::of_map(map), last_of_class: map.objects().iter().filter_map(class).collect() }
    }

    fn place(&mut self, id: u32, class: Cow<'static, str>, place: Option<Place>) -> Place {
        let last = self.last_of_class.get(&class).copied();
        let place = place.unwrap_or(last.map_or(Place::End, Place::After));
        // Right after another one it is only the last if that was
        if matches!(place, Place::End) || matches!((place, last), (Place::After(other), Some(last)) if other == last) {
            self.last_of_class.insert(class, id);
        }
        place
    }
}
