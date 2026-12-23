//! The names of files and machines (`EsdAliases.cs`): the user's, else those that Dark Souls II ships.

use ed_project::metadata_ui::save_alias;
use sb_contract::{AppError, DocId, Result, SaveReport, TaskContext};
use sb_project::project_model::{AliasType, Aliases};
use sb_settings::Localization;
use serde::Deserialize;
use ts_rs::TS;

use super::containers::no_file;
use super::{Container, EsdBank, EsdFile};

/// What the user gives a name.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, TS)]
#[serde(tag = "kind")]
pub enum Named {
    Container {
        container: DocId,
    },
    File {
        file: u32,
    },
    Machine {
        file: u32,
        /// The ID in the game, as text.
        machine: String,
    },
}

/// Saves the name in the project's aliases at once, as in C#. An empty one takes the alias away.
pub fn set_alias(cx: &TaskContext, of: &Named, name: &str) -> Result<SaveReport> {
    let (kind, key) = cx.read(|project| {
        let bank = project.parts.get::<EsdBank>()?;
        let file = |id: u32| bank.file(id).ok_or_else(no_file);
        Ok(match of {
            Named::Container { container } => (AliasType::EsdFiles, bank.container(*container)?.name.clone()),
            Named::File { file: id } => (AliasType::EsdFiles, file(*id)?.name.clone()),
            Named::Machine { file: id, machine } => {
                let machine = machine.parse().map_err(|_| AppError::invalid(format!("{machine} isn't an ID")))?;
                (AliasType::EsdMachines, file(*id)?.machine_key(machine))
            }
        })
    })?;
    let report = save_alias(cx, kind, &key, name, &[])?;
    if !report.saved.is_empty() {
        let words = cx.shared().get::<Localization>();
        let name = if name.trim().is_empty() { words.get("ESD_Alias_Removed") } else { name.trim() };
        tracing::info!("{}", words.format("ESD_Alias_Log_Updated", &[&key, &name]));
    }
    Ok(report)
}

impl Container {
    /// The name that the project or Smithbox gives it, such as that of the map.
    pub fn alias<'a>(&self, aliases: &'a Aliases) -> Option<&'a str> {
        aliases.name(AliasType::EsdFiles, &self.name)
    }
}

impl EsdFile {
    /// Every ESD has its own machine 1.
    fn machine_key(&self, machine: i64) -> String {
        format!("{}:{machine}", self.name)
    }

    pub fn alias<'a>(&self, aliases: &'a Aliases) -> Option<&'a str> {
        aliases.name(AliasType::EsdFiles, &self.name)
    }

    /// What a machine is called: its alias, else the name that the game ships for it.
    pub fn machine_name<'a>(&'a self, aliases: &'a Aliases, machine: i64) -> Option<&'a str> {
        let alias = aliases.name(AliasType::EsdMachines, &self.machine_key(machine));
        alias.or_else(|| self.names.machines.get(&machine).map(String::as_str))
    }

    /// The name that the game ships for a machine, also when it has a translated alias: that has the original in its
    /// description.
    pub fn original_machine_name<'a>(&'a self, aliases: &'a Aliases, machine: i64) -> Option<&'a str> {
        let shipped = self.names.machines.get(&machine).map(String::as_str);
        shipped.or_else(|| {
            let alias = aliases.find(AliasType::EsdMachines, &self.machine_key(machine))?;
            let is_original = alias.tags.iter().any(|tag| tag == "edd") && !alias.description.is_empty();
            is_original.then_some(&*alias.description)
        })
    }
}
