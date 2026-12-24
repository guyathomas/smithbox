use std::borrow::Cow;
use std::collections::{HashMap, HashSet};

use sb_contract::{AppError, Project, Result};
use sb_fields::{FieldPath, Value};
use sb_maps::meta::MapGroupEntry;
use uuid::Uuid;

use super::delete::by_map;
use super::ids::{IdOptions, UsedIds};
use super::lists::ListChange;
use super::loose::Loose;
use super::names::UsedNames;
use super::places::{check_own, Place, Placing};
use super::rows::{free_id, rows_of, used_ids, Insertions};
use super::step::Change;
use crate::entities::references_from;
use crate::session::{EntityKind, MapSession, OpenMap};

/// A reference between two objects of a list, by their indices.
#[derive(Debug, Clone)]
pub(super) struct Link {
    pub referrer: usize,
    pub path: FieldPath,
    pub target: usize,
}

/// The references that objects have to each other, but not to themselves.
pub(super) fn links_among(session: &MapSession, objects: &[u32]) -> Result<Vec<Link>> {
    let indices: HashMap<_, _> = objects.iter().enumerate().map(|(index, object)| (*object, index)).collect();
    let mut links = Vec::new();
    for (map, objects) in by_map(session, objects)? {
        for found in references_from(map, &objects) {
            if let (Some(referrer), Some(target)) = (indices.get(&found.object), indices.get(&found.target)) {
                links.push(Link { referrer: *referrer, path: found.path, target: *target });
            }
        }
    }
    Ok(links)
}

/// Refuses what can't be copied by itself.
pub(super) fn check_alone(map: &OpenMap, object: u32) -> Result<()> {
    let entity = map.entity(object)?;
    check_own(entity)?;
    if entity.children().is_empty() {
        return Ok(());
    }
    Err(AppError::unsupported("Objects with others under them can't be duplicated yet"))
}

/// Which objects a copy must not share its name with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum NamesOf {
    /// All of its map.
    Map,
    /// Those of its kind.
    List,
}

/// Makes the copies of one step.
pub(super) struct Copier<'a> {
    project: &'a Project,
    names_of: NamesOf,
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
    /// By kind, or all of them as those of the root.
    names: HashMap<EntityKind, UsedNames>,
    /// By the name of the class, also with the copies.
    last_of_class: HashMap<Cow<'static, str>, u32>,
    /// The IDs of the rows in params, by the kind of their objects.
    row_ids: HashMap<EntityKind, HashSet<i32>>,
}

impl<'a> Copier<'a> {
    pub fn new(project: &'a Project, names_of: NamesOf) -> Self {
        Self { project, names_of, targets: Vec::new(), copies: Vec::new() }
    }

    /// Adds a copy and gives its id. Without a place it goes after the last object of its class.
    pub fn copy(
        &mut self,
        map: &'a OpenMap,
        kind: EntityKind,
        mut data: Loose,
        place: Option<Place>,
        parent: (u32, Place),
    ) -> Result<u32> {
        let at = match self.targets.iter().position(|target| target.map.id() == map.id()) {
            Some(at) => at,
            None => {
                self.targets.push(Target::new(map));
                self.targets.len() - 1
            }
        };
        let id = self.project.new_id();
        let class = data.get().object_type().name.clone();
        let place = match self.targets.get_mut(at) {
            Some(target) => {
                if let Loose::Rows(rows) = &mut data {
                    let used = target.row_ids.entry(kind).or_insert_with(|| used_ids(self.project, map, kind));
                    rows.renumber(free_id(used, rows.id()))?;
                } else {
                    let name = target.names(self.names_of, kind).for_copy(&data.name());
                    data.set_name(name)?;
                }
                target.place(id, class, place)
            }
            None => Place::End,
        };
        self.copies.push(Copy { id, kind, data, target: at, place, parent });
        Ok(id)
    }

    pub fn count(&self) -> usize {
        self.copies.len()
    }

    /// Lets the copies from `first` on refer to each other as their originals do.
    pub fn link(&mut self, links: &[Link], first: usize) -> Result<()> {
        for Link { referrer, path, target } in links {
            let name = self.copies.get(first + *target).map(|copy| copy.data.name()).filter(|name| !name.is_empty());
            if let (Some(name), Some(referrer)) = (name, self.copies.get_mut(first + *referrer)) {
                path.set(referrer.data.get_mut()?, Value::String(name))?;
            }
        }
        Ok(())
    }

