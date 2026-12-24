//! What is done with the selected entries of a view (`TextActionHandler.cs`, `TextBulkEditPopup.cs`, `TextDuplicatePopup.cs`).
//! It is always those that the list shows.

use std::collections::HashSet;

use sb_contract::{AppError, Changes, DocId, Project, Registry, Result, VanillaStatus};
use sb_core::matching::replace_ignore_case;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::listing::Listing;
use super::views::TextViews;
use super::{execute, words, OfView};
use crate::text_core::{
    allows_duplicates, duplicates, group_fmgs, is_compared, with_groups, AddEntries, DeleteEntries, NewEntry, SetTexts,
    TextBanks,
};

pub(super) fn register(r: &mut Registry) {
    r.query("text/selection/associated", |project, args: OfView| associated(project, args.view));
    r.edit("text/selection/duplicate", |project, args: OfView| duplicate(project, args.view));
    r.edit("text/selection/duplicate-by", duplicate_by);
    r.edit("text/selection/delete", |project, args: OfView| delete(project, args.view));
    r.edit("text/selection/edit", edit);
    r.edit("text/selection/revert", |project, args: OfView| revert(project, args.view));
    r.edit("text/deleted/restore", restore);
}

pub(super) fn selected(project: &Project, view: u32) -> Result<Vec<u32>> {
    project.parts.get::<TextViews>()?.get(view)?.selected(project)
}

/// How many other entries go with the selected ones, because they belong to them.
fn associated(project: &Project, view: u32) -> Result<usize> {
    let selected = selected(project, view)?;
    Ok(with_groups(project, &selected, None)?.len() - selected.len())
}

/// Each copy gets the next free ID.
fn duplicate(project: &mut Project, view: u32) -> Result<Option<Changes>> {
    project_is_idle(project)?;
    let entries: Vec<_> = selected(project, view)?.into_iter().map(|entry| (entry, None)).collect();
    let copies = duplicates(project, &entries, None)?;
    let action = AddEntries::copies(project, &copies)?.map(|action| action.shown_in(view));
    execute(project, view, action)
}

/// Before an action is made, or it takes a text that is only shown for the old one.
pub(super) fn project_is_idle(project: &mut Project) -> Result<()> {
    use sb_edit::Edit;
    project.take_back()
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[ts(rename = "DuplicateTextBy")]
pub struct DuplicateBy {
    pub view: u32,
    /// What the ID of a copy is higher by.
    pub offset: i32,
    /// How many copies of each.
    pub amount: u32,
    /// Whether the second copy gets twice the offset, and so on. Otherwise all have the same ID.
    pub adjusts: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "DuplicatedTexts")]
pub struct Duplicated {
    /// Without the entries that belong to them.
    pub count: usize,
    /// How many copies weren't made, as their ID is taken or can't be one.
    pub skipped: usize,
}

/// So that a slip of the finger doesn't fill the memory.
pub(super) const MOST_AT_ONCE: u32 = 100_000;

fn duplicate_by(project: &mut Project, args: DuplicateBy) -> Result<Duplicated> {
    project_is_idle(project)?;
    let entries = selected(project, args.view)?;
    let banks = project.parts.get::<TextBanks>()?;
    if entries.len().saturating_mul(args.amount as usize) > MOST_AT_ONCE as usize {
        return Err(too_many(project));
    }
    let allows_duplicates = allows_duplicates(project);
    let mut claimed: HashSet<(DocId, i32)> = HashSet::new();
    let (mut copies, mut count, mut skipped) = (Vec::new(), 0, 0);
    for entry in entries {
        let Some((fmg, index)) = banks.find(entry) else { continue };
        let own = fmg.entries()[index].id;
        let fmgs = group_fmgs(project, fmg)?;
        let members = with_groups(project, &[entry], None)?;
        for nth in 1..=args.amount as i64 {
            let id = i64::from(own) + i64::from(args.offset) * if args.adjusts { nth } else { 1 };
            let is_free = |id: &i32| {
                allows_duplicates || !fmgs.iter().any(|fmg| fmg.has_id(*id) || claimed.contains(&(fmg.id, *id)))
            };
            // -1 is no ID for a copy, as in C#
            let Some(id) = i32::try_from(id).ok().filter(|id| *id != -1).filter(is_free) else {
                skipped += 1;
                continue;
            };
            claimed.extend(fmgs.iter().map(|fmg| (fmg.id, id)));
            copies.extend(members.iter().map(|entry| (*entry, id)));
            count += 1;
        }
    }
    let action = AddEntries::copies(project, &copies)?.map(|action| action.shown_in(args.view));
    execute(project, args.view, action)?;
    if skipped > 0 {
        tracing::warn!("{}", words(project).format("TEXT_DuplicateModal_Skipped_Collisions", &[&skipped]));
    }
    Ok(Duplicated { count, skipped })
}

pub(super) fn too_many(project: &Project) -> AppError {
    AppError::refused(words(project).format("TEXT_Too_Many_Entries", &[&MOST_AT_ONCE]))
}

