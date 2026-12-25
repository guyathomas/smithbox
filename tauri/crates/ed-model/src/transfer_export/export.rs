//! The page of Data Transfer that exports to OBJ (`ModelExportTool.cs`, `ModelSelectionMenu.cs`, `ModelExportPaths.cs`).

use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::Arc;

use sb_assets::flver::flver2::Flver2;
use sb_contract::{AppError, DocId, Part, Project, Registry, Result, TaskContext};
use sb_settings::{Localization, Settings};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::obj::{convert, material_of, transform_to, ObjOptions, NO_MATERIAL};
use super::{need_shown, sources};
use crate::model_core::{ModelBank, ModelViews};
use crate::model_edits::OfView;

pub(super) fn register(r: &mut Registry) {
    r.edit("model/obj/use-shown", use_shown);
    r.task("model/obj/pick", |cx, args: Pick| pick(&cx, args));
    r.query("model/obj/source", source);
    r.task("model/obj/export", |cx, args: Export| export(&cx, &args));
}

/// The model to export.
struct Exported {
    id: u32,
    name: String,
    flver: Arc<Flver2>,
    /// The one that was shown. It is exported with the edits that it has by then, as long as it is open.
    doc: Option<DocId>,
}

/// By view.
#[derive(Default)]
struct Sources(HashMap<u32, Exported>);

impl Part for Sources {}

pub(super) fn forget(project: &mut Project, view: u32) {
    project.parts.get_or_default::<Sources>().0.remove(&view);
}

fn put(project: &mut Project, view: u32, source: Exported) {
    // The view can have been closed meanwhile, or a later one can have been faster
    let is_open = project.parts.get::<ModelViews>().is_ok_and(|views| views.get(view).is_ok());
    let sources = &mut project.parts.get_or_default::<Sources>().0;
    if is_open && sources.get(&view).is_none_or(|before| before.id < source.id) {
        sources.insert(view, source);
    }
}

fn use_shown(project: &mut Project, args: OfView) -> Result<()> {
    let id = project.new_id();
    let doc = need_shown(project, args.view)?;
    let source = Exported { id, name: doc.name.clone(), flver: doc.flver().clone(), doc: Some(doc.id) };
    put(project, args.view, source);
    Ok(())
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[ts(rename = "PickObjSource")]
pub struct Pick {
    pub view: u32,
    pub file: u32,
}

/// The model of a file that is named like it, or else the first one.
fn pick(cx: &TaskContext, args: Pick) -> Result<()> {
    let sources::Picked { id, name, flver, .. } = sources::read(cx, args.file, None)?;
    cx.edit(|project| {
        put(project, args.view, Exported { id, name, flver, doc: None });
        Ok(())
    })
}

fn chosen(project: &Project, view: u32) -> Result<Option<(&Exported, &Arc<Flver2>)>> {
    project.parts.get::<ModelViews>()?.get(view)?;
    let source = project.parts.get::<Sources>().ok().and_then(|sources| sources.0.get(&view));
    let bank = project.parts.get::<ModelBank>()?;
    Ok(source.map(|source| (source, source.doc.and_then(|doc| bank.doc(doc)).map_or(&source.flver, |doc| doc.flver()))))
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
pub struct ObjSource {
    /// Another one each time a model is chosen.
    pub id: u32,
    pub name: String,
    pub meshes: Vec<ObjMesh>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
pub struct ObjMesh {
    pub material: String,
    pub vertices: usize,
}

fn source(project: &Project, args: OfView) -> Result<Option<ObjSource>> {
    let Some((source, flver)) = chosen(project, args.view)? else { return Ok(None) };
    let meshes = flver.meshes.iter().map(|mesh| {
        let material = material_of(flver, mesh.material_index).map_or(NO_MATERIAL, |(_, material)| &material.name);
        ObjMesh { material: material.to_owned(), vertices: mesh.vertices.len() }
    });
    Ok(Some(ObjSource { id: source.id, name: source.name.clone(), meshes: meshes.collect() }))
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "ExportObj")]
pub struct Export {
    pub view: u32,
    pub id: u32,
    /// The places of the meshes to leave out.
    pub without: Vec<usize>,
}

/// Writes the files into the folder of the settings, with the axes of the settings. Gives what to say about it.
fn export(cx: &TaskContext, args: &Export) -> Result<String> {
    let words = cx.shared().get::<Localization>();
    let refused = |key: &str| AppError::refused(words.get(key));
    let source = cx.read(|project| {
        let source = chosen(project, args.view)?.filter(|(source, _)| source.id == args.id);
        Ok(source.map(|(source, flver)| (source.name.clone(), flver.clone())))
    })?;
    let (name, flver) = source.ok_or_else(|| refused("MODEL_ModelExport_Error_No_Source_FLVER"))?;

    let settings = cx.shared().get::<Settings>();
    let settings = &settings.model_editor;
    let folder = settings.ModelExport_Output_Directory.trim();
    let folder_name = words.get("MODEL_ModelExport_Output_Directory_Name");
    if folder.is_empty() {
        return Err(AppError::refused(words.format("MODEL_ModelExport_Error_Directory_Not_Set", &[&folder_name])));
    }
    let wrong = |key: &str| AppError::refused(words.format(key, &[&folder_name, &folder]));
    if !Path::new(folder).is_absolute() {
        return Err(wrong("MODEL_ModelExport_Error_Invalid_Directory_Path"));
    }
    if !Path::new(folder).is_dir() {
        return Err(wrong("MODEL_ModelExport_Error_Missing_Directory"));
    }
    let options = ObjOptions {
        forward: settings.ModelExport_ForwardAxis,
        up: settings.ModelExport_UpAxis,
        mirror: [settings.ModelExport_MirrorX, settings.ModelExport_MirrorY, settings.ModelExport_MirrorZ],
        flip_uvs: settings.ModelExport_FlipUVs,
    };
    let transform = transform_to(&options).ok_or_else(|| refused("MODEL_ModelExport_Error_Invalid_Axes"))?;

    cx.message(&name);
    // The name of a model is one of a file, and nothing else can come from it
    let file = name.replace(['/', '\\', ':'], "_");
    let without: HashSet<usize> = args.without.iter().copied().collect();
    let mtl = format!("{file}.mtl");
    let (obj, materials) = convert(&flver, &transform, options.flip_uvs, &mtl, |mesh| !without.contains(&mesh));
    cx.check()?;
    let path = Path::new(folder).join(format!("{file}.obj"));
    let shown = path.display().to_string();
    let written = std::fs::write(&path, obj).and_then(|()| std::fs::write(Path::new(folder).join(mtl), materials));
    written.map_err(|error| {
        let message = words.format("MODEL_ModelExport_Error_Write_Failed", &[&shown]);
        AppError { message: format!("{message} {error}"), ..AppError::from(error) }
    })?;
    let message = words.format("MODEL_Exported_OBJ", &[&shown]);
    tracing::info!("{message}");
    Ok(message)
}
