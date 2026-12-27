//! Writes the selected parts of a map as an OBJ with its materials and textures. Package `maptools-obj-export`
//! (tauri/docs/packages/maptools-obj-export.md).

mod obj;
mod parts;
mod textures;

pub use obj::{positions, sanitize, ObjText, Placed, UsedMaterial};

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt::Write;
use std::path::Path;
use std::sync::Arc;

use ed_map::session::MapViews;
use ed_material::bank::MaterialBank;
use sb_assets::flver::flver2::Flver2;
use sb_contract::{AppError, Project, ProjectType, Registry, Result, TaskContext};
use sb_io::{Matrix4x4, Reader, SoulsFile, Vector3};
use sb_project::locators::resource_name::normalize;
use sb_project::project_model::{containers_game, read_options, ProjectModel};
use sb_render::flver_materials::{is_character_model, FlverMaterial, MaterialOptions, MaterialTexture};
use sb_render::flver_model::sources_of_flver2;
use sb_render::resources::{ContainerError, StoredFiles};
use sb_resources::material_definitions::shader_name;
use sb_settings::settings::MapExtractionTextureFormat;
use sb_settings::{Localization, Settings};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use parts::{selected_parts, ModelFile, Part};
use textures::{TextureExport, WrittenTextures};

pub fn register(r: &mut Registry) {
    // Maps and folders that are selected count too: they stand for what is in them
    r.query("map/obj-export/selected", |project, args: ObjExportArgs| {
        Ok(project.parts.get::<MapViews>()?.get(args.view)?.objects().len())
    });
    r.task("map/obj-export/run", |cx, args: ObjExportArgs| export(&cx, args.view));
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[ts(rename = "MapObjExportArgs")]
pub struct ObjExportArgs {
    pub view: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "MapObjExportReport")]
pub struct ObjExportReport {
    /// What was written, and how much of it had to be left out.
    pub text: String,
    /// What went wrong, or why something was left out.
    pub notes: Vec<String>,
}

/// A model that was read, with what its materials are drawn with.
struct Model {
    file: ModelFile,
    flver: Flver2,
    materials: Vec<BTreeMap<MaterialTexture, String>>,
}

