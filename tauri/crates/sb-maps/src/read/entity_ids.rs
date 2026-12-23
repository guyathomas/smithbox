use std::collections::HashMap;
use std::sync::LazyLock;

use parking_lot::RwLock;
use sb_fields::{FieldPath, FieldType, Object, Step, TypeDesc, Value};

/// Where a type of entry keeps its entity id (`MsbEntityIds`): on itself in most games, and in Nightreign and The
/// Duskbloods under another name for regions and inside of a struct for parts. It is signed in the older games.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EntityIdField {
    path: &'static FieldPath,
    is_unsigned: bool,
}

/// The first that a type has.
static PATHS: LazyLock<[FieldPath; 3]> = LazyLock::new(|| {
    let path = |names: &[&str]| names.iter().map(|name| Step::Field((*name).to_owned())).collect::<Vec<_>>().into();
    [path(&["EntityID"]), path(&["Common_EntityID"]), path(&["EntityData", "EntityID"])]
});

/// By the name of the type.
static KNOWN: LazyLock<RwLock<HashMap<String, Option<EntityIdField>>>> = LazyLock::new(RwLock::default);

impl EntityIdField {
    /// `None` for a type without an entity id. Looks at the fields of a type only the first time.
    pub fn of(ty: &TypeDesc) -> Option<Self> {
        if let Some(known) = KNOWN.read().get(ty.name.as_ref()) {
            return *known;
        }
        let found = PATHS.iter().find_map(|path| Some(Self { path, is_unsigned: is_unsigned(ty, path.steps())? }));
        KNOWN.write().insert(ty.name.to_string(), found);
        found
    }

    /// `EntityID`, `Common_EntityID` or `EntityData.EntityID`.
    pub fn path(self) -> &'static FieldPath {
        self.path
    }

    /// Whether it is a `uint` and not an `int`.
    pub fn is_unsigned(self) -> bool {
        self.is_unsigned
    }

    /// The id as the field stores it. One that doesn't fit is cut off: -1 becomes 4294967295 where ids are unsigned.
    pub fn to_value(self, id: i64) -> Value {
        match self.is_unsigned {
            true => Value::U32(id as u32),
            false => Value::I32(id as i32),
        }
    }
}

/// `None` if there is no integer at the path.
fn is_unsigned(ty: &TypeDesc, path: &[Step]) -> Option<bool> {
    let (Step::Field(name), rest) = path.split_first()? else { return None };
    match ty.field(name)?.ty.required() {
        FieldType::I32 if rest.is_empty() => Some(false),
        FieldType::U32 if rest.is_empty() => Some(true),
        FieldType::Object(inner) => is_unsigned(inner, rest),
        _ => None,
    }
}

/// The entity id of an entry, or `None` if its type has none. The usual value for no id is 0 or, where ids are signed,
/// -1.
pub fn entity_id(entry: &dyn Object) -> Option<i64> {
    let id = EntityIdField::of(&entry.object_type())?.path.get(entry).ok()?;
    id.as_integer()?.try_into().ok()
}

/// The entity id as the newer games store it, to compare entries of any game: -1 is 4294967295. 0 without one.
pub fn entity_id_u32(entry: &dyn Object) -> u32 {
    entity_id(entry).unwrap_or_default() as u32
}

/// Sets the entity id as [`EntityIdField::to_value`] converts it. False if the entry has none.
pub fn set_entity_id(entry: &mut dyn Object, id: i64) -> bool {
    let field = EntityIdField::of(&entry.object_type());
    field.is_some_and(|field| field.path.set(entry, field.to_value(id)).is_ok())
}
