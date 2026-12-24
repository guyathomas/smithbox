use std::collections::{BTreeMap, HashMap, HashSet};

use sb_contract::{DocId, Project, Result};
use sb_fields::{FieldPath, Step, Value};
use sb_settings::Settings;

use super::delete::by_map;
use super::loose::Loose;
use super::names::model_of;
use super::step::Change;
use crate::entities::Role;
use crate::session::{EntityData, EntityKind, FileKind, MapSession, OpenMap, Placed};

/// The nodes of the light atlas files of a map, one for each bake of its light. Only the games from Dark Souls II to
/// Dark Souls III have some.
pub fn atlas_files(map: &OpenMap) -> impl Iterator<Item = u32> + '_ {
    map.files().iter().filter(|file| file.kind == FileKind::BTAB).filter_map(|file| file.node)
}

/// The entries in the light atlas files of a map that are for parts with this name (`GetEntries`). A part has one for
/// each of its materials with a light map.
pub fn atlas_entries(map: &OpenMap, part_name: &str) -> Vec<u32> {
    all_entries(map).filter(|id| part_of(map, *id) == part_name).collect()
}

fn all_entries(map: &OpenMap) -> impl Iterator<Item = u32> + '_ {
    atlas_files(map).filter_map(|node| map.entity(node).ok()).flat_map(|node| node.children().iter().copied())
}

/// The name of the part that an entry is for.
pub fn part_of(map: &OpenMap, entry: u32) -> String {
    match map.value(entry, PART_NAME) {
        Ok(Value::String(name)) => name,
        _ => String::new(),
    }
}

const PART_NAME: &str = "PartName";

fn part_name_path() -> FieldPath {
    vec![Step::Field(PART_NAME.to_owned())].into()
}

/// The model of a part by its name, which is that without the number at the end. `None` for a name without one.
pub(super) fn model_in_name(name: &str) -> Option<&str> {
    let start = name.trim_end_matches(is_digit);
    start.strip_suffix('_').filter(|_| start.len() < name.len())
}

/// Those that `\d` of the C# has and the names in the files can have.
fn is_digit(c: char) -> bool {
    c.is_ascii_digit() || ('０'..='９').contains(&c)
}

/// Whether light atlases have entries for such a part: a map piece, or an object.
pub(super) fn can_have_entries(map: &OpenMap, part: u32) -> bool {
    map.entity(part).is_ok_and(|entity| matches!(entity.role(), Some(Role::MapPiece | Role::Asset)))
}

/// The parts that a step changes, with their entries in the light atlases (`LightAtlasEdit`). The entries only know
/// them by name, so they have to follow when a part gets another name or model, comes or goes. The settings say which
/// do.
///
/// The entries are looked up before the step and kept by id. An entry that already has the new name of a part, but
/// belongs to none, isn't taken for one of that part, not even when the step is undone.
pub(super) struct AtlasParts(Vec<(u32, Option<Before>)>);

/// What a part was. New parts have nothing.
struct Before {
    map: DocId,
    name: String,
    model: Option<String>,
    entries: Vec<u32>,
}

impl AtlasParts {
    /// `None` when no map has light atlases.
    pub fn of(session: &MapSession, changes: &[Change]) -> Option<Self> {
        if session.maps().iter().all(|map| atlas_files(map).next().is_none()) {
            return None;
        }
        let (parts, own) = touched_by(session, changes);
        let mut entries: HashMap<DocId, HashMap<String, Vec<u32>>> = HashMap::new();
        let mut before = |part: u32| {
            let map = session.map_of(part).ok()?;
            let by_name = entries.entry(map.id()).or_insert_with(|| {
                let mut by_name: HashMap<_, Vec<_>> = HashMap::new();
                // What the step does to entries itself stays as it is
                for entry in all_entries(map).filter(|entry| !own.contains(entry)) {
                    by_name.entry(part_of(map, entry)).or_default().push(entry);
                }
                by_name
            });
            let name = map.name_of(part).into_owned();
            let entries = by_name.get(&name).cloned().unwrap_or_default();
            Some(Before { map: map.id(), name, model: model_of(map, part), entries })
        };
        Some(Self(parts.into_iter().map(|part| (part, before(part))).collect()))
    }

