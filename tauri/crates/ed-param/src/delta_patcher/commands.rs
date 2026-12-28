use std::collections::HashSet;
use std::ops::Range;
use std::sync::Arc;

use indexmap::IndexMap;
use sb_contract::event::{ViewChange, ViewChanged};
use sb_contract::list::{ListContent, ListSelection};
use sb_contract::{
    AppError, Description, DocId, Event, ListRow, ListSource, Part, Project, ProjectType, Registry, Result, TaskContext,
};
use sb_edit::Edit;
use sb_project::project_model::ProjectModel;
use sb_settings::{Localization, Settings};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::Value as Json;
use ts_rs::TS;

use super::action::ImportPatch;
use super::export::{export_param, ExportRows};
use super::files::{PatchFile, PatchFolder};
use super::import::{import_param, ImportMode, ImportOptions, ImportTarget};
use super::patch::DeltaPatch;
use super::tree::{PatchTree, Switch};
use crate::assets::ParamAssets;
use crate::bank::{version_text, Against, ParamBanks, ParamDoc};
use crate::edit_core::{is_table_param, ParamViews, HISTORY};

pub fn register(r: &mut Registry) {
    r.list("param/delta/files", Arc::new(FileList));
    r.query("param/delta/files/panel", files_panel);
    r.task("param/delta/files/read", |cx, (): ()| read_files(&cx));
    r.task("param/delta/files/rename", |cx, args: RenamePatch| {
        let (folder, name, words) = folder_and_name(&cx, args.file)?;
        folder.rename(&name, &args.name, &args.tag, &words)?;
        cx.edit(|project| {
            let patches = project.parts.get_or_default::<DeltaPatches>();
            if patches.selected.as_deref() == Some(&*name) {
                patches.selected = Some(args.name.clone());
            }
            Ok(())
        })?;
        read_files(&cx)
    });
    r.task("param/delta/files/delete", |cx, args: OfPatchFile| {
        let (folder, name, _) = folder_and_name(&cx, args.file)?;
        folder.delete(&name)?;
        read_files(&cx)
    });
    r.task("param/delta/folder", |cx, (): ()| {
        let folder = folder(&cx)?;
        std::fs::create_dir_all(folder.path())?;
        Ok(folder.path().display().to_string())
    });

    r.list("param/delta/preview", Arc::new(PreviewList));
    r.task("param/delta/preview/export", |cx, args| preview_export(&cx, &args));
    r.task("param/delta/preview/import", |cx, args: OfPatchFile| {
        let (folder, name, words) = folder_and_name(&cx, args.file)?;
        let patch = folder.read(&name, &words)?;
        show(&cx, name, patch)
    });
    r.edit("param/delta/preview/switch", |project, args: SwitchLine| {
        let preview = preview_mut(project, args.preview)?;
        let line = args.line.map(|id| preview.line(id)).transpose()?;
        preview.tree.switch(line, args.on);
        Ok(preview.tree.params_on())
    });
    r.edit("param/delta/preview/expand", |project, args: ExpandLine| {
        let preview = preview_mut(project, args.preview)?;
        let line = preview.line(args.line)?;
        preview.tree.expand(line, args.open);
        Ok(())
    });
    r.task("param/delta/preview/close", |cx, args: OfPreview| {
        let closed = cx.edit(|project| Ok(take_preview(project, args.preview)))?;
        drop(closed);
        Ok(())
    });
    r.task("param/delta/export", |cx, args| export(&cx, &args));
    r.task("param/delta/import", |cx, args| import(&cx, &args));
}

/// The patches as the tool shows them.
#[derive(Default)]
pub struct DeltaPatches {
    folder: PatchFolder,
    /// `None` until they were read.
    files: Option<Vec<(u32, PatchFile)>>,
    /// The id of the heading for each tag. They stay, so that the page can say which ones it has closed.
    headings: IndexMap<String, u32>,
    /// By name, so that it is still selected after the files were read again.
    selected: Option<String>,
    /// There is one at a time.
    preview: Option<Preview>,
    /// For the lines of the previews, one after another.
    lines: Range<u32>,
}

