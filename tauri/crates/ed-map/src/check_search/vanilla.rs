use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::Arc;

use parking_lot::Mutex;
use sb_contract::{AppError, DocId, Part, Project, Result, TaskContext, VanillaStatus};
use sb_fields::{Difference, FieldDesc, FieldPath, FieldType, Object, Step, TypeDesc, Value};
use sb_maps::query_core::{enum_name, value_text};
use sb_maps::read::{MapEntry, MapReader};
use sb_params::format_f32_short;
use sb_project::project_model::ProjectModel;
use sb_settings::{Localization, Settings};

use crate::actions::{self, can_set, IdOptions, MapStep};
use crate::entities::PerType;
use crate::session::{EntityData, EntityKind, MapSession, NewEntity, NewValue, OpenMap};

/// No more fields than this are listed for one object.
const MAX_FIELDS: usize = 500;
/// Items of a list that are shown in a text.
const SHOWN_ITEMS: usize = 8;

/// The maps of the game, for those that are open (`MapVanillaCompare`). They are read when somebody asks for the first
/// time, and dropped with their map.
#[derive(Debug, Default)]
pub struct VanillaMaps(HashMap<DocId, Option<Arc<[VanillaEntry]>>>);

impl Part for VanillaMaps {}

/// A part, region or event of the game's map.
#[derive(Debug, Clone)]
pub struct VanillaEntry {
    pub kind: EntityKind,
    pub entry: Arc<dyn MapEntry>,
}

/// Reads the map of the game if that wasn't done yet. False when the game doesn't have it, or it can't be read; that is
/// in the log then.
pub fn read_vanilla(cx: &TaskContext, map: DocId) -> Result<bool> {
    let (known, info, model, settings) = cx.read(|project| {
        let info = project.parts.get::<MapSession>()?.map(map)?.info().clone();
        let known = project.parts.get::<VanillaMaps>()?.0.get(&map).map(Option::is_some);
        Ok((known, info, project.parts.get::<ProjectModel>()?.clone(), project.shared.get::<Settings>()))
    })?;
    if let Some(known) = known {
        return Ok(known);
    }
    let reader = MapReader::new(&model, &settings, &sb_core::app_host::text(cx.shared()));
    let file = model.files.vanilla().exists(&info.path).then(|| reader.read_vanilla(&info)).transpose();
    let entries = match file {
        Ok(file) => file.map(|mut file| {
            let entries = file.take_entries();
            let lists = [
                (EntityKind::Part, entries.parts),
                (EntityKind::Region, entries.regions),
                (EntityKind::Event, entries.events),
            ];
            let of_list = |(kind, list): (_, Vec<_>)| list.into_iter().map(move |entry| VanillaEntry { kind, entry });
            lists.into_iter().flat_map(of_list).collect()
        }),
        Err(error) => {
            let words = cx.shared().get::<Localization>();
            tracing::error!("{} {error}", words.format("MAP_Vanilla_Read_Failed", &[&info.name]));
            None
        }
    };
    let has_vanilla = entries.is_some();
    cx.edit(|project| {
        // It can have been closed since
        if project.parts.get::<MapSession>()?.map(map).is_ok() {
            project.parts.get_mut::<VanillaMaps>()?.0.insert(map, entries);
        }
        Ok(())
    })?;
    Ok(has_vanilla)
}

/// A map was closed.
pub(crate) fn forget_vanilla(project: &mut Project, map: DocId) {
    if let Ok(maps) = project.parts.get_mut::<VanillaMaps>() {
        maps.0.remove(&map);
    }
}

/// Which object is which of the game's, in one version of a map. The k-th object of a name is compared with the k-th
/// that has it in the same list of the game's map (`MsbDiff.Match`).
#[derive(Debug)]
struct Pairs {
    vanilla: Arc<[VanillaEntry]>,
    /// The places in `vanilla`.
    by_object: HashMap<u32, usize>,
    removed: Vec<usize>,
    /// Those that were asked for.
    statuses: Mutex<HashMap<u32, VanillaStatus>>,
}

impl Pairs {
    fn new(map: &OpenMap, vanilla: Arc<[VanillaEntry]>) -> Self {
        let mut by_name: HashMap<_, VecDeque<usize>> = HashMap::new();
        for (index, VanillaEntry { kind, entry }) in vanilla.iter().enumerate() {
            by_name.entry((*kind, entry.name())).or_default().push_back(index);
        }
        let mut by_object = HashMap::new();
        for (id, kind, entry) in map.entries() {
            if let Some(place) = by_name.get_mut(&(kind, entry.name())).and_then(VecDeque::pop_front) {
                by_object.insert(id, place);
            }
        }
        let found: HashSet<_> = by_object.values().copied().collect();
        let removed = (0..vanilla.len()).filter(|index| !found.contains(index)).collect();
        Self { vanilla, by_object, removed, statuses: Mutex::default() }
    }

