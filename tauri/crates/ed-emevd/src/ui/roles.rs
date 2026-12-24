//! What the values of a script refer to, in words and as links to the editor that has it (`EmevdRoleLinks.cs`). Names come from
//! what other editors have loaded.

use std::collections::HashMap;

use ed_param::bank::ParamBanks;
use ed_text::text_core::{find_text, language_name, FoundText};
use sb_contract::event::ViewChange;
use sb_contract::services::OpenMaps;
use sb_contract::{Project, ProjectType, Result, TaskContext};
use sb_process::event_flags::EventFlags;
use sb_project::project_model::{AliasType, ProjectModel};
use sb_scripts::emevd::{ArgRole, DecodedArg};
use sb_settings::Localization;
use serde::Serialize;
use ts_rs::TS;

use super::views::EmevdViews;
use super::words;
use crate::emevd_core::{flag_target, id_of, map_entities, map_parts, EventFile, FlagTarget, Line, MapEntity};

/// The entities of the maps that are open in the Map Editor, as they were when a view last asked for them.
#[derive(Debug, Default)]
pub(crate) struct MapNames(HashMap<String, Entities>);

#[derive(Debug, Default)]
struct Entities {
    /// The map's, so that it is only read again after a change.
    version: Option<u32>,
    all: Vec<MapEntity>,
}

impl MapNames {
    /// By their IDs. `None` when the map isn't open.
    pub fn entities(&self, map: &str) -> Option<&[MapEntity]> {
        self.0.get(map).filter(|entities| entities.version.is_some()).map(|entities| &entities.all[..])
    }

    fn find(&self, map: &str, id: i64) -> Option<&MapEntity> {
        let all = self.entities(map)?;
        // The first one, as in C#
        let at = all.partition_point(|entity| entity.id < id);
        all.get(at).filter(|entity| entity.id == id)
    }
}

/// The map that a file belongs to. `None` for common files.
pub fn map_of(file: &EventFile) -> Option<&str> {
    map_parts(&file.name).map(|_| file.name.as_str())
}

/// Reads the entities of the map of the file that a view shows, when it is open in the Map Editor and changed since. The view
/// changes then.
pub(super) fn read_map(cx: &TaskContext, view: u32) -> Result<()> {
    let (map, known) = cx.read(|project| {
        let views = project.parts.get::<EmevdViews>()?;
        let map = views.get(view)?.file(project)?.and_then(map_of).map(ToOwned::to_owned);
        let known = map.as_ref().and_then(|map| views.map_names.0.get(map)?.version);
        Ok((map, known))
    })?;
    let Some(map) = map else { return Ok(()) };
    let version = cx.read(|project| {
        let maps = project.shared.service::<dyn OpenMaps>();
        Ok(maps.and_then(|maps| maps.read(project, &map)).map(|open| open.version))
    })?;
    if version == known {
        return Ok(());
    }
    let all = map_entities(cx, &map)?;
    let version = version.filter(|_| all.is_some());
    cx.edit(|project| {
        let views = project.parts.get_mut::<EmevdViews>()?;
        views.map_names.0.insert(map.clone(), Entities { version, all: all.clone().unwrap_or_default() });
        EmevdViews::change(project, view, ViewChange::Active, |_| ())
    })
}

/// The map that a value names, or that a line names with its arguments Area, Block, Region and Index.
pub(super) fn map_name(line: &Line, arg: &DecodedArg) -> Option<String> {
    let value = id_of(arg.value);
    match arg.def.role {
        ArgRole::MapId if value >= 0 => {
            let part = |by: i64| value / by % 100;
            Some(format!("m{:02}_{:02}_{:02}_{:02}", part(1_000_000), part(10_000), part(100), part(1)))
        }
        ArgRole::MapPart => {
            let parts = line.args().iter().filter(|other| other.def.role == ArgRole::MapPart);
            // What a parameter sets isn't in the line
            if parts.clone().any(|part| line.param(part.offset).is_some()) {
                return None;
            }
            let part = |name: &str| {
                let part = parts.clone().find(|part| part.def.role_type.as_deref() == Some(name));
                part.map_or(0, |part| id_of(part.value))
            };
            let area = part("Area");
            let rest = ["Block", "Region", "Index"].map(|name| part(name).max(0));
            (area >= 0).then(|| format!("m{area:02}_{:02}_{:02}_{:02}", rest[0], rest[1], rest[2]))
        }
        _ => None,
    }
}

/// Finds what values of one file refer to.
pub(crate) struct Roles<'a> {
    project: &'a Project,
    words: std::sync::Arc<Localization>,
    is_er: bool,
    map: Option<&'a str>,
}