impl Part for DeltaPatches {}

impl DeltaPatches {
    /// With the patches of another folder, for tests.
    pub fn in_folder(folder: PatchFolder) -> Self {
        Self { folder, ..Self::default() }
    }

    fn file(&self, id: u32) -> Option<&PatchFile> {
        self.files.iter().flatten().find(|(other, _)| *other == id).map(|(_, file)| file)
    }
}

struct Preview {
    id: u32,
    /// The name of the patch, without the extension.
    name: String,
    tree: PatchTree,
    /// The id of the first line.
    first: u32,
}

impl Preview {
    fn line(&self, id: u32) -> Result<u32> {
        let line = id.checked_sub(self.first).filter(|line| *line < self.tree.count());
        line.ok_or_else(|| AppError::not_found("The preview has no such line"))
    }
}

fn words(cx: &TaskContext) -> Arc<Localization> {
    cx.shared().get::<Localization>()
}

pub(crate) fn folder(cx: &TaskContext) -> Result<PatchFolder> {
    cx.read(|project| Ok(project.parts.get::<DeltaPatches>().map(|patches| patches.folder.clone()).unwrap_or_default()))
}

// ---- The files ----

#[derive(Debug, Clone, Copy, Deserialize, TS)]
pub struct OfPatchFile {
    /// The id of its row in the list `param/delta/files`.
    pub file: u32,
}

#[derive(Debug, Clone, Deserialize, TS)]
pub struct RenamePatch {
    pub file: u32,
    pub name: String,
    pub tag: String,
}

/// What the tool shows beside the list.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct PatchesPanel {
    /// The row that is selected, if the list has it.
    pub selected: Option<u32>,
    /// How many patches of other games the list leaves out.
    pub hidden: usize,
}

/// The arguments of the list `param/delta/files`. Its cells: the text, the name, the tag, the game if it is another one,
/// and why the file can't be read.
#[derive(Debug, Clone, Default, Deserialize)]
struct FilesShown {
    /// The headings that are closed.
    closed: Vec<u32>,
}

struct FileList;

/// Whether a patch is in the list. One that can't be read always is, or the user would never know.
fn is_shown(file: &PatchFile, game: ProjectType, all: bool) -> bool {
    all || file.header.as_ref().map_or(true, |header| header.project_type == game.number())
}

fn tag(file: &PatchFile) -> &str {
    file.header.as_ref().ok().and_then(|header| header.tag.as_deref()).unwrap_or_default()
}

fn game(project: &Project) -> Result<ProjectType> {
    Ok(project.parts.get::<ProjectModel>()?.descriptor.project_type)
}

fn shows_all(project: &Project) -> bool {
    project.shared.get::<Settings>().param_editor.ParamEditor_DeltaPatcher_Import_Display_All_Entries
}

fn list_args<T: DeserializeOwned>(args: &Json) -> Result<T> {
    T::deserialize(args).map_err(|error| AppError::invalid(format!("The list was opened wrongly: {error}")))
}

impl ListSource for FileList {
    fn build(&self, project: &Project, args: &Json) -> Result<ListContent> {
        let args: FilesShown = list_args(args)?;
        let Ok(patches) = project.parts.get::<DeltaPatches>() else { return Ok(ListContent::default()) };
        let (game, all) = (game(project)?, shows_all(project));
        // Those without a tag first, the others as their first patch comes
        let mut tags: IndexMap<&str, Vec<u32>> = IndexMap::from([("", Vec::new())]);
        for (id, file) in patches.files.iter().flatten().filter(|(_, file)| is_shown(file, game, all)) {
            tags.entry(tag(file)).or_default().push(*id);
        }
        let mut rows = Vec::new();
        for (tag, files) in tags.into_iter().filter(|(_, files)| !files.is_empty()) {
            let Some(heading) = patches.headings.get(tag) else { continue };
            rows.push(*heading);
            if !args.closed.contains(heading) {
                rows.extend(files);
            }
        }
        Ok(ListContent { rows, docs: Vec::new() })
    }

