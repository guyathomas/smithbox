//! What a page or an MCP tool reads and edits. Which container, FMG and entries a view shows, and what is selected, is up to
//! the package `script-text-ui`; here every edit names its entries.

use sb_contract::{Action, Changes, DocId, HistoryId, Project, Registry, Result, TaskContext, VanillaStatus};
use sb_edit::Edit;
use sb_project::project_model::ProjectModel;
use sb_settings::Settings;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::diff::{container_status, is_compared};
use super::groups::check_new_id;
use super::loading::EDITOR;
use super::*;

pub(super) fn register(r: &mut Registry) {
    r.query("text/containers", containers);
    r.query("text/container", container);
    r.query("text/entries", entries);
    r.query("text/deleted", deleted);
    r.query("text/entry", entry);
    r.query("text/find", find);
    r.edit("text/entry/set-text", set_text);
    r.edit("text/entry/set-id", set_id);
    r.edit("text/entry/add", add);
    r.edit("text/entry/duplicate", duplicate);
    r.edit("text/entry/delete", delete);
    r.task("text/read", |cx: TaskContext, args: OfContainers| read_containers(&cx, &args.containers));
    r.task("text/preload", |cx: TaskContext, (): ()| preload(&cx));
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[ts(rename = "OfTextContainer")]
pub struct OfContainer {
    pub container: u32,
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "OfTextContainers")]
pub struct OfContainers {
    pub containers: Vec<u32>,
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[ts(rename = "OfFmg")]
pub struct OfFmg {
    pub fmg: DocId,
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[ts(rename = "OfTextEntry")]
pub struct OfEntry {
    pub entry: u32,
}

/// All containers of the project. There are no `docs`, so that a page asks again after any change: reading a container opens
/// documents that the last answer couldn't name.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct TextContainers {
    pub version: u32,
    /// The language that links lead to, as in `language` of a container.
    pub primary_language: String,
    /// By language, then by name.
    pub containers: Vec<TextContainerInfo>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct TextContainerInfo {
    pub container: u32,
    pub path: String,
    /// The file's, without the extensions: `item_dlc02`.
    pub name: String,
    /// `Item - DLC 2`. In Dark Souls II what the file is about.
    pub display_name: String,
    /// `TraditionalChinese`
    pub language: String,
    /// In the user's language.
    pub language_name: String,
    /// Dark Souls II: the list has a level more there.
    pub folder: Option<TextFolder>,
    /// The game has it only for older versions.
    pub unused: bool,
    /// Whether its FMGs are here. If not, `text/read` reads them.
    pub read: bool,
    /// Why it couldn't be read.
    pub problem: Option<String>,
    pub fmg_count: usize,
    pub unsaved: bool,
    pub vanilla: VanillaStatus,
}

/// A container with its FMGs, in the order of the file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
pub struct TextContainer {
    pub version: u32,
    /// Null as long as it isn't read, when any change can be the one that does it.
    pub docs: Option<Vec<DocId>>,
    pub info: TextContainerInfo,
    pub fmgs: Vec<FmgInfo>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct FmgInfo {
    pub fmg: DocId,
    /// In the container; -1 for a file of its own.
    pub id: i32,
    /// `WeaponName.fmg`
    pub name: String,
    /// What people call it. Null when the program doesn't know it.
    pub display_name: Option<String>,
    /// `Title_Weapons_DLC1`, as paramdefs name it. Empty when the program doesn't know it.
    pub internal_name: String,
    pub group: FmgGroup,
    pub part: GamePart,
    /// Whether its entries belong to some of other FMGs (`Text Entry Groups.json`).
    pub grouped: bool,
    pub entry_count: usize,
    pub unsaved: bool,
    pub vanilla: VanillaStatus,
}

/// Some of the entries of an FMG.
#[derive(Debug, Clone, Copy, Deserialize, TS)]
pub struct EntryWindow {
    pub fmg: DocId,
    pub first: usize,
    /// At most 1000 come at once.
    pub count: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
pub struct TextEntries {
    pub version: u32,
    pub docs: Vec<DocId>,
    /// Of the whole FMG.
    pub total: usize,
    pub first: usize,
    pub entries: Vec<TextEntry>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
pub struct TextEntry {
    /// Stays the same whatever happens to the entry.
    pub entry: u32,
    pub id: i32,
    /// Null is an entry without a text, which isn't the same as an empty one.
    pub text: Option<String>,
    pub vanilla: VanillaStatus,
}

/// An entry of the game that the project doesn't have any more.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
pub struct DeletedEntry {
    pub id: i32,
    pub text: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
pub struct DeletedEntries {
    pub version: u32,
    pub docs: Vec<DocId>,
    pub entries: Vec<DeletedEntry>,
}

/// An entry with everything around it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct TextEntryDetails {
    pub version: u32,
    pub docs: Vec<DocId>,
    pub container: u32,
    pub fmg: DocId,
    pub entry: TextEntry,
    /// The game's text for the ID. Null when it has no such entry, or it has no text there, which `vanilla` of the entry tells.
    pub vanilla_text: Option<String>,
    /// The entries with the same ID that belong to it, itself included. Empty when its FMG is in no group.
    pub group: Vec<TextSlot>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct TextSlot {
    pub fmg: DocId,
    /// `Title`, `Summary`
    pub meaning: String,
    /// The same in the user's language.
    pub label: String,
    /// Null when the FMG has no entry with the ID.
    pub entry: Option<TextEntry>,
}

#[derive(Debug, Clone, Deserialize, TS)]
pub struct FindText {
    /// `Title_Weapons`; in Dark Souls II the name of a file.
    pub role: String,
    pub id: i32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "FoundTextEntry")]
pub struct Found {
    pub container: u32,
    pub path: String,
    pub fmg: DocId,
    pub entry: u32,
    pub id: i32,
    pub text: Option<String>,
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "SetEntryTexts")]
pub struct SetTextArgs {
    pub view: u32,
    /// All of them are one step to undo. Of several for one entry the last one counts. Those that change nothing are left out.
    pub changes: Vec<TextChange>,
}

#[derive(Debug, Clone, Deserialize, TS)]
pub struct TextChange {
    pub entry: u32,
    pub text: Option<String>,
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[ts(rename = "SetEntryId")]
pub struct SetIdArgs {
    pub view: u32,
    pub entry: u32,
    pub id: i32,
    /// Whether the other entries of its group get the ID too. Null for what the user has set.
    pub grouped: Option<bool>,
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "AddTextEntries")]
pub struct AddArgs {
    pub view: u32,
    pub entries: Vec<AddedEntry>,
}

#[derive(Debug, Clone, Deserialize, TS)]
pub struct AddedEntry {
    pub fmg: DocId,
    pub id: i32,
    pub text: Option<String>,
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "DuplicateTextEntries")]
pub struct DuplicateArgs {
    pub view: u32,
    pub entries: Vec<EntryCopy>,
    /// Whether the other entries of their groups are copied too. Null for what the user has set.
    pub grouped: Option<bool>,
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
pub struct EntryCopy {
    pub entry: u32,
    /// Null for the next one that is free.
    pub id: Option<i32>,
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "DeleteTextEntries")]
pub struct DeleteArgs {
    pub view: u32,
    pub entries: Vec<u32>,
    /// Whether the other entries of their groups go too. Null for what the user has set.
    pub grouped: Option<bool>,
}

/// The most entries that one answer has.
const MOST_ENTRIES: usize = 1000;

fn containers(project: &Project, (): ()) -> Result<TextContainers> {
    let banks = project.parts.get::<TextBanks>()?;
    let containers = banks.primary.containers().iter().map(|container| container_info(project, container));
    Ok(TextContainers {
        version: project.version(),
        primary_language: language_name(primary_language_of(project)?).to_owned(),
        containers: containers.collect::<Result<_>>()?,
    })
}

/// Dark Souls II: what a file is about. C# has no names for them and shows "Unknown".
fn file_name(assets: &TextAssets, container: &Container) -> Option<String> {
    assets.file_descriptor(container.folder?, &container.file.name)?.display_name.clone()
}

pub(crate) fn container_info(project: &Project, container: &Container) -> Result<TextContainerInfo> {
    let game = project.parts.get::<ProjectModel>()?.descriptor.project_type;
    let assets = project.parts.get::<TextAssets>()?;
    let hides_unused = project.shared.get::<Settings>().text_editor.TextEditor_Container_List_Hide_Unused_Containers;
    let of_file = file_name(assets, container);
    let documents = project.documents();
    Ok(TextContainerInfo {
        container: container.id,
        path: container.file.path.as_str().to_owned(),
        name: container.file.name.to_string(),
        display_name: of_file.unwrap_or_else(|| display_name(game, &container.file.name, !hides_unused)),
        language: language_name(container.language).to_owned(),
        language_name: words(project).get(language_key(container.language)).to_owned(),
        folder: container.folder,
        unused: is_unused(game, &container.file.name),
        read: container.is_read(),
        problem: container.problem().map(|problem| problem.message.clone()),
        fmg_count: container.fmgs().len(),
        unsaved: container.fmgs().iter().any(|fmg| documents.is_unsaved(fmg.id)),
        vanilla: container_status(project, container)?,
    })
}

fn container(project: &Project, args: OfContainer) -> Result<TextContainer> {
    let banks = project.parts.get::<TextBanks>()?;
    let container = banks.primary.container(args.container).ok_or_else(gone)?;
    Ok(TextContainer {
        version: project.version(),
        docs: container.is_read().then(|| container.fmgs().iter().map(|fmg| fmg.id).collect()),
        info: container_info(project, container)?,
        fmgs: container.fmgs().iter().map(|fmg| fmg_info(project, container, fmg)).collect::<Result<_>>()?,
    })
}

pub(crate) fn fmg_info(project: &Project, container: &Container, fmg: &FmgDoc) -> Result<FmgInfo> {
    let (banks, assets) = (project.parts.get::<TextBanks>()?, project.parts.get::<TextAssets>()?);
    let display_name = fmg.naming.display().map(ToOwned::to_owned);
    Ok(FmgInfo {
        fmg: fmg.id,
        id: fmg.fmg_id,
        name: fmg.name.clone(),
        display_name: display_name.or_else(|| file_name(assets, container)),
        internal_name: fmg.internal_name().to_owned(),
        group: fmg.naming.group(),
        part: fmg.naming.part(),
        grouped: assets.group_of(fmg.fmg_id).is_some(),
        entry_count: fmg.entries().len(),
        unsaved: project.documents().is_unsaved(fmg.id),
        vanilla: if is_compared(project) { banks.fmg_status(fmg.id) } else { VanillaStatus::None },
    })
}

/// An FMG of the project.
fn fmg_of(project: &Project, fmg: DocId) -> Result<&FmgDoc> {
    let doc = project.parts.get::<TextBanks>()?.doc(fmg);
    doc.filter(|doc| project.documents().is_open(doc.id)).ok_or_else(gone)
}

fn entry_info(project: &Project, banks: &TextBanks, fmg: &FmgDoc, index: usize) -> TextEntry {
    let (entry, uid) = (&fmg.entries()[index], fmg.uids()[index]);
    let vanilla = if is_compared(project) { banks.entry_status(uid) } else { VanillaStatus::None };
    TextEntry { entry: uid, id: entry.id, text: entry.text.clone(), vanilla }
}

fn entries(project: &Project, args: EntryWindow) -> Result<TextEntries> {
    let (banks, fmg) = (project.parts.get::<TextBanks>()?, fmg_of(project, args.fmg)?);
    let total = fmg.entries().len();
    let first = args.first.min(total);
    let last = first.saturating_add(args.count.min(MOST_ENTRIES)).min(total);
    Ok(TextEntries {
        version: project.version(),
        docs: vec![fmg.id],
        total,
        first,
        entries: (first..last).map(|index| entry_info(project, banks, fmg, index)).collect(),
    })
}

fn deleted(project: &Project, args: OfFmg) -> Result<DeletedEntries> {
    let (banks, fmg) = (project.parts.get::<TextBanks>()?, fmg_of(project, args.fmg)?);
    let diff = banks.diff(fmg.id).filter(|_| is_compared(project));
    let deleted = diff.iter().flat_map(|diff| &diff.deleted).filter_map(|entry| {
        let (vanilla, index) = banks.find(*entry)?;
        let entry = &vanilla.entries()[index];
        Some(DeletedEntry { id: entry.id, text: entry.text.clone() })
    });
    Ok(DeletedEntries { version: project.version(), docs: vec![fmg.id], entries: deleted.collect() })
}

fn entry(project: &Project, args: OfEntry) -> Result<TextEntryDetails> {
    let (banks, assets) = (project.parts.get::<TextBanks>()?, project.parts.get::<TextAssets>()?);
    let (fmg, index) = banks.find(args.entry).ok_or_else(no_entry)?;
    let fmg = fmg_of(project, fmg.id)?;
    let words = words(project);
    let slot = |member: &GroupMember<'_>| TextSlot {
        fmg: member.fmg.id,
        meaning: member.slot.meaning.clone(),
        label: member.slot.label(&words),
        entry: member.index.map(|index| entry_info(project, banks, member.fmg, index)),
    };
    let group: Vec<_> = group_of(banks, assets, args.entry).iter().flatten().map(slot).collect();
    let docs = match group.is_empty() {
        true => vec![fmg.id],
        false => group.iter().map(|slot| slot.fmg).collect(),
    };
    let vanilla = banks.vanilla_entry(args.entry).filter(|_| is_compared(project));
    Ok(TextEntryDetails {
        version: project.version(),
        docs,
        container: banks.container_of(fmg.id).ok_or_else(gone)?.id,
        fmg: fmg.id,
        entry: entry_info(project, banks, fmg, index),
        vanilla_text: vanilla.and_then(|(vanilla, index)| vanilla.entries()[index].text.clone()),
        group,
    })
}

fn find(project: &Project, args: FindText) -> Result<Option<Found>> {
    // Not loaded is something else than not found
    project.parts.get::<TextBanks>()?;
    Ok(find_text(project, &args.role, args.id, 0).map(|found| Found {
        container: found.container.id,
        path: found.container.file.path.as_str().to_owned(),
        fmg: found.fmg.id,
        entry: found.entry(),
        id: found.id(),
        text: found.text().map(ToOwned::to_owned),
    }))
}

/// Null when there is nothing to do.
fn run<A: Action + 'static>(
    project: &mut Project,
    view: u32,
    action: impl FnOnce(&Project) -> Result<Option<A>>,
) -> Result<Option<Changes>> {
    // Before the action is made, or it takes a text that is only shown for the old one
    project.take_back()?;
    let Some(action) = action(project)? else { return Ok(None) };
    project.execute(HistoryId { editor: EDITOR, view }, Box::new(action)).map(Some)
}

fn set_text(project: &mut Project, args: SetTextArgs) -> Result<Option<Changes>> {
    run(project, args.view, |project| {
        let texts = args.changes.into_iter().map(|change| (change.entry, change.text)).collect();
        Ok(SetTexts::new(project, texts)?.map(|action| action.shown_in(args.view)))
    })
}

fn set_id(project: &mut Project, args: SetIdArgs) -> Result<Option<Changes>> {
    run(project, args.view, |project| {
        let entries = with_groups(project, &[args.entry], args.grouped)?;
        let ids = entries.iter().map(|entry| (*entry, args.id)).collect();
        let action = SetIds::new(project, ids)?;
        if action.is_some() {
            check_id(project, &entries, args.id, args.grouped)?;
        }
        Ok(action.map(|action| action.shown_in(args.view)))
    })
}

fn add(project: &mut Project, args: AddArgs) -> Result<Option<Changes>> {
    run(project, args.view, |project| {
        let mut new: Vec<NewEntry> = Vec::with_capacity(args.entries.len());
        let mut seen = std::collections::HashSet::new();
        for AddedEntry { fmg, id, text } in args.entries {
            check_new_id(project, fmg_of(project, fmg)?, id, !seen.insert((fmg, id)))?;
            new.push(NewEntry { fmg, id, text });
        }
        Ok(AddEntries::new(project, new)?.map(|action| action.shown_in(args.view)))
    })
}

fn duplicate(project: &mut Project, args: DuplicateArgs) -> Result<Option<Changes>> {
    run(project, args.view, |project| {
        let entries: Vec<_> = args.entries.iter().map(|copy| (copy.entry, copy.id)).collect();
        let copies = duplicates(project, &entries, args.grouped)?;
        Ok(AddEntries::copies(project, &copies)?.map(|action| action.shown_in(args.view)))
    })
}

fn delete(project: &mut Project, args: DeleteArgs) -> Result<Option<Changes>> {
    run(project, args.view, |project| {
        let entries = with_groups(project, &args.entries, args.grouped)?;
        Ok(DeleteEntries::new(project, entries)?.map(|action| action.shown_in(args.view)))
    })
}