    fn entry_for(&self, object: u32) -> Option<&dyn MapEntry> {
        Some(self.vanilla[*self.by_object.get(&object)?].entry.as_ref())
    }
}

/// What is known of a map: `None` before the game's was read, and `Some(None)` when there is none.
fn pairs(project: &Project, map: &OpenMap) -> Option<Option<Arc<Pairs>>> {
    let known = project.parts.get::<VanillaMaps>().ok()?.0.get(&map.id())?;
    // The map keeps them until it changes. The game's map stays the same as long as it is open
    Some(known.as_ref().map(|vanilla| map.derived(|map| Pairs::new(map, vanilla.clone()))))
}

/// Whether the map of the game was read, or isn't there.
pub fn is_compared(project: &Project, map: &OpenMap) -> bool {
    pairs(project, map).is_some()
}

/// How an object compares with the game's. `None` for what isn't a part, region or event, and until
/// [`read_vanilla`] was called for the map.
pub fn vanilla_status(project: &Project, map: &OpenMap, object: u32) -> VanillaStatus {
    let entry = map.entity(object).ok().filter(|entity| is_compared_kind(entity.kind()));
    let Some(entry) = entry.and_then(|entity| entity.entry()) else { return VanillaStatus::None };
    let Some(pairs) = pairs(project, map) else { return VanillaStatus::None };
    let Some(pairs) = pairs else { return VanillaStatus::NoVanilla };
    let mut statuses = pairs.statuses.lock();
    *statuses.entry(object).or_insert_with(|| match pairs.entry_for(object) {
        None => VanillaStatus::Added,
        Some(vanilla) if is_same(entry, vanilla) => VanillaStatus::Unchanged,
        Some(_) => VanillaStatus::Modified,
    })
}

fn is_same(entry: &dyn MapEntry, vanilla: &dyn MapEntry) -> bool {
    entry.equals(vanilla) || differences(entry, vanilla).is_empty()
}

fn is_compared_kind(kind: EntityKind) -> bool {
    matches!(kind, EntityKind::Part | EntityKind::Region | EntityKind::Event)
}

/// The fields of an object that aren't as in the game: the value it has on the left, and that of the game on the
/// right. Empty when the game doesn't have the object.
pub fn vanilla_differences(project: &Project, object: u32) -> Result<Vec<Difference>> {
    let map = project.parts.get::<MapSession>()?.map_of(object)?;
    let pairs = pairs(project, map).flatten();
    let vanilla = pairs.as_ref().and_then(|pairs| pairs.entry_for(object));
    let Some((entry, vanilla)) = map.entity(object)?.entry().zip(vanilla) else { return Ok(Vec::new()) };
    let mut found = differences(entry, vanilla);
    found.truncate(MAX_FIELDS);
    Ok(found)
}

/// The parts, regions and events of the game that the map doesn't have any more, by their place in the game's map.
pub fn removed_entries(project: &Project, map: DocId) -> Result<Vec<(usize, VanillaEntry)>> {
    let pairs = pairs(project, project.parts.get::<MapSession>()?.map(map)?).flatten();
    let removed = |pairs: Arc<Pairs>| pairs.removed.iter().map(|at| (*at, pairs.vanilla[*at].clone())).collect();
    Ok(pairs.map(removed).unwrap_or_default())
}

/// Sets fields back to what they are in the game, as one step: all that differ, or those with these paths. What can't be
/// set stays. `None` when nothing is left to do.
pub fn revert(project: &Project, objects: &[u32], paths: Option<&[FieldPath]>) -> Result<Option<MapStep>> {
    let mut values = Vec::new();
    for object in objects {
        let map = project.parts.get::<MapSession>()?.map_of(*object)?;
        let Some(entry) = map.entity(*object)?.entry() else { continue };
        for Difference { path, right: value, .. } in vanilla_differences(project, *object)? {
            if paths.is_none_or(|paths| paths.contains(&path)) && can_set(entry, &path) {
                values.push(NewValue { object: *object, path, value });
            }
        }
    }
    actions::set_fields(project, values)
}

/// Puts objects of the game back into a map, by their place in the game's.
pub fn restore(project: &Project, map: DocId, places: &[usize]) -> Result<Option<actions::Added>> {
    let removed = removed_entries(project, map)?;
    let mut objects = Vec::with_capacity(places.len());
    for place in places {
        let gone = || AppError::not_found("The map has this object again");
        let (_, VanillaEntry { kind, entry }) = removed.iter().find(|(at, _)| at == place).ok_or_else(gone)?;
        objects.push(NewEntity { kind: *kind, data: EntityData::Entry(entry.clone()), children: Vec::new() });
    }
    actions::add(project, map, objects, None, &IdOptions::default())
}

