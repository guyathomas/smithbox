//! Map Extraction. Capture the selection once, stream both viewport and
//! file-backed models into one private directory and publish the set together.
mod output;
mod textures;
pub(crate) mod wavefront;

use std::collections::HashMap;
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};

use crate::obj_export::{self, ObjExportReport};
use ed_map::session::MapViews;
pub(crate) use output::Output;
use sb_contract::{AppError, Project, ProjectType, Registry, Result, TaskContext};
use sb_io::Vector3;
use sb_project::project_model::{containers_game, read_options, ProjectModel};
use sb_render::resources::StoredFiles;
use sb_settings::{Localization, MapExtractionTextureFormat, Settings};
use serde::{Deserialize, Serialize};
use ts_rs::TS;
use wavefront::{sanitize, Obj};

pub fn register(r: &mut Registry) {
    r.query("map/extract/selection", selection);
    r.task("map/extract/export", export);
}

#[derive(Default)]
struct Options {
    folder: PathBuf,
    name: String,
    textures: bool,
    maps: bool,
    png: bool,
    mirror_x: bool,
    flip_uvs: bool,
    centre_at_origin: bool,
}
impl Options {
    fn get(settings: &Settings) -> Self {
        let s = &settings.map_editor;
        let value = s.MapEditor_MapExtraction_FileName.rsplit(['\\', '/']).next().unwrap_or_default();
        let name = Path::new(value).file_stem().and_then(|s| s.to_str()).unwrap_or("");
        Self {
            folder: PathBuf::from(s.MapEditor_MapExtraction_OutputDirectory.trim()),
            name: sanitize(name),
            textures: s.MapEditor_MapExtraction_IncludeTextures,
            maps: s.MapEditor_MapExtraction_IncludeMaterialMaps,
            png: s.MapEditor_MapExtraction_TextureFormat == MapExtractionTextureFormat::PNG,
            mirror_x: s.MapEditor_MapExtraction_MirrorX,
            flip_uvs: s.MapEditor_MapExtraction_FlipUVs,
            centre_at_origin: s.MapEditor_MapExtraction_CentreAtOrigin,
        }
    }
}

#[derive(Deserialize, TS)]
struct View {
    view: u32,
}
#[derive(Serialize, TS)]
struct ExtractionSelection {
    objects: Vec<u32>,
    path: String,
}

fn selection(project: &Project, args: View) -> Result<ExtractionSelection> {
    let options = Options::get(&project.shared.get::<Settings>());
    Ok(ExtractionSelection {
        objects: project.parts.get::<MapViews>()?.get(args.view)?.objects().to_vec(),
        path: options.folder.join(format!("{}.obj", options.name)).display().to_string(),
    })
}

#[derive(Deserialize, TS)]
struct Export {
    view: u32,
    objects: Vec<u32>,
    path: String,
    replace: bool,
}

#[derive(Default, Serialize, TS)]
struct Report {
    path: String,
    parts: u32,
    textures: u32,
    warnings: Vec<String>,
    text: String,
}

fn export(cx: TaskContext, args: Export) -> Result<Report> {
    run(&cx, args.view, Some(&args))
}

/// Existing callers provide no overwrite consent. They may only create new files.
pub(crate) fn export_legacy(cx: &TaskContext, view: u32) -> Result<ObjExportReport> {
    let report = run(cx, view, None)?;
    Ok(ObjExportReport { text: report.text, notes: report.warnings })
}

fn run(cx: &TaskContext, view: u32, request: Option<&Export>) -> Result<Report> {
    let words = cx.shared().get::<Localization>();
    let refused = |key: &str| AppError::refused(words.get(key));
    let mut skipped = Vec::new();
    let (project, settings, options, parts, path) = cx.read(|project| {
        let settings = project.shared.get::<Settings>();
        let options = Options::get(&settings);
        let objects = project.parts.get::<MapViews>()?.get(view)?.objects();
        let path = options.folder.join(format!("{}.obj", options.name)).display().to_string();
        if request.is_some_and(|r| r.objects != objects || r.path != path) {
            return Err(AppError::conflict("The selection or destination has changed"));
        }
        if !options.folder.is_absolute() || (request.is_none() && !options.folder.is_dir()) {
            return Err(refused("MAP_MapExtraction_Error_Output"));
        }
        let parts = obj_export::selected_parts(project, view, &mut skipped)?;
        Ok((project.parts.get::<ProjectModel>()?.clone(), settings, options, parts, path))
    })?;
    if parts.is_empty() {
        return Err(refused("MAP_MapExtraction_Error_No_Models"));
    }
    let game = project.descriptor.project_type;
    let files = StoredFiles {
        project: &project,
        options: containers_game(game).map(|game| read_options(game, &settings)).unwrap_or_default(),
    };
    let mut report = Report { path, ..Report::default() };
    let mut models = obj_export::read_models(&cx.part(0.0, 0.3), &files, &parts, &words, &mut report.warnings)?;
    if models.is_empty() {
        report.warnings.iter().for_each(|warning| tracing::warn!("{warning}"));
        return Err(refused("MAP_MapExtraction_Error_None_Written"));
    }
    if options.textures {
        cx.read(|project| {
            obj_export::find_materials(project, game, &settings, &mut models);
            Ok(())
        })?;
    }
    let by_file: HashMap<_, _> = models.iter().enumerate().map(|(i, model)| (&model.file, i)).collect();
    let placed: Vec<_> = parts.iter().filter_map(|part| Some((part, *by_file.get(&part.model)?))).collect();
    let centre = if !options.centre_at_origin {
        Vector3::ZERO
    } else if let Some(bounds) =
        placed.iter().map(|(part, _)| part.displayed.as_ref()?.bounds).reduce(|a, b| Some(a?.combine(b?))).flatten()
    {
        bounds.center()
    } else {
        obj_export::centre_of(&placed, &models, !matches!(game, ProjectType::NR | ProjectType::DS1 | ProjectType::DS1R))
    };
    let mut output = Output::new(&options.folder)?;
    let file = output.create(&format!("{}.obj", options.name))?;
    let mut obj = Obj::new(BufWriter::new(file), &options.name, game, &options, centre)?;
    let writing = cx.part(0.3, 0.6);
    for (i, &(part, model)) in placed.iter().enumerate() {
        writing.progress(i, placed.len())?;
        writing.message(words.format("MAP_MapExtraction_Progress", &[&i, &placed.len()]));
        let model = &models[model];
        obj.part(&part.name, &model.file.name, part.world, &model.flver, |mesh| textures::bindings(part, model, mesh))?;
        report.parts += 1;
    }
    let materials = obj.finish()?;
    let text = textures::materials(&cx.part(0.6, 1.0), &files, &options, &models, materials, &mut output, &mut report)?;
    output.create(&format!("{}.mtl", options.name))?.write_all(text.as_bytes())?;
    cx.check()?;
    output.commit(request.is_some_and(|r| r.replace))?;

    report.text = words.format("MAP_MapExtraction_Complete", &[&report.parts, &report.textures, &report.path]);
    if !report.warnings.is_empty() {
        report.text.push('\n');
        report.text.push_str(&words.format("MAPOBJ_Warnings", &[&report.warnings.len()]));
    }
    if !skipped.is_empty() {
        report.text.push('\n');
        report.text.push_str(&words.format("MAPOBJ_Skipped_Count", &[&skipped.len()]));
        report.warnings.extend(skipped.iter().map(|reason| words.format("MAP_MapExtraction_Skipped", &[reason])));
    }
    report.warnings.iter().for_each(|note| tracing::info!("{note}"));
    tracing::info!("{}", report.text);
    Ok(report)
}