    /// What the entries need after the step was done.
    pub fn changes(self, project: &Project) -> Result<Vec<Change>> {
        let session: &MapSession = project.parts.get()?;
        let settings = project.shared.get::<Settings>();
        let rules = &settings.map_editor;
        let (mut changes, mut removed, mut added) = (Vec::new(), Vec::new(), Vec::new());
        let mut names = BTreeMap::new();
        for (part, before) in self.0 {
            let map = session.map_of(part).ok();
            let mut model = map.and_then(|map| Some(model_in_name(&map.name_of(part))?.to_owned()));
            if let Some(before) = before {
                let home = map.filter(|map| map.id() == before.map);
                let has_other_model = home.is_some_and(|map| model_of(map, part) != before.model);
                if (home.is_none() || has_other_model) && rules.MapEditor_LightAtlas_AutomaticDelete {
                    removed.extend(before.entries);
                } else if let Some(name) = home.map(|map| map.name_of(part)).filter(|name| *name != before.name) {
                    if rules.MapEditor_LightAtlas_AutomaticAdjust {
                        names.extend(before.entries.into_iter().map(|entry| (entry, name.clone().into_owned())));
                    }
                }
                match home {
                    // Its name can still be that of the old model
                    Some(map) if has_other_model => model = model_of(map, part),
                    Some(_) => continue,
                    None => {}
                }
            }
            if let (Some(map), Some(model)) = (map, model) {
                if rules.MapEditor_LightAtlas_AutomaticAdd && can_have_entries(map, part) {
                    added.push((map, part, model));
                }
            }
        }

        for (entry, name) in &names {
            changes.push(Change::Set { object: *entry, path: part_name_path(), value: name.clone().into() });
        }
        for (map, entries) in by_map(session, &removed)? {
            changes.push(Change::Remove { map: map.id(), objects: entries });
        }
        let removed = removed.into_iter().collect();
        let mut maps: Vec<Atlases> = Vec::new();
        for (map, part, model) in added {
            let at = maps.iter().position(|atlases| atlases.map.id() == map.id()).unwrap_or(maps.len());
            if at == maps.len() {
                maps.push(Atlases::new(map, &removed, &names));
            }
            if let Some(atlases) = maps.get_mut(at) {
                atlases.inherit(project, &map.name_of(part), &model)?;
            }
        }
        changes.extend(maps.into_iter().filter_map(Atlases::finish));
        Ok(changes)
    }
}

/// The parts that come, go or get other values, and all objects that do.
fn touched_by(session: &MapSession, changes: &[Change]) -> (Vec<u32>, HashSet<u32>) {
    let is_part = |id: &u32| session.entity(*id).is_ok_and(|entity| entity.kind() == EntityKind::Part);
    let (mut parts, mut all) = (Vec::new(), HashSet::new());
    // Those that are put in come first, because their entries are added in this order
    for change in changes {
        if let Change::Insert { objects, .. } = change {
            all.extend(objects.iter().map(|object| object.id));
            parts.extend(objects.iter().filter(|object| object.kind == EntityKind::Part).map(|object| object.id));
        }
    }
    for change in changes {
        match change {
            Change::Set { object, path, .. } => {
                all.insert(*object);
                let names_model = |name: &str| name == "Name" || name == "ModelName";
                if matches!(path.steps().first(), Some(Step::Field(name)) if names_model(name)) && is_part(object) {
                    parts.push(*object);
                }
            }
            Change::Remove { objects, .. } => {
                all.extend(objects);
                parts.extend(objects.iter().copied().filter(is_part));
            }
            _ => {}
        }
    }
    let mut seen = HashSet::new();
    parts.retain(|part| seen.insert(*part));
    (parts, all)
}

