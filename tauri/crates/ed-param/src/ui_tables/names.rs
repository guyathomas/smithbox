//! The names of the groups: a document for each param whose names the user changed, and its file.

use indexmap::IndexMap;
use sb_contract::{Action, AppError, ChangedIds, Changes, Description, DocId, Part, Project, Result};
use sb_edit::{DocKey, Edit, PendingFile, UnsavedRule};
use sb_project::vfs::{VfsPath, WriteOptions};
use sb_settings::settings::json::{self, Encoder};
use sb_settings::{Localization, Settings};
use serde::Serialize;

use crate::assets::ParamAssets;
use crate::edit_core::HISTORY;

type Names = IndexMap<i32, String>;

/// The names of a param's groups, if it has some.
pub fn of<'a>(project: &'a Project, param: &str) -> Option<&'a Names> {
    project.parts.get::<ParamAssets>().ok()?.table_names.get(param)
}

/// The files of the names that were changed since the params were loaded, by param.
#[derive(Default)]
struct Files(IndexMap<String, (DocId, VfsPath)>);

impl Part for Files {}

/// The document of a param's names, once one of them was changed.
pub fn doc(project: &Project, param: &str) -> Option<DocId> {
    project.parts.get::<Files>().ok()?.0.get(param).map(|(doc, _)| *doc)
}

fn open(project: &mut Project, param: &str) -> Result<DocId> {
    if let Some(doc) = doc(project, param) {
        return Ok(doc);
    }
    // It stays that of this language when the setting is changed: its names are in the document
    let language = project.shared.get::<Settings>().param_editor.ParamEditor_Import_Language.clone();
    let name = format!("Param Table Names/{language}/{param}.json");
    let path = VfsPath::new(&format!(".smithbox/Project/{name}"))?;
    let doc = project.open_doc(DocKey::new(HISTORY.editor, name), UnsavedRule::Differs)?;
    project.parts.get_or_default::<Files>().0.insert(param.to_owned(), (doc, path));
    Ok(doc)
}

/// Closes the documents. Called with the params, because the names are read again with them.
pub fn close(project: &mut Project) -> Result<()> {
    let files = project.parts.remove::<Files>().unwrap_or_default();
    files.0.into_values().try_for_each(|(doc, _)| project.close_doc(doc).map(drop))
}

/// The files of the names that aren't saved yet. One that can't be written is reported and doesn't hold the params.
pub fn pending_files(project: &Project) -> Vec<PendingFile> {
    let Ok(files) = project.parts.get::<Files>() else { return Vec::new() };
    let unsaved = files.0.iter().filter(|(_, (doc, _))| project.documents().is_unsaved(*doc));
    let file = |(param, (doc, path)): (&String, &(DocId, VfsPath))| {
        let name = project.documents().key(*doc).map_or(path.file_name(), DocKey::name).to_owned();
        let (docs, path) = (vec![*doc], path.clone());
        match text(project, param) {
            // Without the backups that the files of the game get, like everything else in this folder
            Ok(text) => PendingFile::new(name, docs, vec![path.clone()], move |files| {
                files.files().write(&path, text.as_bytes(), &WriteOptions::NO_COPIES)
            }),
            Err(error) => PendingFile::failed(name, docs, error),
        }
    };
    unsaved.map(file).collect()
}

#[derive(Serialize)]
#[serde(rename_all = "PascalCase")]
struct NameFile<'a> {
    param: &'a str,
    entries: Vec<NameEntry<'a>>,
}

#[derive(Serialize)]
struct NameEntry<'a> {
    #[serde(rename = "ID")]
    id: i32,
    #[serde(rename = "Name")]
    name: &'a str,
}

/// All names of the param, also those that come with the app.
fn text(project: &Project, param: &str) -> Result<String> {
    let names = of(project, param).into_iter().flatten();
    let entries = names.map(|(id, name)| NameEntry { id: *id, name }).collect();
    json::to_string(&NameFile { param, entries }, Encoder::Relaxed)
}

/// Changes names of a param's groups (`TableGroupNamesChangedAction.cs`).
pub struct ChangeNames {
    param: String,
    doc: DocId,
    /// What to put for each ID, one after the other: its place among the names and its name, or nothing. Swapped with what
    /// was there.
    entries: Vec<(i32, Option<(usize, String)>)>,
    description: Description,
}

impl ChangeNames {
    /// `None` when that is its name already.
    pub fn rename(project: &mut Project, param: &str, id: i32, name: String) -> Result<Option<Self>> {
        let names = of(project, param);
        if names.and_then(|names| names.get(&id)).map_or("", String::as_str) == name {
            return Ok(None);
        }
        let place = names.map_or(0, |names| names.get_index_of(&id).unwrap_or(names.len()));
        let entries = vec![(id, Some((place, name)))];
        let words = project.shared.get::<Localization>();
        let description = Description::new(words.format("PARAM_TableWindow_Action_Rename", &[&id]));
        Ok(Some(Self { param: param.to_owned(), doc: open(project, param)?, entries, description }))
    }

    /// Gives the name of one ID to another, in its place. A name that the other has already goes, because no group has it.
    /// `None` when the first has none; then the other keeps its own.
    pub fn moved(project: &mut Project, param: &str, from: i32, to: i32) -> Result<Option<Self>> {
        let Some((place, _, name)) = of(project, param).and_then(|names| names.get_full(&from)) else {
            return Ok(None);
        };
        if name.is_empty() {
            return Ok(None);
        }
        let before = of(project, param).and_then(|names| names.get_index_of(&to)).is_some_and(|other| other < place);
        let entries = vec![(to, None), (from, None), (to, Some((place - usize::from(before), name.clone())))];
        // Only ever a part of the step that changes the ID
        Ok(Some(Self {
            param: param.to_owned(),
            doc: open(project, param)?,
            entries,
            description: Description::default(),
        }))
    }

    fn swap(&mut self, project: &mut Project) -> Result<Changes> {
        let assets = project.parts.get_mut::<ParamAssets>()?;
        let names = assets.table_names.entry(self.param.clone()).or_default();
        for (id, entry) in &mut self.entries {
            let old = names.shift_remove_full(id).map(|(place, _, name)| (place, name));
            if let Some((place, name)) = std::mem::replace(entry, old) {
                if place > names.len() {
                    return Err(AppError::internal("A name of a table group has no place"));
                }
                names.shift_insert(place, *id, name);
            }
        }
        self.entries.reverse();
        Ok(Changes { docs: vec![self.doc], ids: ChangedIds::default(), reveal: None })
    }
}

impl Action for ChangeNames {
    fn apply(&mut self, project: &mut Project, _redo: bool) -> Result<Changes> {
        self.swap(project)
    }

    fn undo(&mut self, project: &mut Project) -> Result<Changes> {
        self.swap(project)
    }

    fn describe(&self) -> Description {
        self.description.clone()
    }
}