/// The fields that differ, but for the numbers of references.
fn differences(current: &dyn Object, vanilla: &dyn Object) -> Vec<Difference> {
    let mut found = if current.object_type() == vanilla.object_type() {
        sb_fields::diff(current, vanilla, usize::MAX)
    } else {
        // An enemy and a dummy enemy share most of their fields
        let mut same = sb_fields::snapshot(current);
        sb_fields::copy_matching(vanilla, &mut same);
        sb_fields::diff(current, &same, usize::MAX)
    };
    found.retain(|difference| !is_index(current, &difference.path));
    found
}

/// Beside each reference is the place of what it names, which a save writes anew from the name. After a new object they
/// would all look changed.
fn is_index(object: &dyn Object, path: &FieldPath) -> bool {
    let mut node = sb_fields::Node::Object(object);
    for step in path.steps() {
        node = match (node, step) {
            (sb_fields::Node::Object(object), Step::Field(name)) => {
                let ty = object.object_type();
                let Some(index) = ty.position(name) else { return false };
                if INDEX_FIELDS.of(&ty).contains(&index) {
                    return true;
                }
                object.node_at(index)
            }
            (sb_fields::Node::Items(items), Step::Index(index)) => items.node_item(*index),
            _ => return false,
        };
    }
    false
}

static INDEX_FIELDS: PerType<Arc<[usize]>> = PerType::new(|ty| index_fields(ty).into());

/// The whole numbers called `..Index` that have a reference with the same number at its end, and with a name that begins
/// as theirs or the other way round: `CollisionPartIndex` with `CollisionName`, `ObjPartIndex1` with `ObjPartName1`.
fn index_fields(ty: &TypeDesc) -> Vec<usize> {
    let is_reference = |field: &&FieldDesc| field.attribute("MSBReference").is_some();
    let references: Vec<_> = ty
        .visible()
        .map(|(_, field)| field)
        .filter(is_reference)
        .filter_map(|field| split_name(&field.name, &["Name", "Names"]))
        .filter(|(stem, _)| !stem.is_empty())
        .collect();
    let is_index = |field: &FieldDesc| {
        let Some((stem, digits)) = split_name(&field.name, &["Index", "Indices", "Indexes"]) else { return false };
        let is_alike = |other: &str| stem.starts_with(other) || other.starts_with(stem);
        is_whole_number(&field.ty)
            && !stem.is_empty()
            && references.iter().any(|(other, number)| *number == digits && is_alike(other))
    };
    ty.visible().filter(|(_, field)| is_index(field)).map(|(index, _)| index).collect()
}

fn is_whole_number(ty: &FieldType) -> bool {
    match ty {
        FieldType::I16 | FieldType::U16 | FieldType::I32 | FieldType::U32 => true,
        FieldType::List(ty) | FieldType::Array(ty, _) => {
            matches!(**ty, FieldType::I16 | FieldType::U16 | FieldType::I32 | FieldType::U32)
        }
        _ => false,
    }
}

/// `ObjPartName1` is `ObjPart` and `1`.
fn split_name<'a>(name: &'a str, endings: &[&str]) -> Option<(&'a str, &'a str)> {
    let word = name.trim_end_matches(|c: char| c.is_ascii_digit());
    let stem = endings.iter().find_map(|ending| word.strip_suffix(ending))?;
    Some((stem, &name[word.len()..]))
}

/// A short text for a value, to compare two (`MapVanillaCompare.Format`).
pub fn short_text(value: &Value) -> String {
    let numbers = |numbers: &[f32]| numbers.iter().map(|number| format_f32_short(*number, 4)).collect::<Vec<_>>();
    match value {
        Value::Null => "null".to_owned(),
        Value::String(text) => format!("\"{text}\""),
        Value::F32(number) => format_f32_short(*number, 4),
        Value::Vector2(v) => numbers(&[v.x, v.y]).join(", "),
        Value::Vector3(v) => numbers(&[v.x, v.y, v.z]).join(", "),
        Value::Enum(value) => enum_name(value).into_owned(),
        // Its type is what tells it from the other
        Value::Object(object) => object.ty.name.rsplit(['+', '.']).next().unwrap_or_default().to_owned(),
        Value::Bytes(_) | Value::Array(_) => {
            let count = value.len().unwrap_or_default();
            let shown = (0..count.min(SHOWN_ITEMS)).filter_map(|index| value.item(index));
            let shown = shown.map(|item| short_text(&item)).collect::<Vec<_>>().join(", ");
            let rest = if count > SHOWN_ITEMS { format!(", … ({count})") } else { String::new() };
            format!("[{shown}{rest}]")
        }
        value => value_text(value),
    }
}