    /// Changes the copies in their order, but not their names.
    pub fn change_each(&mut self, mut change: impl FnMut(usize, EntityKind, &mut Loose) -> Result<()>) -> Result<()> {
        self.copies.iter_mut().enumerate().try_for_each(|(index, copy)| change(index, copy.kind, &mut copy.data))
    }

    /// Gives the copies numbers of their own, once they have their names and refer to each other.
    pub fn change_ids(&mut self, options: &IdOptions) -> Result<()> {
        if *options == IdOptions::default() {
            return Ok(());
        }
        let mut used: Vec<_> = self.targets.iter().map(|target| UsedIds::of(target.map)).collect();
        for copy in &mut self.copies {
            if let Some(used) = used.get_mut(copy.target) {
                options.apply(&mut copy.data, used)?;
            }
        }
        Ok(())
    }

    pub fn ids(&self) -> Vec<u32> {
        self.copies.iter().map(|copy| copy.id).collect()
    }

    /// A new selection group for each map that gets copies with names.
    pub fn groups(&self) -> Vec<Change> {
        let group = |(at, target): (usize, &Target)| {
            let own = self.copies.iter().filter(|copy| copy.target == at).map(|copy| copy.data.name());
            let objects: Vec<_> = own.filter(|name| !name.is_empty()).collect();
            let guid = Uuid::new_v4().hyphenated().to_string();
            let group = MapGroupEntry { guid, name: "Untitled".to_owned(), objects, ..MapGroupEntry::default() };
            let map = target.map.name().to_owned();
            (!group.objects.is_empty()).then_some(Change::List { map, change: ListChange::AddGroup(group) })
        };
        self.targets.iter().enumerate().filter_map(group).collect()
    }

    /// The rows for the params, and one change for each map.
    pub fn finish(self) -> Result<Vec<Change>> {
        let mut placings: Vec<_> = self.targets.iter().map(|target| Placing::new(target.map)).collect();
        let (mut rows, mut placed) = (Insertions::default(), HashMap::new());
        for Copy { id, kind, data, target, place, parent } in self.copies {
            let Some(placing) = placings.get_mut(target) else { continue };
            let data = match data {
                Loose::Rows(copy) => {
                    let (data, new) = copy.into_rows(self.project, placing.map().name())?;
                    let before = match place {
                        Place::After(other) => match placed.get(&other) {
                            Some(data) => Some(data),
                            None => placing.map().entity(other).ok().map(|entity| entity.data()),
                        },
                        Place::End => None,
                    };
                    let before: Vec<_> = before.into_iter().flat_map(rows_of).collect();
                    for row in new {
                        let place = rows.after(self.project, row.doc, &before);
                        rows.add(row, place);
                    }
                    placed.insert(id, data.clone());
                    data
                }
                data => data.into_data()?,
            };
            placing.add(id, kind, data, place, parent);
        }
        let insert =
            |placing: Placing| Change::Insert { map: placing.map().id(), objects: placing.finish(&HashSet::new()) };
        Ok(rows.finish().chain(placings.into_iter().map(insert)).collect())
    }
}

impl<'a> Target<'a> {
    fn new(map: &'a OpenMap) -> Self {
        let class = |id: &u32| match map.fields(*id) {
            Some(fields) => Some((fields.object_type().name.clone(), *id)),
            // The rows of params
            None => Some((format!("{:?}", map.entity(*id).ok()?.kind()).into(), *id)),
        };
        let last_of_class = map.objects().iter().filter_map(class).collect();
        Self { map, names: HashMap::new(), last_of_class, row_ids: HashMap::new() }
    }

    fn names(&mut self, of: NamesOf, kind: EntityKind) -> &mut UsedNames {
        let (map, key) = (self.map, if of == NamesOf::Map { EntityKind::MapRoot } else { kind });
        self.names.entry(key).or_insert_with(|| match of {
            NamesOf::Map => UsedNames::of_map(map),
            NamesOf::List => UsedNames::of_kind(map, kind, &HashSet::new()),
        })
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
