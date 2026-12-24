//! Entries that belong together: those with the same ID in the FMGs of an [`EntryGroup`](super::EntryGroup), in one
//! container (`TextEntryGroupManager.cs`). An edit of one goes to all of them, unless the user switched that off.

use std::collections::HashSet;

use sb_contract::{AppError, DocId, Project, Result};
use sb_settings::Settings;

use super::{no_entry, words, FmgDoc, GroupSlot, TextAssets, TextBanks};

/// A slot of the group that an entry is in.
#[derive(Debug, Clone, Copy)]
pub struct GroupMember<'a> {
    pub slot: &'a GroupSlot,
    pub fmg: &'a FmgDoc,
    /// Where its entry is, if it has one.
    pub index: Option<usize>,
}

impl GroupMember<'_> {
    pub fn entry(&self) -> Option<u32> {
        self.index.map(|index| self.fmg.uids()[index])
    }
}

/// Everything in the group of an entry, itself included, in the order of the slots. Those whose FMG the container doesn't
/// have are left out. `None` when its FMG is in no group.
pub fn group_of<'a>(banks: &'a TextBanks, assets: &'a TextAssets, entry: u32) -> Option<Vec<GroupMember<'a>>> {
    let (doc, index) = banks.find(entry)?;
    let id = doc.entries()[index].id;
    let member = |(slot, fmg): (&'a GroupSlot, &'a FmgDoc)| {
        // With its own ID twice in an FMG, the first one isn't the one that is meant
        let index = if fmg.id == doc.id { Some(index) } else { fmg.first_with_id(id) };
        GroupMember { slot, fmg, index }
    };
    Some(slots_of(banks, assets, doc)?.into_iter().map(member).collect())
}

/// The other entries of its group.
fn others_of(banks: &TextBanks, assets: &TextAssets, entry: u32) -> Vec<u32> {
    let group = group_of(banks, assets, entry).unwrap_or_default();
    group.iter().filter_map(GroupMember::entry).filter(|other| *other != entry).collect()
}

/// The slots of the group of an FMG, and the FMGs for them.
pub(crate) fn slots_of<'a>(
    banks: &'a TextBanks,
    assets: &'a TextAssets,
    doc: &FmgDoc,
) -> Option<Vec<(&'a GroupSlot, &'a FmgDoc)>> {
    let container = banks.container_of(doc.id)?;
    let slots = assets.group_of(doc.fmg_id)?.slots.iter();
    let fmg = |slot: &'a GroupSlot| {
        let fmg = if slot.fmg_id == doc.fmg_id { banks.doc(doc.id) } else { container.fmg(slot.fmg_id) };
        fmg.map(|fmg| (slot, fmg))
    };
    Some(slots.filter_map(fmg).collect())
}

/// Whether an edit goes to the whole group: as asked, or as the user set it (`TextEditor_Text_Entry_Enable_Grouped_Entries`).
fn is_grouped(project: &Project, wish: Option<bool>) -> bool {
    wish.unwrap_or_else(|| project.shared.get::<Settings>().text_editor.TextEditor_Text_Entry_Enable_Grouped_Entries)
}

/// These entries, each followed by the others of its group, each once. `grouped` is `None` for what the user set.
pub fn with_groups(project: &Project, entries: &[u32], grouped: Option<bool>) -> Result<Vec<u32>> {
    let (banks, assets) = (project.parts.get::<TextBanks>()?, project.parts.get::<TextAssets>()?);
    let is_grouped = is_grouped(project, grouped);
    let mut seen = HashSet::new();
    let mut all = Vec::with_capacity(entries.len());
    for entry in entries {
        let members = if is_grouped { others_of(banks, assets, *entry) } else { Vec::new() };
        all.extend(std::iter::once(*entry).chain(members).filter(|entry| seen.insert(*entry)));
    }
    Ok(all)
}

/// The FMGs that an edit of an entry can go to.
fn fmgs_of<'a>(banks: &'a TextBanks, assets: &'a TextAssets, doc: &'a FmgDoc, is_grouped: bool) -> Vec<&'a FmgDoc> {
    let group = if is_grouped { slots_of(banks, assets, doc) } else { None };
    group.map_or_else(|| vec![doc], |slots| slots.into_iter().map(|(_, fmg)| fmg).collect())
}

