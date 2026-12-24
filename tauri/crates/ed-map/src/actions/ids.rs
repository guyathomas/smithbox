use std::collections::{HashMap, HashSet};

use sb_contract::Result;
use sb_fields::{FieldPath, Object, Step, Value};
use sb_maps::read::{entity_id, set_entity_id, MapFile};
use sb_settings::Settings;

use super::loose::Loose;
use crate::session::{EntityKind, OpenMap};

/// What objects that are new in a map get instead of the numbers of their originals (`MapEditorActionHelper`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct IdOptions {
    /// An object with an entity ID gets the next one that is free in its map.
    pub unique_entity_ids: bool,
    /// A part gets the next number that no other part of its model has (`InstanceID`), or in Armored Core VI no other
    /// part (`TypeIndex`). Other games don't have it.
    pub unique_instance_ids: bool,
    /// An asset that names itself, or another one of its model, names itself by its new name.
    pub own_part_names: bool,
    pub clear_entity_ids: bool,
    pub clear_group_ids: bool,
    /// The first free place among the entity groups of an object gets this one.
    pub group_id: Option<i32>,
}

impl IdOptions {
    /// Those of the Duplicate tool, which also count for a paste.
    pub fn for_duplicates(settings: &Settings) -> Self {
        let settings = &settings.map_editor;
        Self {
            unique_entity_ids: settings.Toolbar_Duplicate_Increment_Entity_ID,
            unique_instance_ids: settings.Toolbar_Duplicate_Increment_InstanceID,
            own_part_names: settings.Toolbar_Duplicate_Increment_PartNames,
            clear_entity_ids: settings.Toolbar_Duplicate_Clear_Entity_ID,
            clear_group_ids: settings.Toolbar_Duplicate_Clear_Entity_Group_IDs,
            group_id: None,
        }
    }

    /// Those of the Replicate tool.
    pub fn for_replicas(settings: &Settings) -> Self {
        let settings = &settings.map_editor;
        Self {
            unique_entity_ids: settings.Replicator_Increment_Entity_ID,
            unique_instance_ids: settings.Replicator_Increment_InstanceID,
            own_part_names: settings.Replicator_Increment_PartNames,
            clear_entity_ids: settings.Replicator_Clear_Entity_ID,
            clear_group_ids: settings.Replicator_Clear_Entity_Group_IDs,
            group_id: None,
        }
    }

    /// Those for objects that come out of a prefab.
    pub fn for_prefabs(settings: &Settings) -> Self {
        let settings = &settings.map_editor;
        Self {
            unique_entity_ids: settings.Prefab_ApplyUniqueEntityID,
            unique_instance_ids: settings.Prefab_ApplyUniqueInstanceID,
            group_id: settings.Prefab_ApplySpecificEntityGroupID.then_some(settings.Prefab_SpecificEntityGroupID),
            ..Self::default()
        }
    }

    /// Changes an object that has its new name already.
    pub(super) fn apply(&self, object: &mut Loose, used: &mut UsedIds) -> Result<()> {
        if self.unique_entity_ids {
            if let Some(id) = entity_id(object.get()) {
                set_entity_id(object.get_mut()?, used.entity_id(id));
            }
        }
        if self.unique_instance_ids && object.is_part() {
            if let Some((model, id)) = used.instance_of(object.get()) {
                let id = used.instance_id(&model, id);
                used.rule.path().set(object.get_mut()?, Value::I64(id.into()))?;
            }
        }
        // The C# leaves those of The Duskbloods
        if self.own_part_names && used.rule != InstanceRule::None {
            name_itself(object)?;
        }
        if self.clear_entity_ids {
            set_entity_id(object.get_mut()?, 0);
        }
        if let Some(groups) = groups_of(object.get()) {
            // In every game, although -1 stands for none in two of them
            let clear = |index: usize| (groups.path.child(Step::Index(index)), Value::I64(0));
            let mut values: Vec<_> = (0..groups.values.len()).filter(|_| self.clear_group_ids).map(clear).collect();
            if let Some(id) = self.group_id {
                let free = groups.values.iter().position(|value| value.as_integer() == Some(groups.none));
                values.extend(free.map(|index| (groups.path.child(Step::Index(index)), Value::I64(id.into()))));
            }
            for (path, value) in values {
                path.set(object.get_mut()?, value)?;
            }
        }
        Ok(())
    }
}

