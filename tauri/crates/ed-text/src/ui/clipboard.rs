//! Copying and pasting entries (`TextEntryClipboard.cs`). What was copied is there for every view and every open project.

use std::collections::HashSet;
use std::sync::Arc;

use sb_contract::{Action, Description, DocId, Project, Registry, Result};
use sb_edit::Compound;
use sb_settings::Settings;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::selection::{project_is_idle, selected};
use super::views::TextViews;
use super::{execute, next_free, words, OfView};
use crate::text_core::{group_of, slots_of, AddEntries, FmgDoc, GroupSlot, NewEntry, SetTexts, TextAssets, TextBanks};

pub(super) fn register(r: &mut Registry) {
    r.query("text/selection/text", |project, args: OfView| text(project, args.view));
    r.edit("text/selection/copy", |project, args: OfView| copy(project, args.view));
    r.query("text/copied", |project, (): ()| Ok(project.shared.get::<Copied>().0.len()));
    r.edit("text/paste", paste);
}

#[derive(Debug, Clone, Default)]
struct Copied(Arc<Vec<CopiedEntry>>);

#[derive(Debug, Clone)]
struct CopiedEntry {
    id: i32,
    text: Option<String>,
    /// The texts of its group, by what they mean, so that they find their way into a group that has them in another order.
    group: Option<Vec<(GroupSlot, Option<String>)>>,
}

