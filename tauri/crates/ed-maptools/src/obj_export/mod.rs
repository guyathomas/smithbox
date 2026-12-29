//! Model and material lookup for Map Extraction, including the original command names.
pub(crate) mod obj;
mod parts;
mod textures;

pub use obj::{positions, sanitize, ObjText, Placed, UsedMaterial};
use parts::ModelFile;
pub(crate) use parts::{selected_parts, Part};
pub(crate) use textures::TextureExport;

use std::borrow::Cow;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;

use ed_map::session::MapViews;
use ed_material::bank::MaterialBank;
use sb_assets::Flver2;
use sb_contract::{Project, ProjectType, Registry, Result, TaskContext};
use sb_io::{Reader, SoulsFile, Vector3};
use sb_project::locators::resource_name::normalize;
use sb_render::flver_materials::{is_character_model, FlverMaterial, MaterialOptions, MaterialTexture};
use sb_render::flver_model::{sources_of_flver2, ModelData};
use sb_render::resources::{Container, ContainerError, StoredFiles};
use sb_resources::material_definitions::shader_name;
use sb_settings::{Localization, Settings};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

pub fn register(r: &mut Registry) {
    // Maps and folders that are selected count too: they stand for what is in them
    r.query("map/obj-export/selected", |project, args: ObjExportArgs| {
        Ok(project.parts.get::<MapViews>()?.get(args.view)?.objects().len())
    });
    r.task("map/obj-export/run", |cx, args: ObjExportArgs| crate::extraction::export_legacy(&cx, args.view));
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

/// Geometry already held by the viewport is borrowed for the duration of the export.
pub(crate) struct Model<'a> {
    pub file: ModelFile,
    pub flver: Cow<'a, Flver2>,
    pub materials: Vec<BTreeMap<MaterialTexture, String>>,
}

fn geometry<'a>(
    files: &StoredFiles,
    part: &'a Part,
    words: &Localization,
) -> std::result::Result<Cow<'a, Flver2>, String> {
    let name = &part.model.name;
    let failed = |message: &str| words.format("MAP_MapExtraction_Warning_Model_Read", &[name, &message]);
    if let Some(held) = &part.displayed {
        match held.model.as_ref().and_then(|model| model.data.as_ref()) {
            Some(ModelData::Flver2(data)) => return Ok(Cow::Borrowed(data)),
            Some(ModelData::Flver0(_)) => return Err(failed(words.get("MAP_MapExtraction_Skip_Flver0"))),
            None => {}
        }
        if let Some(source) = &held.source {
            return source.read_flver(files.project, files.options).map(Cow::Owned).map_err(|e| failed(&e.to_string()));
        }
    }
    let Container::Project(path) = &part.model.container else {
        return Err(words.format("MAP_MapExtraction_Warning_Container_Missing", &[&part.model.container.path()]));
    };
    let container = path.as_str();
    match files.model(path, name) {
        Ok(Some(bytes)) => {
            Flver2::read_from(&mut Reader::new(false, &bytes)).map(Cow::Owned).map_err(|e| failed(&e.to_string()))
        }
        Ok(None) => Err(words.format("MAP_MapExtraction_Warning_Model_Missing", &[name, &container])),
        Err(ContainerError::Missing) => Err(words.format("MAP_MapExtraction_Warning_Container_Missing", &[&container])),
        Err(error) => Err(failed(&error.to_string())),
    }
}

/// Resolve each source only once, including the exact binder entry used by the viewport.
pub(crate) fn read_models<'a>(
    cx: &TaskContext,
    files: &StoredFiles,
    parts: &'a [Part],
    words: &Localization,
    warnings: &mut Vec<String>,
) -> Result<Vec<Model<'a>>> {
    let mut seen = HashSet::new();
    let mut models = Vec::new();
    for (index, part) in parts.iter().enumerate() {
        cx.progress(index, parts.len())?;
        if !seen.insert(&part.model) {
            continue;
        }
        match geometry(files, part, words) {
            Ok(flver) => models.push(Model { file: part.model.clone(), flver, materials: Vec::new() }),
            Err(error) => warnings.push(error),
        }
    }
    Ok(models)
}

/// The textures that the viewport draws the materials with. Without the data of the Material Editor only those that the models
/// name themselves are known.
pub(crate) fn find_materials(project: &Project, game: ProjectType, settings: &Settings, models: &mut [Model<'_>]) {
    let bank = project.parts.get::<MaterialBank>().ok();
    let mut definitions = HashMap::new();
    for model in models {
        let sources = sources_of_flver2(&model.flver.materials, &model.flver.gx_lists);
        let options = MaterialOptions {
            has_textures: true,
            is_character: is_character_model(&model.file.name, [model.file.container.path().as_str()]),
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
pub(crate) fn centre_of(placed: &[(&Part, usize)], models: &[Model<'_>], has_node_in_color: bool) -> Vector3 {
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

/// The MTL (`BuildMtl`). `texture` gives the file of a texture and whether it is transparent.
pub fn mtl_text<'a>(
    materials: &'a [UsedMaterial],
    texture: impl Fn(&'a UsedMaterial, MaterialTexture) -> Option<(&'a str, bool)>,
) -> String {
    let mut alpha = HashSet::new();
    let mut paths = indexmap::IndexMap::new();
    for material in materials {
        let row = [ALBEDO, NORMAL, SPECULAR, EMISSIVE].map(|slot| {
            let (file, transparent) = texture(material, slot)?;
            if transparent {
                alpha.insert(file);
            }
            Some(file.to_owned())
        });
        paths.insert(material.name.clone(), row);
    }
    crate::extraction::wavefront::mtl(&paths, |row| Ok(row.clone()), |file| alpha.contains(file))
        .expect("Material paths are already resolved")
}