/// Reads the settings of the page and writes what is selected (`MapExtractionTool.StartExport`).
fn export(cx: &TaskContext, view: u32) -> Result<ObjExportReport> {
    let (words, settings) = (cx.shared().get::<Localization>().clone(), cx.shared().get::<Settings>().clone());
    let options = &settings.map_editor;
    let refused = |key: &str| AppError::refused(words.get(key));
    let folder = Path::new(&options.MapEditor_MapExtraction_OutputDirectory);
    if options.MapEditor_MapExtraction_OutputDirectory.trim().is_empty() || !folder.is_dir() {
        return Err(refused("MAP_MapExtraction_Error_Output"));
    }
    let file_name = sanitize(file_stem(&options.MapEditor_MapExtraction_FileName));

    let mut skipped = Vec::new();
    let (parts, project) = cx.read(|project| {
        Ok((selected_parts(project, view, &mut skipped)?, project.parts.get::<ProjectModel>()?.clone()))
    })?;
    if parts.is_empty() {
        return Err(refused("MAP_MapExtraction_Error_No_Models"));
    }
    let game = project.descriptor.project_type;
    let files = StoredFiles {
        project: &project,
        options: containers_game(game).map(|game| read_options(game, &settings)).unwrap_or_default(),
    };

    let mut warnings = Vec::new();
    let mut models = read_models(&cx.part(0.0, 0.3), &files, &parts, &words, &mut warnings)?;
    let has_textures = options.MapEditor_MapExtraction_IncludeTextures;
    if has_textures {
        cx.read(|project| {
            find_materials(project, game, &settings, &mut models);
            Ok(())
        })?;
    }

    // Only the fast loader of FLVERs, which these games don't use, reads a node beside a normal that is a colour
    let has_node_in_color = !matches!(game, ProjectType::NR | ProjectType::DS1 | ProjectType::DS1R);
    let by_file: HashMap<_, _> = models.iter().enumerate().map(|(index, model)| (&model.file, index)).collect();
    let placed: Vec<_> = parts.iter().filter_map(|part| Some((part, *by_file.get(&part.model)?))).collect();
    let centre = match options.MapEditor_MapExtraction_CentreAtOrigin {
        true => centre_of(&placed, &models, has_node_in_color),
        false => Vector3::ZERO,
    };
    let mirror = if options.MapEditor_MapExtraction_MirrorX { -1.0 } else { 1.0 };
    let to_file = Matrix4x4::from_translation(Vector3::new(-centre.x, -centre.y, -centre.z))
        * Matrix4x4::from_scale(Vector3::new(mirror, 1.0, 1.0));

    let mtl_name = format!("{file_name}.mtl");
    let mut obj = ObjText::new(&mtl_name, options.MapEditor_MapExtraction_FlipUVs, has_node_in_color);
    let writing = cx.part(0.3, 0.6);
    for (index, (part, model)) in placed.iter().enumerate() {
        writing.progress(index, placed.len())?;
        writing.message(words.format("MAP_MapExtraction_Progress", &[&index, &placed.len()]));
        obj.add(&Placed {
            name: &part.name,
            model: (&part.model.name, *model),
            flver: &models[*model].flver,
            transform: part.world * to_file,
        });
    }
    if placed.is_empty() {
        warnings.iter().for_each(|warning| tracing::warn!("{warning}"));
        return Err(refused("MAP_MapExtraction_Error_None_Written"));
    }
    let obj_path = folder.join(format!("{file_name}.obj"));
    write_file(&obj_path, &obj.text, &words)?;

    let slots = slots(options.MapEditor_MapExtraction_IncludeMaterialMaps);
    let textures_of = |material: &UsedMaterial| {
        usize::try_from(material.index).ok().and_then(|index| models[material.model].materials.get(index))
    };
    let names: HashSet<String> = obj
        .materials
        .iter()
        .filter_map(textures_of)
        .flat_map(|textures| slots.iter().filter_map(|slot| textures.get(slot).cloned()))
        .collect();
    let written = if names.is_empty() {
        WrittenTextures::default()
    } else {
        let containers =
            models.iter().flat_map(|model| std::iter::once(&model.file.container).chain(&model.file.textures)).cloned();
        let export = TextureExport {
            files: &files,
            folder,
            as_png: options.MapEditor_MapExtraction_TextureFormat == MapExtractionTextureFormat::PNG,
            words: &words,
            warnings: &mut warnings,
        };
        export.write(&cx.part(0.6, 1.0), names, &containers.collect::<Vec<_>>())?
    };
    let mtl = mtl_text(&obj.materials, |material, slot| {
        let name = textures_of(material)?.get(&slot).filter(|_| slots.contains(&slot))?;
        written.get(name).map(|written| (written.file.as_str(), written.has_alpha))
    });
    write_file(&folder.join(mtl_name), &mtl, &words)?;

    let path = obj_path.to_string_lossy();
    let mut text = words.format("MAP_MapExtraction_Complete", &[&placed.len(), &written.len(), &path.as_ref()]);
    let complete = text.clone();
    if !warnings.is_empty() {
        let _ = write!(text, "\n{}", words.format("MAPOBJ_Warnings", &[&warnings.len()]));
    }
    if !skipped.is_empty() {
        let _ = write!(text, "\n{}", words.format("MAPOBJ_Skipped_Count", &[&skipped.len()]));
    }
    let skipped = skipped.iter().map(|reason| words.format("MAP_MapExtraction_Skipped", &[reason]));
    let notes: Vec<_> = warnings.iter().cloned().chain(skipped).collect();
    notes.iter().for_each(|note| tracing::info!("{note}"));
    // The last of them, as the status bar shows the end of the log
    tracing::info!("{complete}");
    Ok(ObjExportReport { text, notes })
}

/// The part of a path that names a file, without its extension.
fn file_stem(path: &str) -> &str {
    let name = path.rsplit(['/', '\\']).next().unwrap_or_default();
    name.rsplit_once('.').map_or(name, |(stem, _)| stem)
}

fn write_file(path: &Path, text: &str, words: &Localization) -> Result<()> {
    std::fs::write(path, text).map_err(|error| {
        let error = format!("{}: {error}", path.display());
        AppError::refused(words.format("MAP_MapExtraction_Error_Failed", &[&error]))
    })
}

/// Reads each model once. Those that can't be read are left out with a warning.
fn read_models(
    cx: &TaskContext,
    files: &StoredFiles,
    parts: &[Part],
    words: &Localization,
    warnings: &mut Vec<String>,
) -> Result<Vec<Model>> {
    let mut seen = HashSet::new();
    let wanted: Vec<_> = parts.iter().map(|part| &part.model).filter(|file| seen.insert(*file)).collect();
    let mut models = Vec::new();
    for (index, file) in wanted.iter().enumerate() {
        cx.progress(index, wanted.len())?;
        let (name, container) = (&file.name, file.container.as_str());
        let warning = match files.model(&file.container, name) {
            Ok(Some(bytes)) => match Flver2::read_from(&mut Reader::new(false, &bytes)) {
                Ok(flver) => {
                    models.push(Model { file: (*file).clone(), flver, materials: Vec::new() });
                    continue;
                }
                Err(error) => words.format("MAP_MapExtraction_Warning_Model_Read", &[name, &error.to_string()]),
            },
            Ok(None) => words.format("MAP_MapExtraction_Warning_Model_Missing", &[name, &container]),
            Err(ContainerError::Missing) => words.format("MAP_MapExtraction_Warning_Container_Missing", &[&container]),
            Err(error) => words.format("MAP_MapExtraction_Warning_Model_Read", &[name, &error.to_string()]),
        };
        warnings.push(warning);
    }
    Ok(models)
}