/// The selected entries as text, one in a line, as the settings want it.
fn text(project: &Project, view: u32) -> Result<String> {
    let (banks, settings) = (project.parts.get::<TextBanks>()?, project.shared.get::<Settings>());
    let settings = &settings.text_editor;
    let line = |entry: u32| {
        let (fmg, index) = banks.find(entry)?;
        let entry = &fmg.entries()[index];
        let mut text = entry.text.clone().unwrap_or_default();
        if settings.TextEditor_Text_Clipboard_Escape_New_Lines {
            text = text.replace('\n', "\\n");
        }
        Some(if settings.TextEditor_Text_Clipboard_Include_ID { format!("{} {text}", entry.id) } else { text })
    };
    let lines: Vec<_> = selected(project, view)?.into_iter().filter_map(line).collect();
    Ok(lines.join("\n"))
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
pub struct CopiedTexts {
    pub count: usize,
    /// For the clipboard of the system.
    pub text: String,
}

fn copy(project: &mut Project, view: u32) -> Result<CopiedTexts> {
    let (banks, assets) = (project.parts.get::<TextBanks>()?, project.parts.get::<TextAssets>()?);
    let is_grouped = project.shared.get::<Settings>().text_editor.TextEditor_Text_Entry_Enable_Grouped_Entries;
    let entry = |entry: u32| {
        let (fmg, index) = banks.find(entry)?;
        let own = &fmg.entries()[index];
        let group = group_of(banks, assets, entry).filter(|_| is_grouped).map(|group| {
            let text = |member: &crate::text_core::GroupMember| {
                Some((member.slot.clone(), member.fmg.entries()[member.index?].text.clone()))
            };
            group.iter().filter_map(text).collect()
        });
        Some(CopiedEntry { id: own.id, text: own.text.clone(), group })
    };
    let copied: Vec<_> = selected(project, view)?.into_iter().filter_map(entry).collect();
    let count = copied.len();
    let text = text(project, view)?;
    if count > 0 {
        project.shared.update::<Copied, _>(|clipboard| clipboard.0 = Arc::new(copied));
        tracing::info!("{}", words(project).format("TEXT_EntryClipboard_Copied", &[&count]));
    }
    Ok(CopiedTexts { count, text })
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[ts(rename = "PasteTexts")]
pub struct Paste {
    pub view: u32,
    /// Each at the next ID that is free, instead of at its own, where it takes the place of what is there.
    pub as_new: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "PastedTexts")]
pub struct Pasted {
    pub added: usize,
    pub changed: usize,
}

/// Into the file that the view shows. The texts of a group go into the files that belong to it, when it has some.
fn paste(project: &mut Project, args: Paste) -> Result<Pasted> {
    project_is_idle(project)?;
    let copied = project.shared.get::<Copied>().0.clone();
    let (banks, assets) = (project.parts.get::<TextBanks>()?, project.parts.get::<TextAssets>()?);
    let Some(own) = project.parts.get::<TextViews>()?.get(args.view)?.fmg(project)? else {
        return Ok(Pasted { added: 0, changed: 0 });
    };
    let is_grouped = project.shared.get::<Settings>().text_editor.TextEditor_Text_Entry_Enable_Grouped_Entries;
    let slots = slots_of(banks, assets, own).filter(|_| is_grouped).unwrap_or_default();

    let mut claimed: HashSet<(DocId, i32)> = HashSet::new();
    let (mut new, mut changes): (Vec<NewEntry>, Vec<(u32, Option<String>)>) = (Vec::new(), Vec::new());
    let mut shown = None;
    for entry in copied.iter() {
        let writes: Vec<(&FmgDoc, &Option<String>)> = match &entry.group {
            Some(group) if !slots.is_empty() => group
                .iter()
                .filter_map(|(from, text)| {
                    let (_, fmg) = slots.iter().find(|(slot, _)| slot.means(&from.meaning))?;
                    Some((*fmg, text))
                })
                .collect(),
            _ => vec![(own, &entry.text)],
        };
        let mut id = entry.id;
        if args.as_new && !writes.is_empty() {
            let fmgs: Vec<_> = writes.iter().map(|(fmg, _)| *fmg).collect();
            let Some(free) = next_free(&fmgs, id, |fmg, id| claimed.contains(&(fmg, id))) else { continue };
            id = free;
        }
        for (fmg, text) in writes {
            let existing = fmg.first_with_id(id);
            // One that was added for an entry before this one stays
            if !claimed.insert((fmg.id, id)) && existing.is_none() {
                continue;
            }
            match existing {
                Some(index) if fmg.entries()[index].text == *text => {}
                Some(index) => {
                    let entry = fmg.uids()[index];
                    changes.push((entry, text.clone()));
                    shown = shown.or((fmg.id == own.id).then_some(Shown::Entry(entry)));
                }
                None => {
                    shown = shown.or((fmg.id == own.id).then_some(Shown::New(new.len())));
                    new.push(NewEntry { fmg: fmg.id, id, text: text.clone() });
                }
            }
        }
    }
    let changed = changes.iter().map(|(entry, _)| *entry).collect::<HashSet<_>>().len();
    let pasted = Pasted { added: new.len(), changed };
    let changes = SetTexts::new(project, changes)?.map(|action| action.shown_in(args.view));
    let additions = AddEntries::new(project, new)?.map(|action| action.shown_in(args.view));
    let shown = shown.and_then(|shown| match shown {
        Shown::Entry(entry) => Some(entry),
        Shown::New(index) => additions.as_ref()?.entries().get(index).copied(),
    });
    match (changes, additions) {
        (Some(changes), Some(additions)) => {
            let name = words(project).format("TEXT_History_Group_Mixed", &[&(pasted.added + pasted.changed)]);
            let description = Description { name, ..changes.describe() };
            let both = Compound::new(description, vec![Box::new(changes), Box::new(additions)]);
            execute(project, args.view, Some(both))?;
        }
        (changes, additions) => {
            execute(project, args.view, changes)?;
            execute(project, args.view, additions)?;
        }
    }
    if let Some(shown) = shown {
        TextViews::reveal_entry(project, args.view, shown)?;
    }
    let words = words(project);
    match pasted {
        Pasted { added: 0, changed: 0 } => tracing::info!("{}", words.get("TEXT_EntryClipboard_Nothing_To_Paste")),
        Pasted { added, changed } => {
            tracing::info!("{}", words.format("TEXT_EntryClipboard_Pasted", &[&added, &changed]))
        }
    }
    Ok(pasted)
}

/// The first one in the file that the view shows.
#[derive(Clone, Copy)]
enum Shown {
    Entry(u32),
    New(usize),
}