/// What a value leads to in another editor.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "EmevdRoleLink")]
pub struct RoleLink {
    /// For `navigate`, one after the other.
    pub commands: Vec<String>,
    pub tip: String,
}

/// What an argument of a line in a file refers to, for tooltips and the properties. `None` when it has no role.
pub fn describe(project: &Project, file: &EventFile, line: &Line, arg: &DecodedArg) -> Option<String> {
    Roles::new(project, file).describe(line, arg)
}

/// Where its value leads. `None` for no value, for one that a parameter sets, and when the project hasn't the editor.
pub fn link_of(project: &Project, file: &EventFile, line: &Line, arg: &DecodedArg) -> Option<RoleLink> {
    Roles::new(project, file).link(line, arg)
}

impl<'a> Roles<'a> {
    pub fn new(project: &'a Project, file: &'a EventFile) -> Self {
        let game = project.parts.get::<ProjectModel>().map(|model| model.descriptor.project_type);
        Self { project, words: words(project), is_er: game == Ok(ProjectType::ER), map: map_of(file) }
    }

    pub fn role_name(&self, role: ArgRole) -> String {
        self.words.get(&format!("EMEVD_Role_{role:?}")).to_owned()
    }

    pub fn describe(&self, line: &Line, arg: &DecodedArg) -> Option<String> {
        let (def, value) = (arg.def, id_of(arg.value));
        if def.role == ArgRole::None {
            return None;
        }
        let words = &self.words;
        if line.param(arg.offset).is_some() {
            return Some(words.format("EMEVD_Role_Set_By_Parameter", &[&self.role_name(def.role)]));
        }
        let kind = def.role_type.as_deref().unwrap_or_default();
        Some(match def.role {
            ArgRole::Entity if matches!(value, 0 | -1) => words.get("EMEVD_Role_Entity_None").to_owned(),
            ArgRole::Entity => match self.entity(value) {
                Some(entity) => words.format("EMEVD_Role_Entity_Named", &[&entity.name, &entity.kind]),
                None if !kind.is_empty() && def.role_selector.is_none() => {
                    words.format("EMEVD_Role_Entity_Kinds", &[&kind.replace(',', ", ")])
                }
                None => words.get("EMEVD_Role_Entity").to_owned(),
            },
            ArgRole::EventFlag => match flag_target(line) {
                FlagTarget::Id(1) if self.is_er => words.get("EMEVD_Role_EventFlag_Event_Id").to_owned(),
                FlagTarget::Id(2) if self.is_er => words.format("EMEVD_Role_EventFlag_Own_Offset", &[&value]),
                FlagTarget::ByParameter if self.is_er => self.role_name(def.role),
                _ => {
                    // Its name, and for Elden Ring its range and whether the game stores it
                    let summary = self.flags().and_then(|flags| flags.describe(value)?.summary(words));
                    let known: Vec<_> =
                        self.flag_name(value).map(ToOwned::to_owned).into_iter().chain(summary).collect();
                    match known.is_empty() {
                        true => self.role_name(def.role),
                        false => format!("{}: {}", self.role_name(def.role), known.join(" · ")),
                    }
                }
            },
            ArgRole::Param => match line.param_name(arg) {
                None => words.get("EMEVD_Role_Param_Unknown").to_owned(),
                Some(param) if value < 0 => words.format("EMEVD_Role_Param_None", &[&param]),
                Some(param) => match self.row_name(param, value).filter(|name| !name.is_empty()) {
                    Some(name) => words.format("EMEVD_Role_Param_Named", &[&param, &value, &name]),
                    None => words.format("EMEVD_Role_Param_Row", &[&param, &value]),
                },
            },
            ArgRole::Text if value < 0 => words.format("EMEVD_Role_Text_None", &[&kind]),
            ArgRole::Text => {
                let text = self.text(kind, value).and_then(|found| found.text()).filter(|text| !text.is_empty());
                match text {
                    Some(text) => words.format("EMEVD_Role_Text_Entry", &[&kind, &shortened(text)]),
                    None => words.format("EMEVD_Role_Text_Id", &[&kind, &value]),
                }
            }
            ArgRole::MapId | ArgRole::MapPart => words.format("EMEVD_Role_Map", &[&map_name(line, arg)?]),
            ArgRole::None => return None,
        })
    }

