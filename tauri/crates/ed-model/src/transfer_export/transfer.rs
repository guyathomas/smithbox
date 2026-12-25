//! Data Transfer: copies into the model of a view, and to and from JSON files (`ModelDataTransferTool.cs`).

use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

use sb_contract::services::Platform;
use sb_contract::{AppError, Part, Project, Registry, Result, TaskContext};
use sb_edit::Edit;
use sb_project::project_model::ProjectModel;
use sb_settings::Localization;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::copy::{check, extract, plan, CopyOptions, CopyReport, Taken};
use super::{need_shown, shown, sources};
use crate::model_core::transfer::TransferFile;
use crate::model_core::{history, text_of, ModelDoc, ModelViews, ObjectKind};
use crate::model_edits::OfView;

pub(super) fn register(r: &mut Registry) {
    r.query("model/transfer/target", target);
    r.query("model/transfer/plan", |project, args: Copy| {
        let doc = need_shown(project, args.view)?.id;
        let Some(data) = data(project, args.view, &args.from)? else { return Ok(None) };
        plan(project, doc, &data, &args.options).map(|(_, report)| Some(report))
    });
    r.edit("model/transfer/copy", copy);
    r.task("model/transfer/export", |cx, args: Export| export(&cx, &args));
    r.task("model/transfer/load", |cx, args: Load| load(&cx, args));
    r.query("model/transfer/loaded", loaded);
}

/// The model that a view shows, to copy into and to export from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "ModelTransferTarget")]
pub struct TargetModel {
    pub name: String,
    pub dummies: usize,
    pub materials: usize,
    pub selected_dummies: usize,
    pub selected_materials: usize,
}

fn target(project: &Project, args: OfView) -> Result<Option<TargetModel>> {
    let Some(doc) = shown(project, args.view)? else { return Ok(None) };
    Ok(Some(TargetModel {
        name: doc.name.clone(),
        dummies: doc.flver().dummies.len(),
        materials: doc.flver().materials.len(),
        selected_dummies: selected(project, args.view, doc, ObjectKind::Dummy)?.len(),
        selected_materials: selected(project, args.view, doc, ObjectKind::Material)?.len(),
    }))
}

/// The places of the selected objects of a kind, in the order of the model.
fn selected(project: &Project, view: u32, doc: &ModelDoc, kind: ObjectKind) -> Result<Vec<usize>> {
    let selection = project.parts.get::<ModelViews>()?.get(view)?.selection();
    let mut places: Vec<_> = selection.iter().filter_map(|object| doc.index(kind, *object)).collect();
    places.sort_unstable();
    Ok(places)
}

/// What to copy.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, TS)]
#[serde(tag = "kind")]
#[ts(rename = "ModelCopyFrom")]
pub enum From {
    /// Objects of the model that the view has picked, by their places.
    Model { id: u32, dummies: Vec<usize>, materials: Vec<usize> },
    /// All of the file that the view has loaded.
    File { id: u32 },
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "CopyIntoModel")]
pub struct Copy {
    pub view: u32,
    pub from: From,
    pub options: CopyOptions,
}

fn game(project: &Project) -> Result<String> {
    Ok(project.parts.get::<ProjectModel>()?.descriptor.project_type.to_string())
}

/// `None` when the view has picked something else since.
fn data(project: &Project, view: u32, from: &From) -> Result<Option<Arc<TransferFile>>> {
    Ok(match from {
        From::Model { id, dummies, materials } => {
            let picked = sources::picked(project, view)?.filter(|picked| picked.id == *id);
            let game = game(project)?;
            picked.map(|picked| Arc::new(extract(&picked.flver, Taken { dummies, materials }, &picked.name, &game)))
        }
        From::File { id } => file(project, view)?.filter(|file| file.id == *id).map(|file| file.data.clone()),
    })
}

/// One step in the history of the view. Null when there is nothing to copy anymore.
fn copy(project: &mut Project, args: Copy) -> Result<Option<CopyReport>> {
    // Before the step is made, or it goes by a value that is only shown
    project.take_back()?;
    let doc = need_shown(project, args.view)?;
    let (doc, name) = (doc.id, doc.name.clone());
    let Some(data) = data(project, args.view, &args.from)? else { return Ok(None) };
    let (step, report) = plan(project, doc, &data, &args.options)?;
    if let Some(step) = step {
        project.execute(history(args.view), Box::new(step))?;
    }
    let CopyReport { dummies, materials_added, materials_replaced, gx_lists, .. } = &report;
    let words = project.shared.get::<Localization>();
    let done = words.format("MODEL_Transfer_Done", &[dummies, materials_added, materials_replaced, gx_lists, &name]);
    tracing::info!("{done}");
    if !report.skipped.is_empty() {
        let skipped = report.skipped.join("; ");
        tracing::warn!("{}", words.format("MODEL_Transfer_Skipped", &[&report.skipped.len(), &skipped]));
    }
    Ok(Some(report))
}

