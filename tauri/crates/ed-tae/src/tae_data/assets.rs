//! What the events are: their layouts, what their parameters refer to and are called, and the groups the game puts them in
//! (`TimeActData.cs`, `TimeActEventGroups.cs`). It comes with the program, in `Assets/TAE/<game>`.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use indexmap::IndexMap;
use sb_contract::{InFile, Part, ProjectType, Result};
use sb_project::project_model::AliasType;
use sb_project::vfs::{Text, Warning};
use sb_scripts::tae::{BankTemplate, Event, EventTemplate, Parameters, Template};
use sb_settings::settings::TimeActFieldNameMode;
use sb_settings::{Assets, Settings};
use serde::de::DeserializeOwned;
use serde::Deserialize;

const ENGLISH: &str = "English";

/// The metadata of a project's game. Read again when the project is loaded.
#[derive(Debug, Clone, Default)]
pub struct TimeActAssets {
    /// By name: `Character`, and `Object` for Dark Souls.
    defs: IndexMap<&'static str, Arc<TimeActDef>>,
    pub groups: Arc<GroupLookup>,
    sound_letters: HashMap<i32, String>,
}

impl Part for TimeActAssets {}

/// The events of one kind of time act.
#[derive(Debug, Clone, Default)]
pub struct TimeActDef {
    pub name: &'static str,
    template: Option<BankTemplate>,
    /// By event type, then by the internal name of the parameter.
    fields: HashMap<i32, HashMap<String, FieldMeta>>,
    annotations: HashMap<i32, HashMap<String, FieldAnnotation>>,
    /// Only events with a role that is known.
    simulations: HashMap<i32, Simulation>,
}

/// What a parameter of an event refers to and how it is edited (`TAE/<game>/Meta`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct FieldMeta {
    /// The internal name of the parameter.
    pub field: String,
    /// The params the value is a row of, separated by commas.
    pub param_ref: String,
    /// The aliases that name the value: the name of an [`AliasType`].
    pub alias: String,
    /// The key of the project enum that names the values.
    pub project_enum: String,
    /// The value is a behavior judge ID and leads to the rows of BehaviorParam that it picks (BehaviorParam_PC for c0000).
    /// `Variation`: it is added to the behavior variation of the attacker. `Common`: it is the row ID as it is.
    pub behavior_ref: String,
    /// A number that is only ever 0 or 1.
    pub is_bool: bool,
    /// The game doesn't read the value.
    pub obsolete: bool,
    /// Draws a line after the field.
    pub separator: bool,
    /// The value the field usually has, as text.
    pub default_value: String,
}

/// The annotated name of a parameter (`TAE/<game>/Annotations/<language>`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct FieldAnnotation {
    pub field: String,
    pub name: String,
    pub description: String,
}

/// What the viewport simulates for an event.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Simulation {
    pub role: SimulationRole,
    /// For `AdditiveAnim`: what is added to its AnimType to make the ID of the animation it plays.
    pub animation_base: i64,
    /// For `AdditiveAnim`: what its AnimType is multiplied by before that.
    pub animation_step: i64,
}

