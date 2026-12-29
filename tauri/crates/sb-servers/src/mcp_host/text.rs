//! The part of the Text Editor (`McpTools.cs`, `McpVanillaTools.cs`).

use ed_text::text_core::{read_containers, AddEntries, Container, FmgDoc, NewEntry, SetTexts, TextBank, TextBanks};
use sb_contract::{Description, HistoryId, Project, TaskContext};
use sb_core::app_host;
use sb_edit::Edit;
use serde_json::{json, Value};

use super::editors::EditorPart;
use super::tool::{ToolCall, ToolError, ToolResult};
use super::tools::vanilla::{listed, refused};

const HISTORY: HistoryId = HistoryId { editor: "text", view: 0 };

pub(super) fn history(project: &Project) -> HistoryId {
    let view = project.parts.get::<ed_text::ui::TextViews>().map_or(0, |v| v.active());
    HistoryId { view, ..HISTORY }
}

pub(super) struct TextPart;

impl EditorPart for TextPart {
    fn name(&self) -> &'static str {
        "text"
    }

    fn id(&self) -> &'static str {
        HISTORY.editor
    }

    fn require(&self, project: &Project) -> ToolResult<()> {
        if !app_host::descriptor(project)?.enable_text_editor {
            return Err(ToolError::new("The Text Editor is not enabled for this project."));
        }
        match project.parts.get::<TextBanks>() {
            Ok(_) => Ok(()),
            Err(_) => Err(ToolError::new("The texts are not loaded. Check the Smithbox log.")),
        }
    }

    fn history(&self, project: &Project, _call: &ToolCall) -> ToolResult<HistoryId> {
        Ok(history(project))
    }

    fn words(&self) -> (&'static str, &'static str) {
        ("text", "text file(s)")
    }

    fn compare(&self, call: &ToolCall) -> ToolResult<Value> {
        let id = self.read_file(call)?;
        call.read_at(id, |project| {
            self.require(project)?;
            let banks = project.parts.get::<TextBanks>()?;
            let (container, doc) = require_fmg(banks, call)?;
            let (file, fmg) = (container.file.path.as_str(), &doc.name);
            let Some(vanilla) = vanilla_of(banks, container, doc)? else {
                let message = "The game has no such FMG.";
                return Ok(
                    json!({ "editor": "text", "file": file, "fmg": fmg, "status": "added", "message": message }),
                );
            };
            let mut answer = json!({ "editor": "text", "file": file, "fmg": fmg });
            let more = match entry_id(call)? {
                Some(id) => compare_entry(banks, doc, vanilla, id),
                None => compare_entries(banks, doc, vanilla, call.limit("limit", 2000)),
            };
            if let (Some(answer), Value::Object(more)) = (answer.as_object_mut(), more) {
                answer.extend(more);
            }
            Ok(answer)
        })
    }

    fn revert(&self, call: &ToolCall) -> ToolResult<Value> {
        let id = self.read_file(call)?;
        call.edit_at(id, |project| {
            self.require(project)?;
            project.take_back()?;
            revert(project, call)
        })
    }
}

impl TextPart {
    /// Reads the file that the call names, and the game's copy, if nobody has yet: those of other languages load after the
    /// project.
    pub(super) fn read_file(&self, call: &ToolCall) -> ToolResult<sb_contract::ProjectId> {
        let (project, unread) = call.read(|project| {
            self.require(project)?;
            let container = require_file(&project.parts.get::<TextBanks>()?.primary, call.text("file"))?;
            Ok((project.id, (!container.is_read()).then_some(container.id)))
        })?;
        if let Some(container) = unread {
            read_containers(&TaskContext::detached(call.host(), Some(project)), &[container])?;
        }
        Ok(project)
    }
}

fn is_same(a: &str, b: &str) -> bool {
    a.to_lowercase() == b.to_lowercase()
}

