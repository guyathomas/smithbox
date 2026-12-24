//! What the values of a script refer to, in words and as links to the editor that has it (`EsdRoleLinks.cs`). Names come
//! from what other editors have loaded.

use std::sync::Arc;

use ed_param::bank::ParamBanks;
use ed_text::text_core::{find_text, language_name, FoundText};
use sb_contract::{Project, ProjectType, Result};
use sb_process::event_flags::EventFlags;
use sb_project::project_model::{AliasType, ProjectModel};
use sb_settings::Localization;
use serde::Serialize;
use ts_rs::TS;

use super::words;
use crate::esd_core::bank::{EsdBank, EsdFile};
use crate::esd_core::catalog::{CallDef, KindCatalog};
use crate::esd_core::expr::Expr;
use crate::esd_core::layout::machine_label;
use crate::esd_core::roles::{call_around, item_param, Role};
use crate::esd_core::{Command, CommandKind};

/// The entity ID of the player.
const PLAYER: i64 = 10000;

/// What a value leads to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "EsdRoleLink")]
pub struct RoleLink {
    pub to: LinkTo,
    pub tip: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(tag = "kind")]
#[ts(rename = "EsdLinkTo")]
pub enum LinkTo {
    /// For `navigate`, one after the other.
    Editor { commands: Vec<String> },
    /// The search of this editor, for an event flag.
    Search { value: String },
    /// Another machine of the file, for `esd/view/go-machine`.
    Machine { machine: String },
}

/// A value and the argument that it is.
#[derive(Clone, Copy)]
pub struct Usage<'a> {
    pub role: Role,
    pub value: i64,
    pub def: &'a CallDef,
    /// Of an item: the value of the argument with its type.
    pub selector: Option<i64>,
}

/// Finds what the values of one file refer to.
#[derive(Clone)]
pub struct Roles<'a> {
    project: &'a Project,
    model: &'a ProjectModel,
    pub words: Arc<Localization>,
    pub file: &'a EsdFile,
    pub catalog: Option<&'a KindCatalog>,
    container: &'a str,
}

impl<'a> Roles<'a> {
    pub fn new(project: &'a Project, file: &'a EsdFile) -> Result<Self> {
        let bank = project.parts.get::<EsdBank>()?;
        let container = bank.container(file.container)?;
        Ok(Self {
            project,
            model: project.parts.get()?,
            words: words(project),
            file,
            catalog: bank.catalog.as_ref().and_then(|catalog| catalog.of(container.kind)),
            container: &container.name,
        })
    }

    pub fn game(&self) -> ProjectType {
        self.model.descriptor.project_type
    }

    /// The catalogue's name of a command, or else `bank:id`.
    pub fn command_name(&self, command: &Command) -> String {
        match command.kind() {
            CommandKind::CallMachine => self.words.format("ESD_Command_Call", &[&machine_label(command.id.into())]),
            CommandKind::Return => self.words.get("ESD_Command_Return").to_owned(),
            _ => {
                let def = self.catalog.and_then(|catalog| catalog.command(command.bank, command.id));
                let name = def.and_then(|def| def.name.clone());
                name.unwrap_or_else(|| format!("{}:{}", command.bank, command.id))
            }
        }
    }

    /// The name that the catalogue has for the function of a call, or else `f12`.
    pub fn function_name(&self, call: &Expr) -> String {
        let Some(id) = call.function_id() else { return "call".to_owned() };
        let def = self.catalog.and_then(|catalog| catalog.function(id));
        def.and_then(|def| def.name.clone()).unwrap_or_else(|| format!("f{id}"))
    }

