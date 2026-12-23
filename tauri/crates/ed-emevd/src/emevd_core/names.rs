//! What files and events are called (`Data/EmevdAliases.cs`): the project's aliases of maps and of events. An alias of an event is
//! for `m10_00_00_00:10002000`, as every map has events such as 0 and 50. Without one an event has the name in its `.emeld` file.

use ed_project::metadata_ui::save_alias;
use sb_contract::{AppError, Project, Result, TaskContext};
use sb_project::project_model::{AliasType, ProjectModel};
use sb_scripts::emevd::Event;
use sb_settings::Localization;

use super::data::{EmevdData, EventFile};

fn alias<'a>(project: &'a Project, of: AliasType, id: &str) -> Option<&'a str> {
    project.parts.get::<ProjectModel>().ok()?.aliases.name(of, id).filter(|name| !name.is_empty())
}

fn event_key(file: &EventFile, event: &Event) -> String {
    format!("{}:{}", file.name, event.id)
}

pub fn file_alias<'a>(project: &'a Project, file: &EventFile) -> Option<&'a str> {
    alias(project, AliasType::MapNames, &file.name)
}

pub fn event_alias<'a>(project: &'a Project, file: &EventFile, event: &Event) -> Option<&'a str> {
    alias(project, AliasType::Events, &event_key(file, event))
}

/// Its alias, or else the name that the game has for it.
pub fn event_name<'a>(project: &'a Project, file: &EventFile, event: &'a Event) -> Option<&'a str> {
    let own = || event.name.as_deref().filter(|name| !name.is_empty());
    event_alias(project, file, event).or_else(own)
}

/// Sets the alias of a file, or of one of its events, and saves it with the project's other aliases. An empty one is taken away.
pub fn set_alias(cx: &TaskContext, item: u32, name: &str) -> Result<()> {
    let (of, id) = cx.read(|project| {
        let data = EmevdData::of(project)?;
        if let Ok(file) = data.file(item) {
            return Ok((AliasType::MapNames, file.name.clone()));
        }
        let at = data.find_event(item)?;
        Ok((AliasType::Events, event_key(at.file, at.event.event())))
    })?;
    let report = save_alias(cx, of, &id, name, &[])?;
    if let Some(failed) = report.failed.into_iter().next() {
        return Err(AppError { message: format!("{}: {}", failed.name, failed.error.message), ..failed.error });
    }
    if !report.saved.is_empty() {
        let words = cx.shared().get::<Localization>();
        let name = Some(name.trim()).filter(|name| !name.is_empty());
        let name = name.unwrap_or_else(|| words.get("EMEVD_Alias_Removed"));
        tracing::info!("{}", words.format("EMEVD_Alias_Log_Updated", &[&id, &name]));
    }
    Ok(())
}
