//! Importing exported texts into the selected container (`FmgImporter.cs`, `TextImportPlan.cs`): what it would do, and doing it.

use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::Arc;

use sb_contract::{AppError, Part, Project, Registry, Result, TaskContext};
use sb_settings::{ExportType, FmgImportType, ImportBehavior, Localization};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::export::{selected, Selected};
use super::stored_files::read_file;
use super::{change, platform, words};
use crate::text_core::{
    read_stored, slots_of, FmgDoc, NewEntry, StoredFmgContainer, StoredFmgWrapper, TextAssets, TextBanks,
};
use crate::ui::{OfView, TextViews};

pub(super) fn register(r: &mut Registry) {
    r.task("text/import/load", |cx, args: LoadTexts| load(&cx, args));
    r.query("text/import/plan", |project, args: OfView| {
        find(project, args.view).map(|source| Ok(Plan::of(project, args.view, source)?.shown(source))).transpose()
    });
    r.edit("text/import/apply", apply);
    r.edit("text/import/clear", |project, args: OfView| {
        forget(project, args.view);
        Ok(())
    });
}

#[derive(Debug, Clone, Deserialize, TS)]
#[serde(tag = "kind")]
#[ts(rename = "TextImportFrom")]
pub enum From {
    Clipboard,
    File { path: String },
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "LoadTextImport")]
pub struct LoadTexts {
    pub view: u32,
    pub from: From,
    /// Into the container, the selected file, or that file and those that belong to it.
    pub scope: FmgImportType,
    /// Whether entries that are there get the texts of the import, or only missing ones are added.
    pub mode: ImportBehavior,
}

/// What was read for a view and isn't imported yet.
struct Source {
    id: u32,
    stored: Arc<StoredFmgContainer>,
    scope: FmgImportType,
    mode: ImportBehavior,
}

#[derive(Default)]
pub(super) struct Sources(HashMap<u32, Source>);

impl Part for Sources {}

pub(super) fn forget(project: &mut Project, view: u32) {
    project.parts.get_or_default::<Sources>().0.remove(&view);
}

fn find(project: &Project, view: u32) -> Option<&Source> {
    project.parts.get::<Sources>().ok()?.0.get(&view)
}

/// What an import would do.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct TextImportPlan {
    /// For `text/import/apply`.
    pub id: u32,
    pub name: String,
    /// The container that it goes to.
    pub target: String,
    pub scope: FmgImportType,
    pub mode: ImportBehavior,
    /// The container that the texts are from, when that is another one. They can be imported all the same.
    pub other_source: Option<String>,
    pub added: usize,
    pub changed: usize,
    /// Entries with another text that are left as they are.
    pub kept: usize,
    pub identical: usize,
    pub files: Vec<TextImportFile>,
    /// Files of the import that have no place in the container or the selection.
    pub unmatched: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