/// The FMGs that an edit of an entry of this one goes to, as the user set it.
pub(crate) fn group_fmgs<'a>(project: &'a Project, doc: &'a FmgDoc) -> Result<Vec<&'a FmgDoc>> {
    let (banks, assets) = (project.parts.get::<TextBanks>()?, project.parts.get::<TextAssets>()?);
    Ok(fmgs_of(banks, assets, doc, is_grouped(project, None)))
}

/// Fails when one of these entries, or another of its group, would get an ID that is taken
/// (`TextContents.ApplyIdChange`). Always `Ok` when the user allows that (`TextEditor_Text_Entry_Allow_Duplicate_ID`).
pub fn check_id(project: &Project, entries: &[u32], id: i32, grouped: Option<bool>) -> Result<()> {
    if allows_duplicates(project) {
        return Ok(());
    }
    let (banks, assets) = (project.parts.get::<TextBanks>()?, project.parts.get::<TextAssets>()?);
    let is_grouped = is_grouped(project, grouped);
    for entry in entries {
        let Some((doc, _)) = banks.find(*entry) else { continue };
        for fmg in fmgs_of(banks, assets, doc, is_grouped) {
            if fmg.with_id(id).any(|index| !entries.contains(&fmg.uids()[index])) {
                let message = words(project).format("TEXT_Contents_ID_Collision", &[&id, &fmg.name]);
                return Err(AppError::refused(message));
            }
        }
    }
    Ok(())
}

/// Fails when an FMG has a new ID already, or another new entry has it (`is_claimed`), unless the user allows that.
pub(super) fn check_new_id(project: &Project, fmg: &FmgDoc, id: i32, is_claimed: bool) -> Result<()> {
    match (is_claimed || fmg.has_id(id)) && !allows_duplicates(project) {
        true => Err(AppError::refused(words(project).format("TEXT_Creator_Entries_ID_Collision", &[&id]))),
        false => Ok(()),
    }
}

pub(crate) fn allows_duplicates(project: &Project) -> bool {
    project.shared.get::<Settings>().text_editor.TextEditor_Text_Entry_Allow_Duplicate_ID
}

/// The copies to make of entries, and of the others in their groups: which entry, and the ID of the copy
/// (`TextActionHandler.DuplicateEntries`). An entry without a wish gets the next ID that is free in all FMGs of its group and
/// that no other copy has; with `TextEditor_Text_Entry_List_Ignore_ID_Check` it keeps its own.
pub fn duplicates(project: &Project, entries: &[(u32, Option<i32>)], grouped: Option<bool>) -> Result<Vec<(u32, i32)>> {
    let (banks, assets) = (project.parts.get::<TextBanks>()?, project.parts.get::<TextAssets>()?);
    let is_grouped = is_grouped(project, grouped);
    let keeps_id = project.shared.get::<Settings>().text_editor.TextEditor_Text_Entry_List_Ignore_ID_Check;
    let mut claimed: HashSet<(DocId, i32)> = HashSet::new();
    let mut copies = Vec::with_capacity(entries.len());
    for (entry, wish) in entries {
        let (doc, index) = banks.find(*entry).ok_or_else(no_entry)?;
        let own = doc.entries()[index].id;
        let fmgs = fmgs_of(banks, assets, doc, is_grouped);
        let id = match wish {
            Some(id) => {
                for fmg in &fmgs {
                    check_new_id(project, fmg, *id, claimed.contains(&(fmg.id, *id)))?;
                }
                *id
            }
            None if keeps_id => own,
            None => {
                let is_free = |id: &i32| !fmgs.iter().any(|fmg| fmg.has_id(*id) || claimed.contains(&(fmg.id, *id)));
                let next = own.checked_add(1).and_then(|next| (next..=i32::MAX).find(is_free));
                next.ok_or_else(|| {
                    AppError::refused(words(project).format("TEXT_Creator_Entries_ID_Collision", &[&own]))
                })?
            }
        };
        claimed.extend(fmgs.iter().map(|fmg| (fmg.id, id)));
        let members = if is_grouped { others_of(banks, assets, *entry) } else { Vec::new() };
        copies.extend(std::iter::once(*entry).chain(members).map(|entry| (entry, id)));
    }
    Ok(copies)
}
