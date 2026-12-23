use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

use parking_lot::RwLock;
use sb_contract::{AppError, ProjectType, Shared};
use sb_havok::profile::HavokSdk;
use sb_havok::reflection::Type;
use sb_settings::{json, Assets, Localization};
use serde::{Deserialize, Deserializer};

use super::classes::{class_of, Class};

/// `null` is the same as nothing, as for the reader of the C# app.
pub(super) fn or_default<'de, T: Deserialize<'de> + Default, D: Deserializer<'de>>(value: D) -> Result<T, D::Error> {
    Ok(Option::deserialize(value)?.unwrap_or_default())
}

/// What an integer field is an index of or the id of.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum IndexRole {
    Event,
    Variable,
    State,
    /// Only for the names in a file: no description says it of a field.
    CharacterProperty,
    /// As for character properties.
    Animation,
}

/// What the app knows about a Havok class: the files in `Assets/HAVOK/hk2018` and `hk2014`.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
pub struct ClassMeta {
    /// With the library that it was written for: `HKLib.hk2018.hkbClipGenerator`.
    #[serde(rename = "Type", deserialize_with = "or_default")]
    pub class: String,
    /// The field that has the name of an object, or nothing.
    #[serde(deserialize_with = "or_default")]
    pub name_field: String,
    #[serde(deserialize_with = "or_default")]
    pub fields: Vec<FieldMeta>,
    pub support_variable_bindings: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
pub struct FieldMeta {
    /// `m_animationName`.
    #[serde(deserialize_with = "or_default")]
    pub field: String,
    #[serde(deserialize_with = "or_default")]
    pub name: String,
    #[serde(deserialize_with = "or_default")]
    pub description: String,
    pub is_raw_data: bool,
    #[serde(deserialize_with = "or_default")]
    pub param_ref: String,
    /// The games whose files have the field, such as `NR`. Empty for all.
    #[serde(deserialize_with = "or_default")]
    pub project_types: Vec<String>,
    pub clip_generator_flags: bool,
    #[serde(rename = "AnimationInternalID")]
    pub animation_internal_id: bool,
    #[serde(rename = "EventID")]
    pub event_id: bool,
    pub variable_index: bool,
    #[serde(rename = "StateID")]
    pub state_id: bool,
    pub animation_name: bool,
    #[serde(rename = "AnimationID")]
    pub animation_id: bool,
}

impl ClassMeta {
    pub fn field(&self, name: &str) -> Option<&FieldMeta> {
        self.fields.iter().find(|field| field.field == name)
    }

    /// What the page calls a field. The name of the field itself when it has no other.
    pub fn field_name<'a>(&'a self, name: &'a str) -> &'a str {
        self.field(name).map_or(name, |field| &field.name)
    }
}

impl FieldMeta {
    pub fn index_role(&self) -> Option<IndexRole> {
        match self {
            Self { event_id: true, .. } => Some(IndexRole::Event),
            Self { variable_index: true, .. } => Some(IndexRole::Variable),
            Self { state_id: true, .. } => Some(IndexRole::State),
            _ => None,
        }
    }

    /// Whether the files of a game have the field. Games that share an SDK's classes can have fields of their own.
    pub fn is_in(&self, game: ProjectType) -> bool {
        let game = game.to_string();
        self.project_types.is_empty() || self.project_types.iter().any(|name| name.eq_ignore_ascii_case(&game))
    }
}

/// The descriptions of all classes (`HavokMeta.cs`).
#[derive(Debug, Default)]
pub struct HavokMeta {
    /// By the name of the folder, then by [`normalize`]d name.
    folders: HashMap<String, HashMap<String, ClassMeta>>,
    /// What [`index_fields`](Self::index_fields) found, by the address of the type.
    indices: RwLock<HashMap<usize, Arc<IndexFields>>>,
}

/// The fields of a type that are an index of something, by their index in [`Type::fields`].
type IndexFields = [(usize, IndexRole)];

impl HavokMeta {
    /// Those of the app, which are read when they are needed first.
    pub fn of(shared: &Shared) -> Arc<Self> {
        let Loaded(meta) = &*shared.get::<Loaded>();
        if let Some(meta) = meta {
            return meta.clone();
        }
        let (meta, problems) = Self::load(&Assets::path("HAVOK"));
        let words = shared.get::<Localization>();
        for (file, error) in problems {
            tracing::error!("{}: {error}", words.format("COMMON_Data_Deserialize_Havok_Meta_FAIL", &[&file]));
        }
        let meta = Arc::new(meta);
        shared.update(|loaded: &mut Loaded| loaded.0 = Some(meta.clone()));
        meta
    }

