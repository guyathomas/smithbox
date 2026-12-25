//! A material as another editor shows it, such as the Model Editor below the path that a model names.

use sb_contract::{DocId, Project, Registry, Result};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::bank::MaterialBank;
use crate::material::{short_name, EntryList, EntryRef, Material, MaterialSource, Value};

pub(super) fn register(r: &mut Registry) {
    r.query("material/preview", preview);
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "OfMaterialPath")]
pub struct OfPath {
    /// As a model has it. Only the file name counts.
    pub path: String,
}

/// What is in the file that a model gets for a path (`ModelPropertyDecorators.MaterialPreview`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
pub struct MaterialPreview {
    /// Null when there is no such file.
    pub material: Option<PreviewedMaterial>,
    pub docs: Vec<DocId>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
pub struct PreviewedMaterial {
    /// The file name with its extension.
    pub name: String,
    pub source: MaterialSource,
    pub shader: String,
    /// The source path of a MATBIN, the description of an MTD.
    pub note: String,
    /// The names and values.
    pub params: Vec<(String, String)>,
    /// The types and paths of the samplers or textures.
    pub textures: Vec<(String, String)>,
}

fn preview(project: &Project, args: OfPath) -> Result<MaterialPreview> {
    let bank = project.parts.get::<MaterialBank>()?;
    // One that is added later is found, too
    let docs = bank.binders().iter().map(|binder| binder.doc).collect();
    // A path that ends with a slash or is empty names nothing
    let file = Some(&*args.path).filter(|path| !short_name(path).is_empty()).and_then(|path| bank.file_of(path));
    let Some(file) = file else { return Ok(MaterialPreview { material: None, docs }) };
    let (_, file, material) = bank.material(file)?;
    let (shader, note) = match &**material {
        Material::Mtd(mtd) => (&mtd.shader_path, &mtd.description),
        Material::Matbin(matbin) => (&matbin.shader_path, &matbin.source_path),
    };
    let texture = |entry: EntryRef| match entry {
        EntryRef::Sampler(sampler) => (sampler.r#type.clone(), sampler.path.clone()),
        EntryRef::Texture(texture) => (texture.r#type.clone(), texture.path.clone()),
        entry => (entry.name().to_owned(), String::new()),
    };
    let param =
        |entry: EntryRef| (entry.name().to_owned(), entry.value().as_ref().map(Value::text).unwrap_or_default());
    let material = PreviewedMaterial {
        name: file.key.rsplit(['\\', '/']).next().unwrap_or_default().to_owned(),
        source: material.source(),
        shader: shader.clone(),
        note: note.clone(),
        params: material.list(EntryList::Params).map(param).collect(),
        textures: material.list(material.texture_list()).map(texture).collect(),
    };
    Ok(MaterialPreview { material: Some(material), docs })
}