#[derive(Debug, Clone, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "ExportModelData")]
pub struct Export {
    pub view: u32,
    pub selected_only: bool,
    pub dummies: bool,
    pub materials: bool,
    /// The whole path of the file to write. Null for the clipboard.
    pub path: Option<String>,
}

fn platform(cx: &TaskContext) -> Result<Arc<dyn Platform>> {
    cx.shared().service::<dyn Platform>().ok_or_else(|| AppError::unsupported("This isn't available here"))
}

/// Gives what to say about it.
fn export(cx: &TaskContext, args: &Export) -> Result<String> {
    let data = cx.read(|project| {
        let doc = need_shown(project, args.view)?;
        let places = |is_wanted: bool, kind, count: usize| match (is_wanted, args.selected_only) {
            (false, _) => Ok(Vec::new()),
            (true, true) => selected(project, args.view, doc, kind),
            (true, false) => Ok((0..count).collect()),
        };
        let dummies = places(args.dummies, ObjectKind::Dummy, doc.flver().dummies.len())?;
        let materials = places(args.materials, ObjectKind::Material, doc.flver().materials.len())?;
        let taken = Taken { dummies: &dummies, materials: &materials };
        Ok(extract(doc.flver(), taken, &doc.name, &game(project)?))
    })?;
    let words = cx.shared().get::<Localization>();
    let json = data.write()?;
    let (dummies, materials) = (data.dummies.len(), data.materials.len());
    let message = if let Some(path) = &args.path {
        let is_json = Path::new(path).extension().is_some_and(|extension| extension.eq_ignore_ascii_case("json"));
        let path = if is_json { path.clone() } else { format!("{path}.json") };
        if !Path::new(&path).is_absolute() {
            return Err(AppError::invalid("The path of the file isn't a whole one"));
        }
        std::fs::write(&path, json).map_err(|error| {
            let message = words.format("MODEL_Transfer_Export_Failed", &[&path]);
            AppError { message: format!("{message} {error}"), ..AppError::from(error) }
        })?;
        words.format("MODEL_Transfer_Exported", &[&dummies, &materials, &path])
    } else {
        platform(cx)?.write_clipboard(&String::from_utf8_lossy(&json))?;
        words.format("MODEL_Transfer_Copied", &[&dummies, &materials])
    };
    tracing::info!("{message}");
    Ok(message)
}

struct File {
    id: u32,
    name: String,
    data: Arc<TransferFile>,
}

/// By view.
#[derive(Default)]
struct Files(HashMap<u32, File>);

impl Part for Files {}

pub(super) fn forget(project: &mut Project, view: u32) {
    project.parts.get_or_default::<Files>().0.remove(&view);
}

fn file(project: &Project, view: u32) -> Result<Option<&File>> {
    project.parts.get::<ModelViews>()?.get(view)?;
    Ok(project.parts.get::<Files>().ok().and_then(|files| files.0.get(&view)))
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "LoadModelData")]
pub struct Load {
    pub view: u32,
    /// The whole path of a file. Null for the clipboard.
    pub path: Option<String>,
}

fn load(cx: &TaskContext, args: Load) -> Result<()> {
    let words = cx.shared().get::<Localization>();
    let name = match &args.path {
        Some(path) => Path::new(path).file_name().unwrap_or_default().to_string_lossy().into_owned(),
        None => words.get("MODEL_Transfer_Clipboard_Name").to_owned(),
    };
    let read = || {
        let bytes = match &args.path {
            Some(path) => std::fs::read(path)?,
            None => platform(cx)?.read_clipboard()?.into_bytes(),
        };
        let data = TransferFile::read(&bytes, &text_of(words.clone()))?;
        check(&data, &words).map(|()| data)
    };
    let data = read().map_err(|error| {
        let message = words.format("MODEL_Transfer_Import_Failed", &[&name, &error.message]);
        AppError { message, ..error }
    })?;
    cx.edit(|project| {
        // The view can have been closed meanwhile
        if project.parts.get::<ModelViews>()?.get(args.view).is_ok() {
            let file = File { id: project.new_id(), name, data: Arc::new(data) };
            project.parts.get_or_default::<Files>().0.insert(args.view, file);
        }
        Ok(())
    })
}

/// The file that a view has loaded.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "LoadedModelData")]
pub struct LoadedFile {
    pub id: u32,
    pub name: String,
    pub source_model: Option<String>,
    pub game: Option<String>,
    /// The game of the project, when the data is from another one.
    pub other_game: Option<String>,
    pub dummies: usize,
    pub materials: usize,
}

fn loaded(project: &Project, args: OfView) -> Result<Option<LoadedFile>> {
    let Some(File { id, name, data }) = file(project, args.view)? else { return Ok(None) };
    let game = game(project)?;
    Ok(Some(LoadedFile {
        id: *id,
        name: name.clone(),
        source_model: data.source_model.clone(),
        other_game: data.game.as_ref().filter(|from| **from != game).map(|_| game.clone()),
        game: data.game.clone(),
        dummies: data.dummies.len(),
        materials: data.materials.len(),
    }))
}