    fn rows(&self, project: &Project, args: &Json, ids: &[u32]) -> Result<Vec<ListRow>> {
        let args: FilesShown = list_args(args)?;
        let words = project.shared.get::<Localization>();
        let own_game = game(project)?;
        let Ok(patches) = project.parts.get::<DeltaPatches>() else { return Ok(Vec::new()) };
        let row = |id: &u32| {
            if let Some((tag, _)) = patches.headings.iter().find(|(_, heading)| *heading == id) {
                let text = if tag.is_empty() { words.get("PARAM_DeltaPatcher_General_Folder") } else { tag };
                let open = Some(!args.closed.contains(id));
                return ListRow { heading: true, open, ..ListRow::new(*id, vec![text.to_owned()]) };
            }
            let Some(file) = patches.file(*id) else { return ListRow::gone(*id) };
            let (mut text, mut game, mut error) = (file.name.clone(), String::new(), String::new());
            match &file.header {
                Ok(header) => {
                    let unknown = || words.get("PARAM_DeltaPatcher_Unknown_Version").to_owned();
                    text = format!("{text} [{}]", version_text(header.param_version).unwrap_or_else(unknown));
                    if header.project_type != own_game.number() {
                        game = game_name(header.project_type);
                    }
                }
                Err(reason) => error = reason.clone(),
            }
            let is_selected = patches.selected.as_ref() == Some(&file.name);
            let cells = vec![text, file.name.clone(), tag(file).to_owned(), game, error];
            ListRow { selected: is_selected, active: is_selected, ..ListRow::new(*id, cells) }
        };
        Ok(ids.iter().map(row).collect())
    }

    fn select(&self, project: &mut Project, _args: &Json, selection: ListSelection) -> Result<()> {
        let Ok(patches) = project.parts.get_mut::<DeltaPatches>() else { return Ok(()) };
        let id = selection.active.or_else(|| selection.ids.first().copied());
        patches.selected = id.and_then(|id| patches.file(id)).map(|file| file.name.clone());
        let view = project.parts.get::<ParamViews>().map_or(0, ParamViews::active);
        let editor = HISTORY.editor.to_owned();
        let change = ViewChange::Selection;
        project.emit(Event::ViewChanged(ViewChanged { project: project.id, editor, view, change }));
        Ok(())
    }
}

/// As the C# program calls it. The number of a game that this program doesn't know.
fn game_name(number: i32) -> String {
    ProjectType::from_number(number).map_or_else(|| number.to_string(), |game| format!("{game:?}"))
}

fn files_panel(project: &Project, (): ()) -> Result<PatchesPanel> {
    let Ok(patches) = project.parts.get::<DeltaPatches>() else { return Ok(PatchesPanel::default()) };
    let (game, all) = (game(project)?, shows_all(project));
    let mut panel = PatchesPanel::default();
    for (id, file) in patches.files.iter().flatten() {
        match is_shown(file, game, all) {
            true if patches.selected.as_ref() == Some(&file.name) => panel.selected = Some(*id),
            true => {}
            false => panel.hidden += 1,
        }
    }
    Ok(panel)
}

fn folder_and_name(cx: &TaskContext, file: u32) -> Result<(PatchFolder, String, Arc<Localization>)> {
    let words = words(cx);
    let (folder, name) = cx.read(|project| {
        let patches = project.parts.get::<DeltaPatches>()?;
        let name = patches.file(file).map(|file| file.name.clone());
        Ok((patches.folder.clone(), name.ok_or_else(|| AppError::not_found("The list has no such patch"))?))
    })?;
    Ok((folder, name, words))
}

