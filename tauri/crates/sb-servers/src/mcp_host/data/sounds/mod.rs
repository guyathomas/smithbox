//! Read the live Sound Editor, including any unsaved media replacements.
//! Files are loaded and decoded off the project lock.
mod bank;
mod catalog;
mod export;

use super::super::{
    source::{self, Group},
    Hints, Kind, Tool, ToolCall, ToolError, ToolResult,
};
use bank::get_sound_bank;
use ed_sound::backend::{self, name_of_bank, name_of_sound, BankFile, BankKind, LoadedBank, Sounds};
use export::export_sound;
use sb_contract::{AppError, Project, Registry, TaskContext};
use sb_project::project_model::{Aliases, ProjectModel};
use sb_sound::{SoundId, WwiseBank};
use serde_json::{json, Value};
use std::sync::Arc;

pub(super) fn register(r: &mut Registry) {
    Group::new("sounds", catalog::tools).when(|p| sounds(p).is_ok()).register(r);
}

fn sounds(p: &Project) -> ToolResult<&Sounds> {
    p.parts.get::<Sounds>().map_err(|_| ToolError::new("The Sound Editor is not enabled for this project."))
}

fn aliases(p: &Project) -> ToolResult<&Aliases> {
    Ok(&p.parts.get::<ProjectModel>()?.aliases)
}

fn sound_name(id: SoundId) -> String {
    format!("{}{id}", id.kind)
}

fn matches(filter: &str, texts: &[&str]) -> bool {
    filter.is_empty() || texts.iter().any(|s| s.to_lowercase().contains(filter))
}

fn list_sound_banks(c: &ToolCall) -> ToolResult<Value> {
    let filter = c.text("filter").trim().to_lowercase();
    let offset = c.integer("offset");
    let take = c.limit("limit", 1000);
    c.read(|p| {
        let aliases = aliases(p)?;
        let editor = sounds(p)?;
        let files = editor.files();
        let banks = files
            .banks
            .iter()
            .enumerate()
            .filter_map(|(index, file)| {
                let alias = name_of_bank(aliases, &file.name).filter(|a| !a.is_empty());
                matches(&filter, &[&file.name, &file.group, alias.unwrap_or_default()]).then_some((index, file, alias))
            })
            .collect::<Vec<_>>();
        let total = banks.len();
        let entries = banks
            .into_iter()
            .skip(offset.max(0) as usize)
            .take(take)
            .map(|(i, file, alias)| {
                let kind = match file.kind {
                    BankKind::Wwise => "WwiseBank",
                    BankKind::Fsb => "Fsb",
                    BankKind::FsbBinder => "FsbBinder",
                };
                json!({
                    "name":file.name,"path":file.path.as_str(),"group":file.group,
                    "language":(!file.language.is_empty()).then_some(&file.language),
                    "kind":kind,"alias":alias,"inProject":files.is_in_project(&file.path).then_some(true),
                    "sounds":editor.loaded(i).map(|bank|bank.sounds.len())
                })
            })
            .collect::<Vec<_>>();
        let middleware = if files.is_wwise() { "Wwise" } else { "Fmod" };
        Ok(json!({"middleware":middleware,"total":total,"offset":offset,"banks":entries}))
    })
}

fn search_sounds(c: &ToolCall) -> ToolResult<Value> {
    let text = c.text("text");
    if text.trim().is_empty() {
        return Err(ToolError::new("Search text is required."));
    }
    let (id, files, names) =
        c.read(|p| Ok((p.id, sounds(p)?.files().clone(), p.parts.get::<ProjectModel>()?.aliases.clone())))?;
    c.progress("Building the sound index", None);
    let check = || if c.is_cancelled() { Err(AppError::cancelled()) } else { Ok(()) };
    let found = files
        .search(&check, text, &names, c.limit("limit", 500))
        .map_err(|e| ToolError::new(format!("The sound index could not be built: {}", e.message)))?;
    c.read_at(id, |p| {
        if !Arc::ptr_eq(&files, sounds(p)?.files()) {
            return Err(ToolError::new("Sound banks changed. Run the search again."));
        }
        Ok(())
    })?;
    let entries=found.into_iter().map(|m| {
        let file=&files.banks[m.bank];
        let event_id=files.is_wwise().then(||WwiseBank::hash(&m.event)).filter(|&n|n!=0);
        json!({
            "eventName":m.event,"eventId":event_id,"sound":m.sound_id.map(sound_name),
            "bank":file.name,"bankPath":file.path.as_str(),"alias":name_of_bank(&names,&file.name).filter(|s|!s.is_empty())
        })
    }).collect::<Vec<_>>();
    Ok(json!({"text":text,"count":entries.len(),"matches":entries}))
}