macro_rules! roles {
    ($($(#[$note:meta])* $role:ident)*) => {
        /// `TimeActSimulationRole`. The simulation reads the parameters it needs by name.
        #[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
        pub enum SimulationRole {
            #[default]
            None,
            $($(#[$note])* $role,)*
        }

        impl SimulationRole {
            /// As the metadata names it. `None` for what this version doesn't know.
            pub fn from_name(name: &str) -> Option<Self> {
                match name {
                    "None" => Some(Self::None),
                    $(stringify!($role) => Some(Self::$role),)*
                    _ => None,
                }
            }
        }
    };
}

roles! {
    /// The playback speed goes from SpeedAtStart to SpeedAtEnd over the event.
    SpeedGradient
    /// The event plays over AnimSpeed frames at 30 per second, however long it is.
    SpeedFrames
    /// Invokes the BehaviorParam row of its BehaviorJudgeID, which hits with an AtkParam row.
    Attack
    /// As `Attack`, for a throw (grab).
    Throw
    /// Invokes the BehaviorParam row of its BehaviorJudgeID, which fires a Bullet row.
    Bullet
    /// From its start until the animation ends, sets the model masks: Mask{n} 0 hides, 1 shows, others keep.
    DrawMask
    /// While active, hides the model masks whose Mask{n} is set.
    HideMask
    /// While active, shows the model masks whose Mask{n} is set.
    ShowMask
    /// From its start, holds the weapons as its WeaponStyle says: in one hand each, or one in both hands.
    WeaponStyle
    /// While active, moves the weapons to another place their WepAbsorpPosParam row names, by RHModel0ChangeType and
    /// LHModel0ChangeType.
    WeaponLocation
    /// While active, hides the weapons of the hands it sets.
    HideWeapon
    /// While active, puts a weapon on a dummy poly given outright: WeaponModelType 0 the right weapon, 1 the left, at
    /// Model0DummyPolyID.
    WeaponDummyLocation
    /// The FFXID is an offset into the effects of the floor material underfoot.
    FloorEffect
    /// While active, the character turns toward its target at TurnSpeed degrees a second.
    TurnSpeed
    /// While active, puts the SpEffect of its SpEffectParam field on the character.
    AddSpEffect
    /// As it starts, shakes the camera with rumble cam RumbleCamID, from its DummyPolyID if it has one.
    RumbleCam
    /// While active, plays the additive animation of AnimType over the animation. See [`Simulation::animation_base`].
    AdditiveAnim
    /// From its start, plays the animation of AnimID through once as an additive layer at full weight.
    AdditiveOneShot
    /// The animation crossfades from the one before it over the length of the event.
    Blend
    /// The model fades from OpacityAtEventStart to OpacityAtEventEnd over the event, and stays at the end value after it.
    Opacity
    /// As it starts, casts the magic picked in the Simulation tool from its DummyPolyID.
    CastMagic
    /// While active, raises the action flag of its FlagType, such as a cancel window.
    ActionFlag
    /// While active, opens the action flag of its JumpTableID_ToActivateEarly ahead of that flag's own window.
    ActivateCancelEarly
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
struct MetaFile {
    events: Vec<EventMeta>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
struct EventMeta {
    #[serde(rename = "ID")]
    id: i32,
    simulation: String,
    animation_base: i64,
    animation_step: i64,
    fields: Vec<FieldMeta>,
}

impl Default for EventMeta {
    fn default() -> Self {
        Self { id: 0, simulation: String::new(), animation_base: 0, animation_step: 1, fields: Vec::new() }
    }
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
struct AnnotationFile {
    events: Vec<EventAnnotation>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
struct EventAnnotation {
    #[serde(rename = "ID")]
    id: i32,
    fields: Vec<FieldAnnotation>,
}

/// An enum that the layouts name, in the form of those of the params.
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
struct EnumFile {
    key: Option<String>,
    options: Vec<EnumOption>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
struct EnumOption {
    key: String,
    names: Vec<EnumName>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
struct EnumName {
    language: String,
    text: Option<String>,
}

impl EnumOption {
    fn name(&self, language: &str) -> Option<&str> {
        self.names.iter().find(|name| name.language == language)?.text.as_deref()
    }
}

/// The event group each event type sits in, in the game's own files (`TAE/<game>/Groups.json`).
#[derive(Debug, Clone, Default)]
pub struct GroupLookup {
    /// The game runs events through their groups, so one outside of them never runs.
    pub events_need_groups: bool,
    /// By event type.
    groups: HashMap<i32, GroupMapEntry>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
struct GroupMapFile {
    events_need_groups: bool,
    groups: Vec<GroupMapEntry>,
}

/// The type of the group is often not that of the event: Elden Ring's events of type 129 are in groups of type 128. The
/// file also has the group's data type, which in the games that have one is the same as the group's.
#[derive(Debug, Clone, Copy, Default, PartialEq, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct GroupMapEntry {
    pub event_type: i32,
    pub group_type: i64,
}

impl GroupLookup {
    fn new(file: GroupMapFile) -> Self {
        let mut groups = HashMap::with_capacity(file.groups.len());
        for entry in file.groups {
            groups.entry(entry.event_type).or_insert(entry);
        }
        Self { events_need_groups: file.events_need_groups, groups }
    }

    pub fn find(&self, event_type: i32) -> Option<&GroupMapEntry> {
        self.groups.get(&event_type)
    }

    /// The type of a new group for an event. Types that the game's files never put in a group get one of their own type.
    pub fn group_type(&self, event_type: i32) -> i64 {
        self.find(event_type).map_or(i64::from(event_type), |entry| entry.group_type)
    }
}

impl TimeActAssets {
    pub fn load(game: ProjectType, settings: &Settings, text: &Text) -> (Self, Vec<Warning>) {
        // The remaster shares the time acts of Dark Souls, and both types of The Duskbloods share one set
        let folder = match game {
            ProjectType::DS1R => ProjectType::DS1,
            ProjectType::DB_NT => ProjectType::DB,
            game => game,
        };
        Self::load_from(game, &Assets::path("TAE").join(folder.folder()), settings, text)
    }

    /// `folder` is that of the game. Without one, or without a layout, events only have their bytes.
    pub fn load_from(game: ProjectType, folder: &Path, settings: &Settings, text: &Text) -> (Self, Vec<Warning>) {
        let language = settings.param_editor.ParamEditor_Annotation_Language.as_str();
        let mut loader = Loader { folder, language, text, warnings: Vec::new() };
        if !folder.is_dir() {
            return (Self::default(), Vec::new());
        }
        let enums = loader.enums();
        let mut defs = IndexMap::new();
        for name in def_names(game) {
            defs.insert(*name, Arc::new(loader.def(name, &enums)));
        }
        let groups = loader.read_optional::<GroupMapFile>("Groups.json", "TAE_Data_Failed_To_Read_Group_Map");
        let sound_letters = enums.get("SoundType").map(sound_letters).unwrap_or_default();
        let groups = Arc::new(GroupLookup::new(groups.unwrap_or_default()));
        (Self { defs, groups, sound_letters }, loader.warnings)
    }

    /// The events of a source, by the source's name. Objects in Dark Souls have their own. `None` for Dark Souls II, whose
    /// events aren't known.
    pub fn def(&self, source: &str) -> Option<&Arc<TimeActDef>> {
        let object = self.defs.get("Object").filter(|_| source.starts_with('o'));
        object.or_else(|| self.defs.get("Character"))
    }

    /// The letter that a value of SoundType stands for in the names of sound events: `c` for 1, as in `c000001000`.
    pub fn sound_type_letter(&self, sound_type: i32) -> Option<&str> {
        self.sound_letters.get(&sound_type).map(String::as_str)
    }
}

fn def_names(game: ProjectType) -> &'static [&'static str] {
    match game {
        ProjectType::DS1 | ProjectType::DS1R => &["Character", "Object"],
        ProjectType::DS2 | ProjectType::DS2S | ProjectType::Undefined => &[],
        _ => &["Character"],
    }
}

impl TimeActDef {
    /// The layouts by event type, in the order of the file. `None` when they couldn't be read.
    pub fn template(&self) -> Option<&BankTemplate> {
        self.template.as_ref()
    }

    pub fn event(&self, event_type: i32) -> Option<&EventTemplate> {
        self.template.as_ref()?.events.get(&event_type)
    }

    /// The layout of an event, if it writes the event back exactly. Layouts aren't complete, and parameters that one has
    /// wrong or doesn't know of would be lost. The other events are shown as bytes.
    pub fn fitting(&self, event: &Event, big_endian: bool) -> Option<&EventTemplate> {
        self.event(event.event_type).filter(|template| template.fits(&event.parameter_bytes, big_endian))
    }

    /// The parameters of an event whose layout fits.
    pub fn parameters(&self, event: &Event, big_endian: bool) -> Option<(&EventTemplate, Parameters)> {
        let template = self.fitting(event, big_endian)?;
        Some((template, template.read_parameters(&event.parameter_bytes, big_endian).ok()?))
    }

    pub fn field(&self, event_type: i32, parameter: &str) -> Option<&FieldMeta> {
        self.event(event_type)?;
        self.fields.get(&event_type)?.get(parameter)
    }

    pub fn annotation(&self, event_type: i32, parameter: &str) -> Option<&FieldAnnotation> {
        self.event(event_type)?;
        self.annotations.get(&event_type)?.get(parameter)
    }

    /// What the viewport simulates for the events of a type.
    pub fn simulation(&self, event_type: i32) -> Simulation {
        let known = self.event(event_type).and_then(|_| self.simulations.get(&event_type)).copied();
        known.unwrap_or(Simulation { role: SimulationRole::None, animation_base: 0, animation_step: 1 })
    }

    /// The first parameter that the metadata gives this type of alias, such as the FFXID of an effect.
    pub fn alias_parameter(&self, event_type: i32, alias: AliasType) -> Option<&str> {
        let parameters = self.event(event_type)?.parameters.values();
        let mut names = parameters.map(|parameter| parameter.name.as_str());
        names.find(|name| self.field(event_type, name).is_some_and(|field| field.alias == alias.name()))
    }

    /// What a parameter is shown as: its annotation if it has one and they are on, or else its internal name.
    pub fn display_name<'a>(&'a self, event_type: i32, parameter: &'a str, mode: TimeActFieldNameMode) -> &'a str {
        let annotation = match mode {
            TimeActFieldNameMode::Annotation => self.annotation(event_type, parameter),
            _ => None,
        };
        annotation.map(|annotation| annotation.name.as_str()).filter(|name| !name.is_empty()).unwrap_or(parameter)
    }

    fn set_meta(&mut self, file: MetaFile) {
        for event in file.events {
            if let Some(role) = SimulationRole::from_name(&event.simulation) {
                self.simulations.entry(event.id).or_insert(Simulation {
                    role,
                    animation_base: event.animation_base,
                    animation_step: event.animation_step,
                });
            }
            let fields = self.fields.entry(event.id).or_default();
            for field in event.fields {
                fields.entry(field.field.clone()).or_insert(field);
            }
        }
    }

    fn set_annotations(&mut self, file: AnnotationFile) {
        for event in file.events {
            let fields = self.annotations.entry(event.id).or_default();
            for field in event.fields {
                fields.entry(field.field.clone()).or_insert(field);
            }
        }
    }
}

struct Loader<'a> {
    folder: &'a Path,
    language: &'a str,
    text: &'a Text,
    warnings: Vec<Warning>,
}

impl Loader<'_> {
    fn failed(&mut self, key: &str, path: &Path, error: sb_contract::AppError) {
        let message = (self.text)(key, &[&path.display().to_string()]);
        self.warnings.push(Warning { message, error: Some(error) });
    }

    /// `key` is that of the message when it can't be read.
    fn read<T: DeserializeOwned>(&mut self, path: &Path, key: &str) -> Option<T> {
        match read_json(path) {
            Ok(value) => value,
            Err(error) => {
                self.failed(key, path, error);
                None
            }
        }
    }

    fn read_optional<T: DeserializeOwned>(&mut self, path: &str, key: &str) -> Option<T> {
        let path = self.folder.join(path);
        if path.is_file() {
            self.read(&path, key)
        } else {
            None
        }
    }

    fn enums(&mut self) -> HashMap<String, EnumFile> {
        const KEY: &str = "TAE_Data_Failed_To_Read_Enum";
        let folder = self.folder.join("Enums");
        let mut enums = HashMap::new();
        if !folder.is_dir() {
            return enums;
        }
        let paths = match json_files(&folder) {
            Ok(paths) => paths,
            Err(error) => {
                self.failed(KEY, &folder, error);
                Vec::new()
            }
        };
        for path in paths {
            let file = self.read::<EnumFile>(&path, KEY);
            if let Some((key, file)) = file.and_then(|mut file| Some((file.key.take()?, file))) {
                enums.entry(key).or_insert(file);
            }
        }
        enums
    }

    fn def(&mut self, name: &'static str, enums: &HashMap<String, EnumFile>) -> TimeActDef {
        let mut def = TimeActDef { name, ..TimeActDef::default() };
        let path = self.folder.join("Defs").join(format!("{name}.xml"));
        match self.template(&path, name, enums) {
            Ok(template) => def.template = Some(template),
            Err(error) => self.failed("TAE_Data_Failed_To_Read_Template", &path, error),
        }
        let meta = self.read_optional(&format!("Meta/{name}.json"), "TAE_Data_Failed_To_Read_Meta");
        def.set_meta(meta.unwrap_or_default());

        // In the language of the param annotations, or else in English
        let languages = [self.language, ENGLISH].into_iter().filter(|language| !language.is_empty());
        let path = |language| self.folder.join("Annotations").join(language).join(format!("{name}.json"));
        if let Some(path) = languages.map(path).find(|path| path.is_file()) {
            let annotations = self.read(&path, "TAE_Data_Failed_To_Read_Annotations");
            def.set_annotations(annotations.unwrap_or_default());
        }
        def
    }

    fn template(&mut self, path: &Path, name: &str, enums: &HashMap<String, EnumFile>) -> Result<BankTemplate> {
        let xml = fs::read_to_string(path).in_file(path)?;
        let missing = std::cell::RefCell::new(Vec::new());
        let options = |key: &str| {
            let Some(found) = enums.get(key) else {
                missing.borrow_mut().push(key.to_owned());
                return None;
            };
            let name = |option: &EnumOption| {
                let first = || option.names.first().and_then(|name| name.text.as_deref());
                let name = option.name(self.language).or_else(|| option.name(ENGLISH)).or_else(first);
                name.unwrap_or(&option.key).to_owned()
            };
            Some(found.options.iter().map(|option| (name(option), option.key.clone())).collect())
        };
        let template = Template::from_xml_with_enums(&xml, &options);
        for key in missing.into_inner() {
            let message = (self.text)("TAE_Data_Missing_Enum", &[name, &key]);
            self.warnings.push(Warning { message, error: None });
        }
        let first = template?.banks.into_iter().next().map(|(_, bank)| bank);
        first.ok_or_else(|| sb_contract::AppError::invalid("It has no events"))
    }
}

fn read_json<T: DeserializeOwned>(path: &Path) -> Result<Option<T>> {
    let text = fs::read_to_string(path).in_file(path)?;
    Ok(serde_json::from_str(text.trim_start_matches('\u{FEFF}'))?)
}

/// By name, as Windows lists them.
fn json_files(folder: &Path) -> Result<Vec<PathBuf>> {
    let entries = fs::read_dir(folder).in_file(folder)?;
    let mut paths = entries.map(|entry| Ok(entry?.path())).collect::<std::io::Result<Vec<_>>>().in_file(folder)?;
    paths.retain(|path| path.extension().is_some_and(|extension| extension.eq_ignore_ascii_case("json")));
    paths.sort_by_cached_key(|path| path.file_name().map(|name| name.to_string_lossy().to_uppercase()));
    Ok(paths)
}

/// The enum's English names have the letters in brackets, because those past 9 differ between games.
fn sound_letters(sound_types: &EnumFile) -> HashMap<i32, String> {
    let letters = sound_types.options.iter().filter_map(|option| {
        let letter = letter_in_brackets(option.name(ENGLISH)?)?;
        Some((option.key.trim().parse().ok()?, letter.to_string()))
    });
    letters.collect()
}

fn letter_in_brackets(name: &str) -> Option<char> {
    let mut letters = name.as_bytes().windows(3).filter(|part| part[0] == b'(' && part[2] == b')');
    letters.find(|part| part[1].is_ascii_lowercase()).map(|part| char::from(part[1]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_letter_in_brackets() {
        assert_eq!(letter_in_brackets("Character (c)"), Some('c'));
        assert_eq!(letter_in_brackets("Voice (V) (v) (x)"), Some('v'));
        assert_eq!(letter_in_brackets("(ab) Ö(b"), None);
        assert_eq!(letter_in_brackets(""), None);
    }

    #[test]
    fn groups_go_by_the_first_entry_of_a_type() {
        let entry = |event_type, group_type| GroupMapEntry { event_type, group_type };
        let file = GroupMapFile { events_need_groups: true, groups: vec![entry(129, 128), entry(129, 1)] };
        let lookup = GroupLookup::new(file);
        assert_eq!((lookup.group_type(129), lookup.group_type(5)), (128, 5));
    }
}