/// The one that comes to their place is selected then.
fn delete(project: &mut Project, view: u32) -> Result<Option<Changes>> {
    project_is_idle(project)?;
    let entries = selected(project, view)?;
    let shown = project.parts.get::<TextViews>()?.get(view)?;
    let first = shown.fmg(project)?.zip(entries.first()).and_then(|(fmg, entry)| fmg.index(*entry));
    let all = with_groups(project, &entries, None)?;
    let action = DeleteEntries::new(project, all)?.map(|action| action.shown_in(view));
    let changes = execute(project, view, action)?;
    if let Some(first) = first {
        TextViews::select_near(project, view, first)?;
    }
    Ok(changes)
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "EditTextSelection")]
pub struct EditSelection {
    pub view: u32,
    pub with: BulkEdit,
}

/// An entry without a text counts as an empty one.
#[derive(Debug, Clone, Deserialize, TS)]
#[serde(tag = "kind")]
#[ts(rename = "BulkTextEdit")]
pub enum BulkEdit {
    Set { text: String },
    Prefix { text: String },
    Suffix { text: String },
    Replace { find: String, with: String, ignore_case: bool },
}

impl BulkEdit {
    fn apply(&self, old: &str) -> String {
        match self {
            Self::Set { text } => text.clone(),
            Self::Prefix { text } => format!("{text}{old}"),
            Self::Suffix { text } => format!("{old}{text}"),
            Self::Replace { find, with, ignore_case: true } => replace_ignore_case(old, find, with),
            Self::Replace { find, with, .. } => old.replace(find, with),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "EditedTexts")]
pub struct Edited {
    pub changed: usize,
    pub selected: usize,
}

/// Nothing goes to the entries that belong to the selected ones.
fn edit(project: &mut Project, args: EditSelection) -> Result<Edited> {
    if matches!(&args.with, BulkEdit::Replace { find, .. } if find.is_empty()) {
        return Err(AppError::invalid(words(project).get("TEXT_BulkEdit_Find_Empty")));
    }
    project_is_idle(project)?;
    let entries = selected(project, args.view)?;
    let count = entries.len();
    let change = |old: Option<&str>| {
        let old = old.unwrap_or_default();
        Some(args.with.apply(old)).filter(|new| new != old).map(Some)
    };
    let changed = set_texts(project, args.view, entries, |project, entry| {
        let (fmg, index) = project.parts.get::<TextBanks>().ok()?.find(entry)?;
        change(fmg.entries()[index].text.as_deref())
    })?;
    tracing::info!("{}", words(project).format("TEXT_BulkEdit_Result", &[&changed, &count]));
    Ok(Edited { changed, selected: count })
}

/// Sets the texts of the entries for which there is a new one, and says how many that are.
fn set_texts(
    project: &mut Project,
    view: u32,
    entries: Vec<u32>,
    new: impl Fn(&Project, u32) -> Option<Option<String>>,
) -> Result<usize> {
    let texts: Vec<_> = entries.into_iter().filter_map(|entry| Some((entry, new(project, entry)?))).collect();
    let count = texts.len();
    let action = SetTexts::new(project, texts)?.map(|action| action.shown_in(view));
    execute(project, view, action)?;
    Ok(count)
}

fn check_compared(project: &Project) -> Result<()> {
    match is_compared(project) {
        true => Ok(()),
        false => Err(AppError::refused(words(project).get("TEXT_Vanilla_Cache_Disabled"))),
    }
}

/// Gives the selected entries the game's texts. The answer is how many changed.
fn revert(project: &mut Project, view: u32) -> Result<usize> {
    check_compared(project)?;
    project_is_idle(project)?;
    let entries = selected(project, view)?;
    let count = set_texts(project, view, entries, |project, entry| {
        let banks = project.parts.get::<TextBanks>().ok()?;
        if banks.entry_status(entry) != VanillaStatus::Modified {
            return None;
        }
        let (fmg, index) = banks.vanilla_entry(entry)?;
        Some(fmg.entries()[index].text.clone())
    })?;
    tracing::info!("{}", words(project).format("TEXT_Vanilla_Reverted", &[&count]));
    Ok(count)
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[ts(rename = "RestoreTexts")]
pub struct Restore {
    pub view: u32,
    /// Instead of the selected ones.
    pub all: bool,
}

/// Adds entries of the game again that the project doesn't have any more. The answer is how many.
fn restore(project: &mut Project, args: Restore) -> Result<usize> {
    check_compared(project)?;
    project_is_idle(project)?;
    let view = project.parts.get::<TextViews>()?.get(args.view)?;
    let Some(fmg) = view.fmg(project)? else { return Ok(0) };
    let listing = Listing::of(project, view)?;
    if !listing.is_deleted() {
        return Ok(0);
    }
    let banks = project.parts.get::<TextBanks>()?;
    let wanted = listing.deleted().iter().filter(|entry| args.all || view.is_selected(**entry));
    let entry = |entry: &u32| {
        let (vanilla, index) = banks.find(*entry)?;
        let entry = &vanilla.entries()[index];
        Some(NewEntry { fmg: fmg.id, id: entry.id, text: entry.text.clone() })
    };
    let new: Vec<_> = wanted.filter_map(entry).collect();
    let count = new.len();
    let action = AddEntries::new(project, new)?.map(|action| action.shown_in(args.view));
    execute(project, args.view, action)?;
    tracing::info!("{}", words(project).format("TEXT_Vanilla_Restored", &[&count]));
    Ok(count)
}