pub struct TextImportFile {
    /// `WeaponName.fmg [11]`
    pub label: String,
    pub added: usize,
    pub changed: usize,
    pub kept: usize,
    pub identical: usize,
    /// The first ones of those that aren't identical.
    pub rows: Vec<TextImportRow>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
pub enum TextImportKind {
    Added,
    Changed,
    Kept,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
pub struct TextImportRow {
    pub kind: TextImportKind,
    pub id: i32,
    pub old: Option<String>,
    pub new: Option<String>,
}

/// So many rows are given of each file.
const MOST_ROWS: usize = 200;

struct FilePlan<'a> {
    fmg: &'a FmgDoc,
    added: Vec<(i32, &'a Option<String>)>,
    changed: Vec<(usize, &'a Option<String>)>,
    kept: Vec<(usize, &'a Option<String>)>,
    identical: usize,
}

struct Plan<'a> {
    target: String,
    files: Vec<FilePlan<'a>>,
    unmatched: Vec<&'a StoredFmgWrapper>,
}

fn has_entries(stored: &&StoredFmgWrapper) -> bool {
    stored.fmg.as_ref().is_some_and(|fmg| fmg.entries.is_some())
}

impl<'a> Plan<'a> {
    /// `BuildPlan`. A stored file goes to the one with its ID and, if it has one, its name.
    fn of(project: &'a Project, view: u32, source: &'a Source) -> Result<Self> {
        let scope = match source.scope {
            FmgImportType::Container => ExportType::Container,
            // The entries of an export needn't be those that are selected
            _ => ExportType::FMG,
        };
        let Selected { container, fmg, .. } = selected(project, view, scope)?.map_err(AppError::refused)?;
        let (banks, assets) = (project.parts.get::<TextBanks>()?, project.parts.get::<TextAssets>()?);
        let mut targets: Vec<&FmgDoc> = fmg.map_or_else(|| container.fmgs().iter().collect(), |fmg| vec![fmg]);
        if let Some(fmg) = fmg.filter(|_| source.scope == FmgImportType::FMG_Entries) {
            let others = slots_of(banks, assets, fmg).unwrap_or_default().into_iter().map(|(_, other)| other);
            targets.extend(others.filter(|other| other.id != fmg.id));
        }
        let stored: Vec<_> = source.stored.fmg_wrappers.iter().flatten().filter(has_entries).collect();
        let mut matched = HashSet::new();
        let mut files = Vec::new();
        for fmg in targets {
            // Of several with an ID the first one counts
            let Some(at) = stored.iter().position(|stored| stored.id == fmg.fmg_id) else { continue };
            if stored[at].name.as_ref().is_some_and(|name| !name.is_empty() && *name != fmg.name) {
                continue;
            }
            matched.insert(at);
            files.push(FilePlan::of(fmg, stored[at], source.mode));
        }
        let unmatched = stored.iter().enumerate().filter(|(at, _)| !matched.contains(at)).map(|(_, stored)| *stored);
        Ok(Self { target: container.file.name.to_string(), files, unmatched: unmatched.collect() })
    }

    fn shown(&self, source: &Source) -> TextImportPlan {
        let other_source = source.stored.source_container.clone();
        let sum = |count: fn(&FilePlan) -> usize| self.files.iter().map(count).sum();
        TextImportPlan {
            id: source.id,
            name: source.stored.name.clone().unwrap_or_default(),
            target: self.target.clone(),
            scope: source.scope,
            mode: source.mode,
            other_source: other_source.filter(|name| !name.is_empty() && *name != self.target),
            added: sum(|file| file.added.len()),
            changed: sum(|file| file.changed.len()),
            kept: sum(|file| file.kept.len()),
            identical: sum(|file| file.identical),
            files: self.files.iter().map(FilePlan::shown).collect(),
            unmatched: self
                .unmatched
                .iter()
                .map(|stored| format!("{} [{}]", stored.name.as_deref().unwrap_or_default(), stored.id))
                .collect(),
        }
    }
}

impl<'a> FilePlan<'a> {
    /// `PlanFmg`. Of several entries with an ID the first one counts, in the export and in the file.
    fn of(fmg: &'a FmgDoc, stored: &'a StoredFmgWrapper, mode: ImportBehavior) -> Self {
        let mut plan = Self { fmg, added: Vec::new(), changed: Vec::new(), kept: Vec::new(), identical: 0 };
        let mut seen = HashSet::new();
        for entry in stored.fmg.iter().filter_map(|fmg| fmg.entries.as_ref()).flatten() {
            if !seen.insert(entry.id) {
                continue;
            }
            match fmg.first_with_id(entry.id) {
                None => plan.added.push((entry.id, &entry.text)),
                Some(index) if fmg.entries()[index].text == entry.text => plan.identical += 1,
                Some(index) if mode == ImportBehavior::Append => plan.kept.push((index, &entry.text)),
                Some(index) => plan.changed.push((index, &entry.text)),
            }
        }
        plan
    }

    fn shown(&self) -> TextImportFile {
        let added = self.added.iter().map(|(id, text)| TextImportRow {
            kind: TextImportKind::Added,
            id: *id,
            old: None,
            new: (*text).clone(),
        });
        let there = |kind: TextImportKind| {
            move |(index, text): &(usize, &Option<String>)| {
                let own = &self.fmg.entries()[*index];
                TextImportRow { kind, id: own.id, old: own.text.clone(), new: (*text).clone() }
            }
        };
        let changed = self.changed.iter().map(there(TextImportKind::Changed));
        let kept = self.kept.iter().map(there(TextImportKind::Kept));
        TextImportFile {
            label: format!("{} [{}]", self.fmg.name, self.fmg.fmg_id),
            added: self.added.len(),
            changed: self.changed.len(),
            kept: self.kept.len(),
            identical: self.identical,
            rows: added.chain(changed).chain(kept).take(MOST_ROWS).collect(),
        }
    }
}

fn load(cx: &TaskContext, args: LoadTexts) -> Result<TextImportPlan> {
    let words = cx.shared().get::<Localization>();
    let stored = match &args.from {
        From::Clipboard => {
            let text = platform(cx)?.read_clipboard()?;
            if text.trim().is_empty() {
                return Err(AppError::refused(words.get("TEXT_Importer_Clipboard_Empty")));
            }
            let stored = read_stored(text.as_bytes()).ok().filter(|stored| stored.fmg_wrappers.is_some());
            let mut stored =
                stored.ok_or_else(|| AppError::refused(words.get("TEXT_Importer_Clipboard_Not_Export")))?;
            if stored.name.as_deref().unwrap_or_default().is_empty() {
                stored.name = Some(words.get("TEXT_Importer_Clipboard_Name").to_owned());
            }
            stored
        }
        From::File { path } => {
            let failed = |error: AppError| AppError {
                message: format!("{} {}", words.format("TEXT_Importer_File_Not_Read", &[path]), error.message),
                ..error
            };
            let stored = read_file(Path::new(path)).map_err(failed)?;
            stored.ok_or_else(|| AppError::refused(words.format("TEXT_Importer_File_Not_Export", &[path])))?
        }
    };
    let stored = Arc::new(stored);
    cx.edit(|project| {
        // The view can have been closed meanwhile
        project.parts.get::<TextViews>()?.get(args.view)?;
        let source = Source { id: project.new_id(), stored, scope: args.scope, mode: args.mode };
        let plan = Plan::of(project, args.view, &source)?.shown(&source);
        project.parts.get_or_default::<Sources>().0.insert(args.view, source);
        Ok(plan)
    })
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[ts(rename = "ApplyTextImport")]
pub struct ApplyImport {
    pub view: u32,
    /// Of the plan that the user saw. It is made again, so that nothing is done to entries that have changed since.
    pub id: u32,
}

/// Gives what to say about it.
fn apply(project: &mut Project, args: ApplyImport) -> Result<String> {
    use sb_edit::Edit;
    project.take_back()?;
    let words = words(project);
    let source = find(project, args.view).filter(|source| source.id == args.id);
    let source = source.ok_or_else(|| AppError::refused(words.get("TEXT_Importer_Replaced")))?;
    let plan = Plan::of(project, args.view, source)?;
    let name = source.stored.name.clone().unwrap_or_default();
    if plan.files.is_empty() {
        return Err(AppError::refused(words.format("TEXT_Importer_No_Matching_FMG", &[&name])));
    }
    if let Some(other) =
        source.stored.source_container.as_ref().filter(|other| !other.is_empty() && **other != plan.target)
    {
        tracing::warn!("{}", words.format("TEXT_Importer_Container_Mismatch", &[&name, other, &plan.target]));
    }
    let (mut new, mut texts) = (Vec::new(), Vec::new());
    for FilePlan { fmg, added, changed, .. } in &plan.files {
        new.extend(added.iter().map(|(id, text)| NewEntry { fmg: fmg.id, id: *id, text: (*text).clone() }));
        texts.extend(changed.iter().map(|(index, text)| (fmg.uids()[*index], (*text).clone())));
    }
    let (added, changed) = change(project, args.view, words.get("TEXT_DataTransfer_Tab_Import"), new, texts)?;
    let message = words.format("TEXT_Importer_Import_Result", &[&name, &added, &changed]);
    tracing::info!("{message}");
    forget(project, args.view);
    Ok(message)
}