    /// Reads the files in each folder of a folder. Those that can't be read are left out and given with the reason.
    pub fn load(folder: &Path) -> (Self, Vec<(String, AppError)>) {
        let (mut meta, mut problems) = (Self::default(), Vec::new());
        let entries = |folder: &Path| {
            let entries = std::fs::read_dir(folder).into_iter().flatten().flatten().map(|entry| entry.path());
            let mut entries: Vec<_> = entries.collect();
            entries.sort();
            entries
        };
        for folder in entries(folder).into_iter().filter(|path| path.is_dir()) {
            let mut classes = HashMap::new();
            for file in entries(&folder).into_iter().filter(|path| path.is_file()) {
                let data = std::fs::read(&file).map_err(AppError::from);
                let class = data.and_then(|data| json::from_str::<ClassMeta>(&json::decode(&data)));
                match class {
                    Ok(class) => drop(classes.entry(normalize(&class.class)).or_insert(class)),
                    Err(error) => problems.push((file.display().to_string(), error)),
                }
            }
            if let (false, Some(name)) = (classes.is_empty(), folder.file_name()) {
                meta.folders.insert(name.to_string_lossy().into_owned(), classes);
            }
        }
        (meta, problems)
    }

    /// The description of a class of an SDK. `None` when it has none.
    pub fn class(&self, sdk: HavokSdk, class: &Class) -> Option<&ClassMeta> {
        let name = class.full_name.split('`').next().unwrap_or_default();
        let key = normalize(name);
        folders(sdk).iter().find_map(|folder| self.folders.get(*folder)?.get(&key))
    }

    /// The fields of a class that are an index or an id of something, in the order of its description.
    pub fn index_fields(&self, sdk: HavokSdk, ty: Type<'static>) -> Arc<IndexFields> {
        // The registries are never dropped, so an address is always the same type
        let key = std::ptr::from_ref(ty.data()) as usize;
        if let Some(fields) = self.indices.read().get(&key) {
            return fields.clone();
        }
        let meta = self.class(sdk, class_of(ty));
        let fields = meta.iter().flat_map(|meta| meta.fields.iter().map(|field| (*meta, field)));
        let fields = fields.filter_map(|(meta, field)| {
            // Of two with the same name the first one counts
            let role = meta.field(&field.field)?.index_role()?;
            Some((ty.field_index(&field.field).filter(|index| ty.fields()[*index].is_serialized())?, role))
        });
        let fields: Arc<IndexFields> = fields.collect();
        self.indices.write().insert(key, fields.clone());
        fields
    }

    pub fn is_empty(&self) -> bool {
        self.folders.is_empty()
    }
}

#[derive(Default, Clone)]
struct Loaded(Option<Arc<HavokMeta>>);

/// The folders for the classes of an SDK, in order. All name their classes alike, so those without a folder of their own use
/// one of another.
fn folders(sdk: HavokSdk) -> &'static [&'static str] {
    match sdk {
        HavokSdk::Hk2014 => &["hk2014"],
        HavokSdk::Hk2016 | HavokSdk::Hk2018 | HavokSdk::Hk2019 => &["hk2018"],
        HavokSdk::Hk2015 => &["hk2018", "hk2014"],
        HavokSdk::Hk5x | HavokSdk::Hk2010 | HavokSdk::Hk2012 => &["hk2014", "hk2018"],
        HavokSdk::Hk4x | HavokSdk::Unknown => &[],
    }
}

/// A name without the library that it was written for and without separators, so that a class in another is found however it
/// is written: `hkbStateMachine+TimeInterval`, `hkbStateMachine.TimeInterval`, `hkbStateMachineTimeInterval`.
fn normalize(name: &str) -> String {
    let libraries = ["HKLib.hk2018.", "HKLib.hk2019.", "HKX2."];
    let name = libraries.iter().find_map(|library| name.strip_prefix(library)).unwrap_or(name);
    name.replace(['+', '.'], "")
}