/// The entity groups of an object.
struct Groups {
    path: FieldPath,
    values: Vec<Value>,
    /// What stands for no group.
    none: i128,
}

/// `None` for an object that can't be in groups.
fn groups_of(object: &dyn Object) -> Option<Groups> {
    let paths: [&[&str]; 3] = [&["EntityGroupIDs"], &["EntityGroups"], &["EntityData", "EntityGroupIDs"]];
    paths.iter().find_map(|names| {
        let path: FieldPath = names.iter().map(|name| Step::Field((*name).to_owned())).collect::<Vec<_>>().into();
        let Ok(Value::Array(values)) = path.get(object) else { return None };
        // Those of parts are signed only in the games where -1 is none
        let is_signed = object.object_type().name.contains("+Part") && matches!(values.first(), Some(Value::I32(_)));
        Some(Groups { path, values: values.to_vec(), none: if is_signed { -1 } else { 0 } })
    })
}

/// The fields of an asset that can have its own name (`SetSelfPartNames`).
const OWN_NAMES: [&str; 8] =
    ["PartNames", "UnkT54PartName", "PartName1", "PartName2", "PartName3", "PartName4", "PartName5", "PartName6"];

fn name_itself(object: &mut Loose) -> Result<()> {
    if !object.is_part() || !object.get().object_type().name.ends_with("+Asset") {
        return Ok(());
    }
    let name = object.name();
    let model = model_name(object.get()).unwrap_or_default();
    if name.is_empty() || model.is_empty() {
        return Ok(());
    }
    let is_own = |value: &Value| {
        let text = value.as_str().unwrap_or_default();
        text.contains(&model) && (text.contains("AEG") || text.contains("aeg"))
    };
    for field in OWN_NAMES {
        let path: FieldPath = vec![Step::Field(field.to_owned())].into();
        let paths = match path.get(object.get()) {
            Ok(Value::Array(items)) => {
                let own = items.iter().enumerate().filter(|(_, item)| is_own(item));
                own.map(|(index, _)| path.child(Step::Index(index))).collect()
            }
            Ok(value) if is_own(&value) => vec![path],
            _ => continue,
        };
        for path in paths {
            path.set(object.get_mut()?, name.as_str().into())?;
        }
    }
    Ok(())
}

fn model_name(object: &dyn Object) -> Option<String> {
    match sb_fields::get(object, "ModelName") {
        Ok(Value::String(model)) => Some(model),
        _ => None,
    }
}

/// The numbers that the objects of a map have, to find free ones for others (`UniqueIdCache`). Each is taken once it
/// was given out, so it does for many objects.
#[derive(Debug, Clone)]
pub struct UsedIds {
    entity_ids: Numbers,
    /// The first that objects of the map can have, and the one behind the last.
    range: (i64, i64),
    /// Those below are only taken when no other is free.
    preferred: i64,
    rule: InstanceRule,
    /// By model.
    instance_ids: HashMap<String, Numbers>,
}

/// Which number tells the parts of a model apart.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum InstanceRule {
    InstanceId,
    /// All parts count as one model.
    TypeIndex,
    None,
}

impl InstanceRule {
    fn path(self) -> FieldPath {
        let field = if self == Self::TypeIndex { "TypeIndex" } else { "InstanceID" };
        vec![Step::Field(field.to_owned())].into()
    }
}

impl UsedIds {
    pub fn of(map: &OpenMap) -> Self {
        let file = map.rest().as_ref();
        let rule = match file {
            MapFile::ER(_) | MapFile::NR(_) => InstanceRule::InstanceId,
            MapFile::AC6(_) => InstanceRule::TypeIndex,
            _ => InstanceRule::None,
        };
        let mut used = Self {
            entity_ids: map.entries().filter_map(|(_, _, entry)| entity_id(entry)).collect(),
            range: id_range(file, map.name()),
            // Some maps of the first game have IDs with four digits
            preferred: if matches!(file, MapFile::DS1(_)) { 10_000 } else { 0 },
            rule,
            instance_ids: HashMap::new(),
        };
        for (_, _, part) in map.entries().filter(|(_, kind, _)| *kind == EntityKind::Part) {
            used.take_instance_id(part);
        }
        used
    }

