use std::path::PathBuf;
use std::sync::Arc;

use ed_param::assets::{EnumOption, LanguageText};
use sb_contract::{Action, AppError, Changes, DocId, ErrorCode, Project, Registry, Result, TaskContext};
use sb_core::app_host::{self, log_warning};
use sb_core::filter::Filter;
use sb_edit::{wait_for_saves, Edit};
use sb_project::project_model::{AliasEntry, AliasType, Aliases, ProjectModel};
use sb_project::vfs::VfsPath;
use sb_settings::{Localization, Settings};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::actions::{Reorder, SetEntry, Splice};
use super::lists::{as_text, is_shown, Entries, Lists};
use super::model::{alias_entries, language, text, Entry, EntryField, EntryList, ListKind, Metadata, Page};
use super::saving::{check_writable, project_folder, save_base};

pub fn register(r: &mut Registry) {
    r.list("project/entry-lists", Arc::new(Lists));
    r.list("project/entries", Arc::new(Entries));

    r.edit("project/metadata", |project, page: Page| metadata(project, page));
    r.edit("project/add-entry", |project, list: DocId| {
        edit(project, list, |project, list| Ok(Some(add(project, list))))
    });
    r.edit("project/edit-entry", |project, args: EditEntry| {
        Metadata::in_place(project, |project| {
            edit(project, args.list, |project, list| {
                let item = list.items.iter().find(|item| item.id == args.id);
                let item = item.ok_or_else(|| AppError::not_found("The entry isn't there any more"))?;
                let new = item.entry.with(args.field, &args.text, &language(project))?;
                Ok(SetEntry::new(project, list, args.id, new)?.map(boxed))
            })
        })
    });
    r.edit("project/duplicate-entries", |project, args: OfSelection| {
        edit_selection(project, &args, |project, list, ids| Splice::duplicate(project, list, ids, &language(project)))
    });
    r.edit("project/delete-entries", |project, args: OfSelection| edit_selection(project, &args, Splice::delete));
    r.edit("project/move-entries", |project, args: MoveEntries| {
        let filter = Filter::parse(&args.filter, false);
        edit(project, args.list, |project, list| {
            // A selected row takes the others along
            let mut ids = vec![args.id];
            if list.is_selected(args.id) {
                ids = Metadata::of(project)?.selection(list.doc, |entry| is_shown(&filter, entry))?;
            }
            Ok(Reorder::moved(project, list, &ids, args.target, args.after)?.map(boxed))
        })
    });
    r.edit("project/sort-entries", |project, list: DocId| {
        edit(project, list, |project, list| Ok(Reorder::sorted(project, list).map(boxed)))
    });
    r.query("project/entries-text", |project, args: EntriesText| {
        let settings = project.shared.get::<Settings>();
        let settings = &settings.project;
        as_text(project, args.list, |id, name| match args.table {
            true => Some(format!("| {id} | {name} |")),
            false if settings.Project_Alias_Editor_Export_Ignore_Empty && name.is_empty() => None,
            false => Some(format!("{id}{}{name}", settings.Project_Alias_Export_Delimiter)),
        })
    });

    r.task("project/reload-aliases", |cx, args: Reload| reload(&cx, args.discard, false));
    r.task("project/regenerate-aliases", |cx, args: Reload| reload(&cx, args.discard, true));
    r.task("project/save-base", |cx, args: SaveBase| save_base(&cx, args.page, &args.folder));
}

/// What a page shows. It changes with every `view-changed` of the page and with its documents.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct MetadataPage {
    /// The project has the data for the page. The enums come with the params.
    pub is_loaded: bool,
    /// null until the user picks one.
    pub shown: Option<ShownList>,
    /// Something on the page is unsaved.
    pub is_unsaved: bool,
    /// Where the page's files are saved.
    pub folder: String,
    pub docs: Vec<DocId>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ShownList {
    pub list: DocId,
    pub name: String,
    pub count: usize,
    /// The entry that was clicked last, or that an edit or an undo has shown.
    pub active: Option<u32>,
    /// Why it can't be edited: its file is there but can't be read.
    pub protected: Option<String>,
}

#[derive(Debug, Clone, Deserialize, TS)]
pub struct EditEntry {
    pub list: DocId,
    pub id: u32,
    pub field: EntryField,
    pub text: String,
}

/// The entries that are selected and that the search box lets through.
#[derive(Debug, Clone, Deserialize, TS)]
pub struct OfSelection {
    pub list: DocId,
    pub filter: String,
}