    /// Why the game ignores the event flag that a value is. The first line says it in short.
    pub fn flag_warning(&self, line: &Line, arg: &DecodedArg) -> Option<String> {
        let is_flag = arg.def.role == ArgRole::EventFlag
            && line.param(arg.offset).is_none()
            && matches!(flag_target(line), FlagTarget::Id(0) | FlagTarget::NoSuchArg);
        self.flags().filter(|_| is_flag)?.warning(id_of(arg.value))
    }

    fn flags(&self) -> Option<&'a EventFlags> {
        self.project.parts.get().ok()
    }

    pub fn link(&self, line: &Line, arg: &DecodedArg) -> Option<RoleLink> {
        let (def, value) = (arg.def, id_of(arg.value));
        if line.param(arg.offset).is_some() {
            return None;
        }
        let descriptor = &self.project.parts.get::<ProjectModel>().ok()?.descriptor;
        let words = &self.words;
        let kind = def.role_type.as_deref().unwrap_or_default();
        let (commands, tip) = match def.role {
            ArgRole::Entity if !matches!(value, 0 | -1) && descriptor.enable_map_editor => {
                let map = self.map?;
                let of = if kind.contains("Enemy") { "enemy" } else { "any" };
                let commands = vec![format!("map/load/{map}"), format!("map/idselect/{of}/{map}/{value}")];
                (commands, words.format("EMEVD_Role_Link_Entity_TT", &[&value, &map]))
            }
            ArgRole::Param if value >= 0 && descriptor.enable_param_editor => {
                let param = line.param_name(arg)?;
                let tip = words.format("EMEVD_Role_Link_Param_TT", &[&param, &value]);
                (vec![format!("param/select/-1/{param}/{value}")], tip)
            }
            ArgRole::Text if value >= 0 => {
                let found = self.text(kind, value)?;
                let language = language_name(found.container.language);
                let (container, fmg) = (&found.container.file.name, &found.fmg.name);
                let command = format!("text/select/{language}/{container}/{fmg}/{}", found.id());
                (vec![command], words.format("EMEVD_Role_Link_Text_TT", &[&kind, &value]))
            }
            ArgRole::EventFlag if value > 0 => {
                (vec![format!("emevd/search/{value}")], words.format("EMEVD_Role_Link_Flag_TT", &[&value]))
            }
            // Of a map in several arguments the first one has the link
            ArgRole::MapPart if kind != "Area" => return None,
            ArgRole::MapId | ArgRole::MapPart if descriptor.enable_map_editor => {
                let map = map_name(line, arg)?;
                (vec![format!("map/load/{map}")], words.format("EMEVD_Role_Link_Map_TT", &[&map]))
            }
            _ => return None,
        };
        Some(RoleLink { commands, tip })
    }

    /// To what the talk scripts do with an event flag.
    pub fn talk_link(&self, line: &Line, arg: &DecodedArg) -> Option<RoleLink> {
        let value = id_of(arg.value);
        let is_flag = arg.def.role == ArgRole::EventFlag && value > 0 && line.param(arg.offset).is_none();
        let has_editor = self.project.parts.get::<ProjectModel>().ok()?.descriptor.enable_esd_editor;
        (is_flag && has_editor).then(|| RoleLink {
            commands: vec![format!("esd/search/{value}")],
            tip: self.words.format("EMEVD_Role_Link_Flag_Esd_TT", &[&value]),
        })
    }

    fn entity(&self, id: i64) -> Option<&'a MapEntity> {
        self.project.parts.get::<EmevdViews>().ok()?.map_names.find(self.map?, id)
    }

    fn flag_name(&self, id: i64) -> Option<&'a str> {
        let aliases = &self.project.parts.get::<ProjectModel>().ok()?.aliases;
        aliases.name(AliasType::EventFlags, &id.to_string()).filter(|_| id > 0)
    }

    fn row_name(&self, param: &str, id: i64) -> Option<&'a str> {
        let doc = self.project.parts.get::<ParamBanks>().ok()?.primary.get(param)?;
        let row = doc.rows_with_id(id.try_into().ok()?).next()?;
        doc.param().rows()[row].name.as_deref()
    }

    fn text(&self, role: &str, id: i64) -> Option<FoundText<'a>> {
        let id = i32::try_from(id).ok()?;
        find_text(self.project, role, id, 0).filter(|_| !role.is_empty())
    }
}

/// `EmevdRoleLinks.Shorten`: one line of at most 60 characters.
pub(super) fn shortened(text: &str) -> String {
    let line = one_line(text);
    match line.chars().count() > 60 {
        true => line.chars().take(57).chain("...".chars()).collect(),
        false => line,
    }
}

pub(super) fn one_line(text: &str) -> String {
    text.replace('\r', "").replace('\n', " ")
}