    /// Counts the number that a part has as taken.
    pub(super) fn take_instance_id(&mut self, part: &dyn Object) {
        if let Some((model, id)) = self.instance_of(part) {
            self.instance_ids.entry(model).or_default().take(id.into());
        }
    }

    /// The next entity ID after this one that is free in the map, or else the first one, and takes it. 0 when none is.
    ///
    /// An object without an ID, which has 0 or -1, gets none.
    pub fn entity_id(&mut self, id: i64) -> i64 {
        if id == 0 || id == -1 {
            return id;
        }
        let (first, end) = self.range;
        let mut found = self.entity_ids.free_from((id + 1).max(first).max(self.preferred));
        if found >= end {
            found = self.entity_ids.free_from(first);
        }
        if found >= end {
            return 0;
        }
        self.entity_ids.take(found);
        found
    }

    /// The next number after this one that no part of the model has, and takes it.
    pub fn instance_id(&mut self, model: &str, id: i32) -> i32 {
        let model = if self.rule == InstanceRule::TypeIndex { "" } else { model };
        let used = self.instance_ids.entry(model.to_owned()).or_default();
        let found = used.free_from(i64::from(id) + 1);
        used.take(found);
        found as i32
    }

    /// The model of a part and its number.
    fn instance_of(&self, part: &dyn Object) -> Option<(String, i32)> {
        if self.rule == InstanceRule::None {
            return None;
        }
        let id = self.rule.path().get(part).ok()?;
        let model = if self.rule == InstanceRule::TypeIndex { None } else { model_name(part) };
        Some((model.unwrap_or_default(), id.as_integer()?.try_into().ok()?))
    }
}

/// The entity IDs for a map by its name, `m10_01_00_00`, without the last one, which the C# doesn't use either. A name
/// that says nothing gives the numbers with four digits.
fn id_range(file: &MapFile, name: &str) -> (i64, i64) {
    if matches!(file, MapFile::AC6(_)) {
        return (100, 9999);
    }
    let name = name.replace('m', "");
    let parts: Vec<_> = name.split('_').collect();
    let first = match (file, parts.as_slice()) {
        (MapFile::ER(_) | MapFile::NR(_), ["60", x, z, ..]) => format!("10{x}{z}"),
        (MapFile::ER(_) | MapFile::NR(_), ["61", x, z, ..]) => format!("20{x}{z}"),
        (MapFile::ER(_) | MapFile::NR(_), [area, block, ..]) => format!("{area}{block}"),
        (_, [area, block, ..]) => block.chars().nth(1).map(|digit| format!("{area}{digit}")).unwrap_or_default(),
        _ => String::new(),
    };
    // At most the 10 digits that an ID can have
    let first = first.parse::<u32>().map_or(0, |first| i64::from(first) * 10_000);
    (first, first + 9999)
}

/// Numbers that are taken.
#[derive(Debug, Clone, Default)]
struct Numbers {
    taken: HashSet<i64>,
    /// For some that are taken, a later one that may be free. Without it, a thousand copies of an object would look at
    /// each other's numbers again and again.
    next: HashMap<i64, i64>,
}

impl Numbers {
    fn take(&mut self, number: i64) {
        self.taken.insert(number);
    }

    /// The first from this one on that is free.
    fn free_from(&mut self, first: i64) -> i64 {
        let mut number = first;
        let mut passed = Vec::new();
        loop {
            let later = match self.next.get(&number) {
                Some(later) => *later,
                None if self.taken.contains(&number) => number + 1,
                None => break,
            };
            passed.push(number);
            number = later;
        }
        self.next.extend(passed.into_iter().map(|passed| (passed, number)));
        number
    }
}

impl FromIterator<i64> for Numbers {
    fn from_iter<I: IntoIterator<Item = i64>>(numbers: I) -> Self {
        Self { taken: numbers.into_iter().collect(), next: HashMap::new() }
    }
}