/// By its path or, if only one language has it, by its name with or without the extensions.
pub(super) fn require_file<'a>(bank: &'a TextBank, name: &str) -> ToolResult<&'a Container> {
    let name = name.trim().replace('\\', "/");
    if name.is_empty() {
        return Err(ToolError::new("A text file is required. Use list_text_files to see them."));
    }
    let path = |container: &'a Container| container.file.path.as_str();
    let plain = |path: &str| path.trim_start_matches('/').to_lowercase();
    if let Some(found) = bank.containers().iter().find(|container| plain(path(container)) == plain(&name)) {
        return Ok(found);
    }
    let is_called = |container: &&'a Container| {
        let file = path(container).rsplit('/').next().unwrap_or_default();
        is_same(&container.file.name, &name) || is_same(file, &name)
    };
    let found: Vec<_> = bank.containers().iter().filter(is_called).collect();
    match found[..] {
        [] => Err(ToolError::new(format!("Text file '{name}' not found. Use list_text_files to see the paths."))),
        [container] => Ok(container),
        _ => {
            let mut paths: Vec<_> = found.iter().map(|container| path(container)).collect();
            paths.sort_unstable();
            paths.truncate(12);
            let (count, paths) = (found.len(), paths.join(", "));
            Err(ToolError::new(format!(
                "'{name}' matches {count} files (one per language). Use the full path: {paths}"
            )))
        }
    }
}

/// By its ID, or its name such as `WeaponName.fmg`.
pub(super) fn require_fmg<'a>(banks: &'a TextBanks, call: &ToolCall) -> ToolResult<(&'a Container, &'a FmgDoc)> {
    let container = require_file(&banks.primary, call.text("file"))?;
    Ok((container, table(container, call.trimmed("fmg"))?))
}

pub(super) fn table<'a>(container: &'a Container, given: Option<&str>) -> ToolResult<&'a FmgDoc> {
    let path = &container.file.path;
    if container.problem().is_some() {
        return Err(ToolError::new(format!("{path} can't be read. Check the Smithbox log.")));
    }
    let Some(given) = given else {
        return Err(ToolError::new("An FMG is required (its ID or name). Use list_fmgs to see them."));
    };
    let by_id = given.parse().ok().and_then(|id| container.fmg(id));
    let found = by_id.or_else(|| container.fmgs().iter().find(|fmg| is_same(&fmg.name, given)));
    let found = found
        .ok_or_else(|| ToolError::new(format!("FMG '{given}' not found in {path}. Use list_fmgs to see them.")))?;
    Ok(found)
}

/// `None` when the game doesn't have the FMG.
fn vanilla_of<'a>(banks: &'a TextBanks, container: &Container, doc: &FmgDoc) -> ToolResult<Option<&'a FmgDoc>> {
    match banks.vanilla.twin(container, container.language) {
        Some(twin) if !twin.is_read() => {
            let path = &twin.file.path;
            Err(ToolError::new(format!("The game's {path} can't be read. Check the Smithbox log.")))
        }
        _ => Ok(banks.vanilla_doc(doc)),
    }
}

fn entry_id(call: &ToolCall) -> ToolResult<Option<i32>> {
    let Some(item) = call.trimmed("item") else { return Ok(None) };
    let given = call.text("item");
    let id = item.parse().map_err(|_| ToolError::new(format!("'{given}' is not a valid entry ID.")))?;
    Ok(Some(id))
}

/// The game's text for an entry of the project. Of several entries with an ID each has its own.
fn original<'a>(banks: &'a TextBanks, doc: &FmgDoc, index: usize) -> Option<&'a Option<String>> {
    let (vanilla, other) = banks.vanilla_entry(doc.uids()[index])?;
    Some(&vanilla.entries()[other].text)
}

/// Of several entries with the ID it is the first that was changed.
fn compare_entry(banks: &TextBanks, doc: &FmgDoc, vanilla: &FmgDoc, id: i32) -> Value {
    let text = |index: usize| &doc.entries()[index].text;
    let is_changed = |index: &usize| original(banks, doc, *index).is_some_and(|other| other != text(*index));
    let index = doc.with_id(id).find(is_changed).or_else(|| doc.first_with_id(id));
    let theirs = match index {
        Some(index) => original(banks, doc, index),
        None => vanilla.first_with_id(id).map(|index| &vanilla.entries()[index].text),
    };
    let current = index.map(text);
    let status = match (current, theirs) {
        (None, None) => "missing",
        (None, Some(_)) => "removed",
        (Some(_), None) => "added",
        (Some(current), Some(theirs)) if current == theirs => "unchanged",
        _ => "modified",
    };
    json!({ "item": id, "status": status, "current": current, "vanilla": theirs })
}