fn read_files(cx: &TaskContext) -> Result<()> {
    let known = cx.read(|project| {
        let patches = project.parts.get::<DeltaPatches>();
        Ok(patches.map(|patches| patches.files.iter().flatten().map(|(_, file)| file.clone()).collect::<Vec<_>>()))
    })?;
    let known = known.unwrap_or_default();
    let files = folder(cx)?.list(&known, &words(cx), |done, all| cx.progress(done, all))?;
    cx.edit(|project| {
        let (ids, headings) = (project.ids(files.len() as u32), project.ids(files.len() as u32));
        let patches = project.parts.get_or_default::<DeltaPatches>();
        for (file, id) in files.iter().zip(headings) {
            patches.headings.entry(tag(file).to_owned()).or_insert(id);
        }
        patches.files = Some(ids.zip(files).collect());
        Ok(())
    })
}

// ---- The previews ----

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, TS)]
pub enum ExportParams {
    All,
    /// The one that the view shows.
    Selected,
}

#[derive(Debug, Clone, Deserialize, TS)]
pub struct ExportPatch {
    /// Whose param and rows are the selected ones.
    pub view: u32,
    /// Of the file, without the extension.
    pub name: String,
    pub tag: String,
    pub params: ExportParams,
    pub rows: ExportRows,
    /// The user knows that there is a patch with this name.
    pub overwrite: bool,
}

/// A patch that is shown before it is written or applied.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct PatchPreview {
    pub preview: u32,
    pub name: String,
    pub game: String,
    /// Of the params, as a number.
    pub version: String,
    /// How many it has.
    pub params: usize,
    /// It is for another game than the project's.
    pub is_foreign: bool,
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
pub struct OfPreview {
    pub preview: u32,
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
pub struct SwitchLine {
    pub preview: u32,
    /// The id of its row in the list `param/delta/preview`. Null for everything.
    pub line: Option<u32>,
    pub on: bool,
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
pub struct ExpandLine {
    pub preview: u32,
    pub line: u32,
    pub open: bool,
}

/// The lines of a patch, with [`OfPreview`] as arguments. Their cells: the text; `on`, `off`, `mixed`, or nothing without a
/// switch; and `group` for one that is applied as a whole.
struct PreviewList;

fn preview(project: &Project, id: u32) -> Result<&Preview> {
    let patches = project.parts.get::<DeltaPatches>()?;
    patches.preview.as_ref().filter(|preview| preview.id == id).ok_or_else(closed)
}

fn preview_mut(project: &mut Project, id: u32) -> Result<&mut Preview> {
    let patches = project.parts.get_mut::<DeltaPatches>()?;
    patches.preview.as_mut().filter(|preview| preview.id == id).ok_or_else(closed)
}

fn closed() -> AppError {
    AppError::not_found("The preview was closed")
}

impl ListSource for PreviewList {
    fn build(&self, project: &Project, args: &Json) -> Result<ListContent> {
        let preview = preview(project, list_args::<OfPreview>(args)?.preview)?;
        let rows = preview.tree.shown().into_iter().map(|line| preview.first + line).collect();
        Ok(ListContent { rows, docs: Vec::new() })
    }