/// The light atlas files of a map while parts get entries (`AddInheritedEntries`).
struct Atlases<'a> {
    map: &'a OpenMap,
    files: Vec<Atlas>,
    words: Words,
    /// How many objects the map has without the new entries.
    count: usize,
    new: Vec<Placed>,
    new_by_id: HashMap<u32, usize>,
}

struct Atlas {
    node: u32,
    entries: Vec<Known>,
}

#[derive(Clone, Copy)]
struct Known {
    id: u32,
    /// Both are numbers of words, as they are compared for each new part.
    name: u32,
    model: Option<u32>,
}

/// Texts by number.
#[derive(Default)]
struct Words(HashMap<String, u32>);

impl Words {
    fn number(&mut self, word: &str) -> u32 {
        if let Some(number) = self.0.get(word) {
            return *number;
        }
        let number = self.0.len() as u32;
        self.0.insert(word.to_owned(), number);
        number
    }

    fn entry(&mut self, id: u32, part_name: &str) -> Known {
        let model = model_in_name(part_name).map(|model| self.number(model));
        Known { id, name: self.number(part_name), model }
    }
}

impl<'a> Atlases<'a> {
    /// The entries as they will be: without those that are `removed`, and with these `names` of parts.
    fn new(map: &'a OpenMap, removed: &HashSet<u32>, names: &BTreeMap<u32, String>) -> Self {
        let mut words = Words::default();
        let mut entry = |id: u32| match names.get(&id) {
            Some(name) => words.entry(id, name),
            None => words.entry(id, &part_of(map, id)),
        };
        let mut file = |node: u32| {
            let entries = map.entity(node).map_or(&[][..], |node| node.children()).iter();
            Atlas { node, entries: entries.filter(|id| !removed.contains(id)).map(|id| entry(*id)).collect() }
        };
        let files = atlas_files(map).map(&mut file).collect();
        let count = map.objects().iter().filter(|id| !removed.contains(id)).count();
        Self { map, files, words, count, new: Vec::new(), new_by_id: HashMap::new() }
    }

    /// Gives a part the entries that the last part of the same model has in each file, right behind those. When a file
    /// has none for the model, there is no light map in it either that the part could use.
    fn inherit(&mut self, project: &Project, part_name: &str, model: &str) -> Result<()> {
        let model = self.words.number(model);
        for file in &mut self.files {
            let Some(last) = file.entries.iter().rposition(|entry| entry.model == Some(model)) else { continue };
            let source = file.entries[last].name;
            let sources: Vec<_> = file.entries.iter().filter(|entry| entry.name == source).map(|e| e.id).collect();
            for (index, source) in (last + 1..).zip(sources) {
                let data = match self.new_by_id.get(&source).and_then(|at| self.new.get(*at)) {
                    Some(new) => &new.data,
                    None => self.map.entity(source)?.data(),
                };
                let data = with_part_name(project, data, part_name)?;
                let id = project.new_id();
                file.entries.insert(index, self.words.entry(id, part_name));
                self.new_by_id.insert(id, self.new.len());
                let index = self.count + self.new.len();
                self.new.push(Placed {
                    id,
                    index,
                    parent: file.node,
                    child_index: 0,
                    kind: EntityKind::LightAtlas,
                    data,
                });
            }
        }
        Ok(())
    }

    fn finish(mut self) -> Option<Change> {
        for file in &self.files {
            for (index, entry) in file.entries.iter().enumerate() {
                if let Some(new) = self.new_by_id.get(&entry.id).and_then(|at| self.new.get_mut(*at)) {
                    new.child_index = index;
                }
            }
        }
        (!self.new.is_empty()).then(|| Change::Insert { map: self.map.id(), objects: self.new })
    }
}

fn with_part_name(project: &Project, entry: &EntityData, part_name: &str) -> Result<EntityData> {
    let mut entry = Loose::copy_of(project, entry)?;
    part_name_path().set(entry.get_mut()?, part_name.into())?;
    entry.into_data()
}