    pub fn machine_name(&self, machine: i64) -> Option<&'a str> {
        self.file.machine_name(&self.model.aliases, machine)
    }

    /// `x0 name`
    pub fn machine_title(&self, machine: i64) -> String {
        let label = machine_label(machine);
        match self.machine_name(machine).filter(|name| !name.is_empty()) {
            Some(name) => format!("{label} {name}"),
            None => label,
        }
    }

    /// What the whole number at a path of a command's argument or of a test is used for. `command`: the one whose argument
    /// the expression is, and which.
    pub fn usage_at<'b>(&self, root: &Expr, path: &[usize], command: Option<(&Command, usize)>) -> Option<Usage<'b>>
    where
        'a: 'b,
    {
        let value = match root.at(path)? {
            Expr::Int { value, .. } => i64::from(*value),
            _ => return None,
        };
        let catalog = self.catalog?;
        if let Some((call, index)) = call_around(root, path) {
            let def = catalog.function(call.function_id()?)?;
            return self.usage(def, index, value, &|index| call.call_args().get(index)?.constant());
        }
        // Only when the argument is just this value
        let is_whole = std::ptr::eq(root.at(path)?, root.strip());
        let (command, index) = command.filter(|_| is_whole)?;
        let def = catalog.def_of(command)?;
        self.usage(def, index, value, &|index| Expr::decode(command.args.get(index)?)?.constant())
    }

    /// An argument of a call. `constant` has the values of the others.
    pub fn usage<'b>(
        &self,
        def: &'b CallDef,
        index: usize,
        value: i64,
        constant: &dyn Fn(usize) -> Option<i64>,
    ) -> Option<Usage<'b>> {
        let role = def.role(index, self.game())?;
        let selector = match role {
            Role::Item { selector } => constant(selector),
            _ => None,
        };
        Some(Usage { role, value, def, selector })
    }

    /// The first of the params it can be a row of that the project has.
    fn param(&self, usage: &Usage) -> Option<&'static str> {
        let banks = self.project.parts.get::<ParamBanks>().ok();
        let has = |param: &&str| banks.is_none_or(|banks| banks.primary.get(param).is_some());
        match usage.role {
            Role::Param(params) => params.iter().copied().find(has),
            Role::Item { selector } => {
                let of_type = self.catalog?.enum_of(usage.def.args.get(selector)?)?;
                item_param(of_type.values.get(&usage.selector?)?).filter(has)
            }
            _ => None,
        }
    }

    fn row_name(&self, param: &str, id: i64) -> Option<&'a str> {
        let doc = self.project.parts.get::<ParamBanks>().ok()?.primary.get(param)?;
        let row = doc.rows_with_id(id.try_into().ok()?).next()?;
        doc.param().rows()[row].name.as_deref().filter(|name| !name.is_empty())
    }

    fn text(&self, fmg: &str, id: i64) -> Option<FoundText<'a>> {
        find_text(self.project, fmg, i32::try_from(id).ok().filter(|id| *id >= 0)?, 0)
    }

    fn has_machine(&self, id: i64) -> bool {
        self.file.model().is_some_and(|model| model.machine(id).is_some())
    }

    /// For tooltips and the properties.
    pub fn describe(&self, usage: &Usage) -> String {
        let (words, value) = (&self.words, usage.value);
        match usage.role {
            Role::EventFlag if value <= 0 => words.get("ESD_Role_Flag_None").to_owned(),
            Role::EventFlag => {
                let flag = words.format("ESD_Role_Flag", &[&value]);
                // For Elden Ring its range and whether the game stores it
                let summary = self.flags().and_then(|flags| flags.describe(value)?.summary(words));
                summary.map_or_else(|| flag.clone(), |summary| format!("{flag}: {summary}"))
            }
            Role::Param(_) | Role::Item { .. } => match self.param(usage) {
                None => words.get("ESD_Role_Param_Unknown").to_owned(),
                Some(param) if matches!(value, 0 | -1) => words.format("ESD_Role_Param_None", &[&param]),
                Some(param) => match self.row_name(param, value) {
                    Some(name) => words.format("ESD_Role_Param_Named", &[&param, &value, &name]),
                    None => words.format("ESD_Role_Param_Row", &[&param, &value]),
                },
            },
            Role::Text(fmg) => {
                match self.text(fmg, value).and_then(|found| found.text()).filter(|text| !text.is_empty()) {
                    Some(text) => words.format("ESD_Role_Text_Entry", &[&shortened(text, 60)]),
                    None => words.format("ESD_Role_Text_Id", &[&value]),
                }
            }
            Role::Entity if value == PLAYER => words.get("ESD_Role_Entity_Player").to_owned(),
            Role::Entity => words.format("ESD_Role_Entity", &[&value]),
            Role::Machine if self.has_machine(value) => words.format("ESD_Role_Machine", &[&machine_label(value)]),
            Role::Machine => words.format("ESD_Role_Machine_Missing", &[&value]),
        }
    }

    /// Why the game ignores the event flag that a value is.
    pub fn flag_warning(&self, usage: &Usage) -> Option<String> {
        self.flags().filter(|_| usage.role == Role::EventFlag && usage.value > 0)?.warning(usage.value)
    }

    fn flags(&self) -> Option<&'a EventFlags> {
        self.project.parts.get().ok()
    }

    /// Where a value leads.
    pub fn links(&self, usage: &Usage) -> Vec<RoleLink> {
        let (words, value, has) = (&self.words, usage.value, &self.model.descriptor);
        let editor = |command: String, tip: String| RoleLink { to: LinkTo::Editor { commands: vec![command] }, tip };
        let link = match usage.role {
            Role::EventFlag if value > 0 => {
                let search = LinkTo::Search { value: value.to_string() };
                let mut links =
                    vec![RoleLink { to: search, tip: words.format("ESD_Role_Link_Flag_Esd_TT", &[&value]) }];
                if has.enable_emevd_editor {
                    let tip = words.format("ESD_Role_Link_Flag_Emevd_TT", &[&value]);
                    links.push(editor(format!("emevd/search/{value}"), tip));
                }
                return links;
            }
            Role::Param(_) | Role::Item { .. } if !matches!(value, 0 | -1) && has.enable_param_editor => {
                self.param(usage).map(|param| {
                    let tip = words.format("ESD_Role_Link_Param_TT", &[&param, &value]);
                    editor(format!("param/select/-1/{param}/{value}"), tip)
                })
            }
            Role::Text(fmg) => self.text(fmg, value).map(|found| {
                let language = language_name(found.container.language);
                let (container, fmg) = (&found.container.file.name, &found.fmg.name);
                let command = format!("text/select/{language}/{container}/{fmg}/{}", found.id());
                editor(command, words.format("ESD_Role_Link_Text_TT", &[&value]))
            }),
            Role::Entity if value > 0 && value != PLAYER && has.enable_map_editor => self.map().map(|map| {
                let commands = vec![format!("map/load/{map}"), format!("map/idselect/any/{map}/{value}")];
                let tip = words.format("ESD_Role_Link_Entity_TT", &[&value, &map]);
                RoleLink { to: LinkTo::Editor { commands }, tip }
            }),
            Role::Machine if self.has_machine(value) => Some(RoleLink {
                to: LinkTo::Machine { machine: value.to_string() },
                tip: words.get("ESD_Properties_Go_To_Machine_TT").to_owned(),
            }),
            _ => None,
        };
        link.into_iter().collect()
    }

    /// The map that a binder of talk scripts belongs to: `m10_00_00_00` for `m10_00_00_00.talkesdbnd`.
    fn map(&self) -> Option<&'a str> {
        let map = self.container.get(..12)?;
        let is_map = map.bytes().enumerate().all(|(index, byte)| match index {
            0 => byte == b'm',
            3 | 6 | 9 => byte == b'_',
            _ => byte.is_ascii_digit(),
        });
        is_map.then_some(map)
    }

    /// The short name that follows an ID in the blocks.
    pub fn id_name(&self, usage: &Usage) -> Option<String> {
        let value = usage.value;
        let name = match usage.role {
            Role::EventFlag if value > 0 => {
                self.model.aliases.name(AliasType::EventFlags, &value.to_string()).map(ToOwned::to_owned)
            }
            Role::Param(_) | Role::Item { .. } if !matches!(value, 0 | -1) => {
                self.row_name(self.param(usage)?, value).map(ToOwned::to_owned)
            }
            Role::Text(fmg) => self.text(fmg, value).and_then(|found| Some(found.text()?.to_owned())),
            Role::Machine => self.machine_name(value).map(ToOwned::to_owned),
            _ => None,
        };
        name.filter(|name| !name.is_empty()).map(|name| shortened(&name, 40))
    }
}

/// One line of at most `most` characters.
pub(super) fn shortened(text: &str, most: usize) -> String {
    let line = text.replace('\r', "").replace('\n', " ");
    match line.chars().count() > most {
        true => line.chars().take(most - 3).chain("...".chars()).collect(),
        false => line,
    }
}