fn compare_entries(banks: &TextBanks, doc: &FmgDoc, vanilla: &FmgDoc, limit: usize) -> Value {
    let (mut added, mut modified) = (Vec::new(), Vec::new());
    for (index, entry) in doc.entries().iter().enumerate() {
        match original(banks, doc, index) {
            None => added.push(json!({ "id": entry.id, "text": short(&entry.text) })),
            Some(theirs) if *theirs != entry.text => {
                modified.push(json!({ "id": entry.id, "text": short(&entry.text), "vanilla": short(theirs) }));
            }
            Some(_) => {}
        }
    }
    let removed = vanilla.entries().iter().filter(|entry| !doc.has_id(entry.id));
    let removed: Vec<_> = removed.map(|entry| json!({ "id": entry.id, "vanilla": short(&entry.text) })).collect();
    let counts = json!({ "added": added.len(), "modified": modified.len(), "removed": removed.len() });
    json!({
        "added": listed(added, limit),
        "modified": listed(modified, limit),
        "removed": listed(removed, limit),
        "counts": counts
    })
}

/// The first 160 characters as .NET counts them, without cutting one in half.
fn short(text: &Option<String>) -> Option<String> {
    let text = text.as_deref()?;
    let mut length = 0;
    let end = text.char_indices().find(|(_, c)| {
        length += c.len_utf16();
        length > 160
    });
    Some(match end {
        Some((end, _)) => format!("{}…", &text[..end]),
        None => text.to_owned(),
    })
}

fn revert(project: &mut Project, call: &ToolCall) -> ToolResult<Value> {
    let banks = project.parts.get::<TextBanks>()?;
    let (container, doc) = require_fmg(banks, call)?;
    let Some(vanilla) = vanilla_of(banks, container, doc)? else {
        return Err(ToolError::new("The game has no such FMG; nothing to revert to."));
    };
    let only = entry_id(call)?;
    let is_meant = |id: i32| only.is_none_or(|only| only == id);

    let mut texts = Vec::new();
    for (index, entry) in doc.entries().iter().enumerate().filter(|(_, entry)| is_meant(entry.id)) {
        if let Some(theirs) = original(banks, doc, index).filter(|theirs| **theirs != entry.text) {
            texts.push((doc.uids()[index], theirs.clone()));
        }
    }
    let gone = vanilla.entries().iter().filter(|entry| is_meant(entry.id) && !doc.has_id(entry.id));
    let gone: Vec<_> = gone.map(|entry| NewEntry { fmg: doc.id, id: entry.id, text: entry.text.clone() }).collect();
    if texts.is_empty() && gone.is_empty() {
        if let Some(only) = only.filter(|id| !doc.has_id(*id)) {
            return Err(ToolError::new(format!("Neither the project nor the game has entry {only}.")));
        }
        let message = "Already as the game has it (entries the game doesn't have are left alone).";
        return Ok(json!({ "reverted": false, "message": message }));
    }

    let answer = json!({
        "reverted": true,
        "file": container.file.path.as_str(),
        "fmg": doc.name,
        "entriesReverted": texts.len(),
        "entriesRestored": gone.len()
    });
    let which = only.map_or_else(|| doc.name.clone(), |id| format!("{} entry {id}", doc.name));
    let description = Description::new(format!("AI edit: revert {which} to vanilla"));
    let history = history(project);
    let steps = |project: &mut Project| {
        if let Some(action) = SetTexts::new(project, texts)? {
            project.execute(history, Box::new(action))?;
        }
        if let Some(action) = AddEntries::new(project, gone)? {
            project.execute(history, Box::new(action))?;
        }
        Ok(())
    };
    project.group(history, description, steps).map_err(refused)?;
    Ok(answer)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_texts_are_cut_between_characters() {
        let text = |text: String| short(&Some(text)).unwrap();
        assert_eq!(short(&None), None);
        assert_eq!(text("é".repeat(160)), "é".repeat(160));
        assert_eq!(text("é".repeat(161)), format!("{}…", "é".repeat(160)));
        // Two of .NET's characters: the first would be the last one that fits
        assert_eq!(text(format!("{}💠", "a".repeat(158))), format!("{}💠", "a".repeat(158)));
        assert_eq!(text(format!("{}💠b", "a".repeat(159))), format!("{}…", "a".repeat(159)));
    }
}