    fn rows(&self, project: &Project, args: &Json, ids: &[u32]) -> Result<Vec<ListRow>> {
        let preview = preview(project, list_args::<OfPreview>(args)?.preview)?;
        let words = project.shared.get::<Localization>();
        let row = |id: &u32| {
            let line = preview.line(*id).ok().and_then(|line| preview.tree.line(line, &words));
            let Some(line) = line else { return ListRow::gone(*id) };
            let switch = match line.switch {
                None => "",
                Some(Switch::Off) => "off",
                Some(Switch::On) => "on",
                Some(Switch::Mixed) => "mixed",
            };
            let kind = if line.is_group { "group" } else { "" };
            let cells = vec![line.text, switch.to_owned(), kind.to_owned()];
            ListRow { depth: line.depth, open: line.open, ..ListRow::new(*id, cells) }
        };
        Ok(ids.iter().map(row).collect())
    }
}

/// Takes the place of an earlier preview.
fn show(cx: &TaskContext, name: String, patch: DeltaPatch) -> Result<PatchPreview> {
    let (id, own_game) = cx.read(|project| Ok((project.new_id(), game(project)?)))?;
    let info = PatchPreview {
        preview: id,
        name: name.clone(),
        game: game_name(patch.project_type),
        version: patch.param_version.to_string(),
        params: patch.params.len(),
        is_foreign: patch.project_type != own_game.number(),
    };
    let tree = PatchTree::new(Arc::new(patch));
    let earlier = cx.edit(|project| {
        let mut lines = project.parts.get_or_default::<DeltaPatches>().lines.clone();
        if (lines.len() as u32) < tree.count() {
            // In steps, so that a project doesn't run out of ids however often a patch is shown
            lines = project.ids(tree.count().next_power_of_two());
        }
        let patches = project.parts.get_or_default::<DeltaPatches>();
        patches.lines = lines.clone();
        Ok(patches.preview.replace(Preview { id, name, tree, first: lines.start }))
    })?;
    // After the lock, see `take_preview`
    drop(earlier);
    Ok(info)
}

fn preview_export(cx: &TaskContext, args: &ExportPatch) -> Result<PatchPreview> {
    let words = words(cx);
    cx.title(words.get("PARAM_DeltaPatcher_Export_Modal_Name"));
    folder(cx)?.check_new(&args.name, args.overwrite, &words)?;
    let ignores_tables = cx.shared().get::<Settings>().param_editor.ParamEditor_DeltaPatcher_Export_Ignore_Indexed_Rows;
    let (params, selected, mut patch) = cx.read(|project| {
        let (banks, assets) = (project.parts.get::<ParamBanks>()?, project.parts.get::<ParamAssets>()?);
        let view = project.parts.get::<ParamViews>()?.get(args.view)?;
        let is_chosen = |doc: &ParamDoc| args.params == ExportParams::All || view.param() == Some(doc.id);
        let param = |doc: &ParamDoc| {
            let is_table = is_table_param(assets, &doc.name);
            let vanilla = banks.vanilla.get(&doc.name)?.clone();
            (is_chosen(doc) && !(is_table && ignores_tables)).then(|| (doc.clone(), vanilla, is_table))
        };
        let patch = DeltaPatch {
            project_type: game(project)?.number(),
            param_version: banks.primary.version(),
            tag: Some(args.tag.clone()),
            params: Vec::new(),
        };
        let selected: HashSet<_> = view.rows().iter().copied().collect();
        Ok((banks.primary.docs().filter_map(param).collect::<Vec<_>>(), selected, patch))
    })?;
    for (done, (doc, vanilla, is_table)) in params.iter().enumerate() {
        cx.message(&doc.name);
        cx.progress(done, params.len())?;
        let delta = export_param(doc, vanilla.param(), *is_table, args.rows, &selected)?;
        if !delta.rows.is_empty() || !delta.groups.is_empty() {
            patch.params.push(delta);
        }
    }
    if patch.params.is_empty() {
        return Err(AppError::refused(words.get("PARAM_DeltaPatcher_Nothing_To_Export")));
    }
    show(cx, args.name.clone(), patch)
}

// ---- Writing and applying ----

#[derive(Debug, Clone, Copy, Deserialize, TS)]
pub struct WritePatch {
    pub preview: u32,
    /// The user knows that there is a patch with this name.
    pub overwrite: bool,
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
pub struct ApplyPatch {
    pub preview: u32,
    pub mode: ImportMode,
}

/// What an import has changed.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, TS)]
pub struct ImportCounts {
    pub params: usize,
    pub changed: usize,
    pub added: usize,
    pub deleted: usize,
}

fn tree_of(cx: &TaskContext, id: u32) -> Result<(PatchTree, String)> {
    cx.read(|project| preview(project, id).map(|preview| (preview.tree.clone(), preview.name.clone())))
}

/// Closes a preview. A patch can have millions of texts, so what this gives has to be dropped after the project's lock.
fn take_preview(project: &mut Project, id: u32) -> Option<Preview> {
    let patches = project.parts.get_mut::<DeltaPatches>().ok()?;
    patches.preview.take_if(|preview| preview.id == id)
}

/// Writes what is on in a preview, and closes it.
fn export(cx: &TaskContext, args: &WritePatch) -> Result<()> {
    let words = words(cx);
    cx.title(words.get("PARAM_DeltaPatcher_Export_Modal_Name"));
    let (tree, name) = tree_of(cx, args.preview)?;
    let folder = folder(cx)?;
    folder.check_new(&name, args.overwrite, &words)?;
    folder.write(&name, &tree.enabled_patch(), &words)?;
    tracing::info!("{}", words.format("PARAM_DeltaPatcher_Log_Export_PASS", &[&name]));
    cx.edit(|project| Ok(take_preview(project, args.preview)))?;
    Ok(())
}

/// Applies what is on in a preview as one step, and closes it. All 0 when the params are like that already.
fn import(cx: &TaskContext, args: &ApplyPatch) -> Result<ImportCounts> {
    let words = words(cx);
    cx.title(words.get("PARAM_DeltaPatcher_Import_Modal_Name"));
    let (tree, name) = tree_of(cx, args.preview)?;
    let options = ImportOptions::from_settings(&cx.shared().get::<Settings>(), args.mode);

    // Each param with the first entry for it
    let names: Vec<_> = tree.patch().params.iter().map(|param| param.name.as_str()).collect();
    let entry = |doc: &str| (0..names.len()).filter(|at| names[*at] == doc).find_map(|at| tree.enabled(at));
    let (version, docs) = cx.read(|project| {
        let docs = project.parts.get::<ParamBanks>()?.primary.docs();
        let docs = docs.filter(|doc| names.contains(&doc.name.as_str())).map(|doc| doc.id).collect::<Vec<_>>();
        Ok((project.version(), docs))
    })?;
    if options.restrict_modify {
        ParamBanks::refresh_diffs(cx, &docs)?;
    }
    let mut changes = Vec::new();
    for (done, id) in docs.iter().enumerate() {
        let target = cx.read(|project| {
            let (banks, assets) = (project.parts.get::<ParamBanks>()?, project.parts.get::<ParamAssets>()?);
            let doc = banks.doc(*id).ok_or_else(|| AppError::not_found("The param isn't open any more"))?;
            let modified = match options.restrict_modify {
                true => banks.changed_rows(*id, Against::Vanilla),
                false => Arc::default(),
            };
            Ok((doc.clone(), banks.vanilla.get(&doc.name).cloned(), is_table_param(assets, &doc.name), modified))
        })?;
        let (doc, vanilla, is_table, modified) = &target;
        cx.message(&doc.name);
        cx.progress(done, docs.len())?;
        let Some(delta) = entry(&doc.name) else { continue };
        let vanilla = vanilla.as_ref().map(ParamDoc::param);
        let target = ImportTarget { doc, vanilla, is_table: *is_table, modified };
        changes.push(import_param(&target, &delta, options, &words)?);
    }
    let changed = changes.iter().filter(|change| !change.is_empty());
    let counts = changed.fold(ImportCounts::default(), |sum, change| ImportCounts {
        params: sum.params + 1,
        changed: sum.changed + change.changed.len(),
        added: sum.added + change.added.len(),
        deleted: sum.deleted + change.removed.len(),
    });
    cx.edit(|project| {
        project.take_back()?;
        docs.iter().try_for_each(|doc: &DocId| project.check_version(*doc, version))?;
        let description = Description::new(words.format("PARAM_DeltaPatcher_Import_Action_Name", &[&name]));
        if let Some(action) = ImportPatch::new(project, changes, description)? {
            project.execute(HISTORY, Box::new(action))?;
        }
        Ok(take_preview(project, args.preview))
    })?;
    tracing::info!("{}", words.format("PARAM_DeltaPatcher_Importer_Finished_Import", &[&name]));
    Ok(counts)
}