#[derive(Debug, Clone, Deserialize, TS)]
pub struct MoveEntries {
    pub list: DocId,
    pub filter: String,
    /// The row that was dragged. The other selected ones go with it if it is one of them.
    pub id: u32,
    pub target: u32,
    /// Behind the target, not before it.
    pub after: bool,
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
pub struct EntriesText {
    pub list: DocId,
    /// As a Markdown table, for developers.
    pub table: bool,
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
pub struct Reload {
    /// Unsaved aliases may be lost. Without it nothing happens when there are some.
    pub discard: bool,
}

#[derive(Debug, Clone, Deserialize, TS)]
pub struct SaveBase {
    pub page: Page,
    /// The source of Smithbox.
    #[ts(type = "string")]
    pub folder: PathBuf,
}

fn metadata(project: &mut Project, page: Page) -> Result<MetadataPage> {
    let is_loaded = match page {
        Page::Aliases => true,
        Page::Enums => Metadata::sync_enums(project)?,
    };
    let metadata = Metadata::of(project)?;
    let shown = metadata.shown(page).map(|list| ShownList {
        list: list.doc,
        name: list.name(project),
        count: list.items.len(),
        active: list.active(),
        protected: check_writable(project, list).err().map(|error| error.message),
    });
    let project_path = &project.parts.get::<ProjectModel>()?.descriptor.project_path;
    let folder: PathBuf = [project_path.as_ref(), project_folder(project, page)?.as_str()].iter().collect();
    Ok(MetadataPage {
        is_loaded,
        shown,
        is_unsaved: metadata.lists(page).any(|list| project.documents().is_unsaved(list.doc)),
        folder: folder.display().to_string(),
        docs: metadata.lists(page).map(|list| list.doc).collect(),
    })
}

pub(super) fn boxed(action: impl Action + 'static) -> Box<dyn Action> {
    Box::new(action)
}

/// Runs an action in the history of the list's page. `None` of `make` is no step.
pub(super) fn edit(
    project: &mut Project,
    list: DocId,
    make: impl FnOnce(&Project, &EntryList) -> Result<Option<Box<dyn Action>>>,
) -> Result<Option<Changes>> {
    project.take_back()?;
    let list = Metadata::of(project)?.list(list)?;
    check_writable(project, list)?;
    let history = list.page().history();
    match make(project, list)? {
        Some(action) => project.execute(history, action).map(Some),
        None => Ok(None),
    }
}

fn edit_selection(
    project: &mut Project,
    args: &OfSelection,
    make: impl FnOnce(&Project, &EntryList, &[u32]) -> Splice,
) -> Result<Option<Changes>> {
    let filter = Filter::parse(&args.filter, false);
    edit(project, args.list, |project, list| {
        let ids = Metadata::of(project)?.selection(list.doc, |entry| is_shown(&filter, entry))?;
        let action = make(project, list, &ids);
        Ok((!action.is_empty()).then(|| boxed(action)))
    })
}

/// With the names that C# gives. They are for the user to replace, so they aren't translated.
fn add(project: &Project, list: &EntryList) -> Box<dyn Action> {
    let settings = project.shared.get::<Settings>();
    let id = "NEW_ID".to_owned();
    let (entry, at_top) = match list.kind {
        ListKind::Aliases(_) => (
            Entry::Alias(AliasEntry { id, name: "New Alias".to_owned(), ..AliasEntry::default() }),
            settings.project.Project_Alias_Editor_Add_Insert_At_Top,
        ),
        ListKind::Enum { .. } => {
            let name = LanguageText { language: language(project), text: "New Option".to_owned() };
            (
                Entry::Option(EnumOption { key: id, names: vec![name], descriptions: Vec::new() }),
                settings.project.Project_Enum_Editor_Add_Insert_At_Top,
            )
        }
    };
    boxed(Splice::add(project, list, entry, at_top))
}

/// Reads the aliases again, as the settings for their sources say. `regenerate` first removes those of the project.
fn reload(cx: &TaskContext, discard: bool, regenerate: bool) -> Result<()> {
    let mut cx = cx.clone();
    wait_for_saves(&cx)?;
    let words = cx.shared().get::<Localization>();
    let check = |project: &Project| {
        let mut lists = Metadata::of(project)?.lists(Page::Aliases);
        match lists.any(|list| project.documents().is_unsaved(list.doc)) && !discard {
            true => Err(AppError::refused(text(project, "META_Unsaved_Aliases"))),
            false => Ok(()),
        }
    };
    let model = cx.read(|project| {
        check(project)?;
        Ok(project.parts.get::<ProjectModel>()?.clone())
    })?;
    let name = &model.descriptor.project_name;
    let states = |project: &Project| -> Result<Vec<_>> {
        let docs = project.documents();
        let state = |list: &EntryList| (list.doc, docs.version(list.doc), docs.is_unsaved(list.doc));
        Ok(Metadata::of(project)?.lists(Page::Aliases).map(state).collect())
    };
    let mut read = || loop {
        let since = cx.read(states)?;
        if regenerate {
            // Without the files, the project's aliases must go from the program too, whatever comes between
            cx = cx.uncancellable();
            for alias_type in AliasType::ALL {
                let path = VfsPath::new(&format!("/.smithbox/Assets/Aliases/{}.json", alias_type.name()))?;
                match model.files.remove(&path) {
                    Err(error) if error.code != ErrorCode::NotFound => return Err(error),
                    _ => {}
                }
            }
        }
        let settings = cx.shared().get::<Settings>();
        let game = model.descriptor.project_type;
        let (aliases, warnings) = Aliases::load(&model.files, game, &settings.project, &app_host::text(cx.shared()));
        warnings.iter().for_each(log_warning);
        let entries = alias_entries(&aliases);
        let is_done = cx.uncancellable().edit(|project| {
            if !regenerate {
                check(project)?;
            }
            // Another editor may have named something meanwhile, or saved it: that isn't in what was read
            if project.is_saving() || states(project)? != since {
                return Ok(false);
            }
            Metadata::replace_aliases(project, aliases, entries).map(|()| true)
        })?;
        if is_done {
            return Ok(());
        }
        wait_for_saves(&cx)?;
    };
    match read() {
        Ok(()) => tracing::info!("{}", words.format("PROJECT_Data_Reload_Aliases_PASS", &[name])),
        Err(error) => {
            tracing::error!("{}\n{error}", words.format("PROJECT_Data_Reload_Aliases_FAIL", &[name]));
            return Err(error);
        }
    }
    Ok(())
}