/// The textures that the viewport draws the materials with. Without the data of the Material Editor only those that the models
/// name themselves are known.
fn find_materials(project: &Project, game: ProjectType, settings: &Settings, models: &mut [Model]) {
    let bank = project.parts.get::<MaterialBank>().ok();
    let mut definitions = HashMap::new();
    for model in models {
        let sources = sources_of_flver2(&model.flver.materials, &model.flver.gx_lists);
        let options = MaterialOptions {
            has_textures: true,
            is_character: is_character_model(&model.file.name, [model.file.container.relative()]),
            ..MaterialOptions::new(game, &settings.viewport)
        };
        let materials = sources.iter().map(|source| {
            let name = shader_name(source.mtd);
            let make = || bank.and_then(|bank| bank.definition(name)).map(Arc::new);
            let definition = definitions.entry(name.to_owned()).or_insert_with(make).clone();
            let material = FlverMaterial::new(source, definition, &options);
            let textures = material.textures().map(|(place, name)| (place, normalize(name)));
            textures.collect()
        });
        model.materials = materials.collect();
    }
}

/// The middle of the box around all that is written.
fn centre_of(placed: &[(&Part, usize)], models: &[Model], has_node_in_color: bool) -> Vector3 {
    let (mut low, mut high) = ([f32::INFINITY; 3], [f32::NEG_INFINITY; 3]);
    for (part, model) in placed {
        for place in positions(&models[*model].flver, &part.world, has_node_in_color) {
            for (axis, value) in [place.x, place.y, place.z].into_iter().enumerate() {
                low[axis] = low[axis].min(value);
                high[axis] = high[axis].max(value);
            }
        }
    }
    if low[0] > high[0] {
        return Vector3::ZERO;
    }
    Vector3::new((low[0] + high[0]) / 2.0, (low[1] + high[1]) / 2.0, (low[2] + high[2]) / 2.0)
}

const ALBEDO: MaterialTexture = MaterialTexture::Albedo(0);
const NORMAL: MaterialTexture = MaterialTexture::Normal(0);
const SPECULAR: MaterialTexture = MaterialTexture::Specular(0);
const EMISSIVE: MaterialTexture = MaterialTexture::Emissive;

/// Which textures of a material are written.
fn slots(has_maps: bool) -> &'static [MaterialTexture] {
    let all = &[ALBEDO, NORMAL, SPECULAR, EMISSIVE];
    if has_maps {
        all
    } else {
        &all[..1]
    }
}

/// The MTL (`BuildMtl`). `texture` gives the file of a texture and whether it is transparent.
pub fn mtl_text<'a>(
    materials: &'a [UsedMaterial],
    texture: impl Fn(&'a UsedMaterial, MaterialTexture) -> Option<(&'a str, bool)>,
) -> String {
    let mut text = format!("{}\n", obj::HEADER);
    let mut line = |line: std::fmt::Arguments| _ = writeln!(text, "{line}");
    for material in materials {
        line(format_args!("newmtl {}", material.name));
        let albedo = texture(material, ALBEDO);
        // A texture is multiplied by the colour, so what has one is left white
        line(format_args!("Kd {}", if albedo.is_some() { "1.0 1.0 1.0" } else { "0.8 0.8 0.8" }));
        line(format_args!("Ks 0.0 0.0 0.0\nillum 2"));
        if let Some((file, has_alpha)) = albedo {
            line(format_args!("map_Kd {file}"));
            if has_alpha {
                line(format_args!("map_d {file}"));
            }
        }
        if let Some((file, _)) = texture(material, NORMAL) {
            line(format_args!("map_Bump {file}\nnorm {file}"));
        }
        if let Some((file, _)) = texture(material, SPECULAR) {
            line(format_args!("map_Ks {file}"));
        }
        if let Some((file, _)) = texture(material, EMISSIVE) {
            line(format_args!("Ke 1.0 1.0 1.0\nmap_Ke {file}"));
        }
        line(format_args!(""));
    }
    text
}
