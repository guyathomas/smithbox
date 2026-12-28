//! What is told about materials: a summary of one, the checks, the search with its mass edit, and materials as JSON.

mod checks;
mod file_checks;
mod preview;
mod search;
mod shader;
mod transfer;

use sb_contract::list::VanillaStatus;
use sb_contract::{DocId, Project, Registry, Result};
use sb_edit::Edit;
use serde::Serialize;
use ts_rs::TS;

use crate::bank::{MaterialBank, VanillaMaterials};
use crate::edit::{removed_entries, OfFile};
use crate::material::{short_name, EntryList, MaterialKinds, MaterialSource, Templates};
use crate::scans::MaterialUsage;

pub use checks::{check_file, findings, CheckMaterials, CheckResults, CheckScope, FileProblem, MaterialProblem};
pub use preview::{MaterialPreview, OfPath, PreviewedMaterial};
pub use search::{MassEdit, ReplacePaths, ReplaceValues, SearchHit, SearchMaterials, SearchResults};
pub use shader::{MaterialShader, MaterialSlot};
pub use transfer::{ExportFile, ExportModified, Exported, ImportFile, OfEntryText};

pub(crate) use search::LastSearches;

pub fn register(r: &mut Registry) {
    r.query("material/binders", binders);
    r.query("material/file", file);
    checks::register(r);
    file_checks::register(r);
    preview::register(r);
    search::register(r);
    shader::register(r);
    transfer::register(r);
}

/// A binder with materials.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct BinderInfo {
    pub doc: DocId,
    pub source: MaterialSource,
    /// The file name without its extensions.
    pub name: String,
    pub path: String,
    /// How many files are in it, also those that aren't materials.
    pub files: usize,
    pub is_unsaved: bool,
}

fn binders(project: &Project, (): ()) -> Result<Vec<BinderInfo>> {
    let info = |binder: &crate::bank::Binder| BinderInfo {
        doc: binder.doc,
        source: binder.source,
        name: binder.name.clone(),
        path: binder.path.as_str().to_owned(),
        files: binder.files().len(),
        is_unsaved: project.documents().is_unsaved(binder.doc),
    };
    Ok(project.parts.get::<MaterialBank>()?.binders().iter().map(info).collect())
}

/// What the panels around the properties of a material show. It changes with its `docs` and, after a scan, with every
/// `view-changed`.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct MaterialInfo {
    /// The name in the binder, a whole path.
    pub key: String,
    pub short_name: String,
    pub source: MaterialSource,
    pub is_unsaved: bool,
    /// Against the game's own file.
    pub vanilla: VanillaStatus,
    /// Their texts are `MAT_Kind_<kind>`.
    pub kinds: Vec<String>,
    /// The short name of the shader. Empty without one.
    pub shader: String,
    /// How many models use it. Null when the models weren't scanned.
    pub used_by: Option<usize>,
    /// The names of what the game's material has and this one doesn't. `material/entries/restore` adds them.
    pub removed: Vec<String>,
    /// The params that all other materials of the shader have and this one doesn't. `material/entries/add-missing` adds
    /// them, and `missingTextures`.
    pub missing_params: Vec<String>,
    /// The same for samplers or textures.
    pub missing_textures: Vec<String>,
    pub problems: Vec<MaterialProblem>,
    pub version: u32,
    pub docs: Vec<DocId>,
}

fn file(project: &Project, args: OfFile) -> Result<MaterialInfo> {
    let parts = &project.parts;
    let (binder, file, material) = parts.get::<MaterialBank>()?.material(args.file)?;
    let usage = parts.get::<MaterialUsage>()?;
    let name = short_name(&file.key);
    let kinds = MaterialKinds::of(&file.key, material);
    let (missing_params, missing_textures): (Vec<_>, Vec<_>) =
        parts.get::<Templates>()?.missing(material).into_iter().partition(|entry| entry.list == EntryList::Params);
    let names = |entries: Vec<crate::material::TemplateEntry>| {
        entries.iter().map(|entry| entry.entry.as_ref().name().to_owned()).collect()
    };
    Ok(MaterialInfo {
        key: file.key.to_string(),
        short_name: name.to_owned(),
        source: binder.source,
        is_unsaved: file.is_modified(),
        vanilla: parts.get::<VanillaMaterials>()?.status(binder, file),
        kinds: kinds.names(),
        shader: short_name(material.shader_path()).to_owned(),
        used_by: usage.has_scan().then(|| usage.uses(name).len()),
        removed: removed_entries(project, args.file)?
            .iter()
            .map(|(_, entry)| entry.as_ref().name().to_owned())
            .collect(),
        missing_params: names(missing_params),
        missing_textures: names(missing_textures),
        problems: check_file(project, binder, file)?,
        version: project.version(),
        docs: vec![binder.doc],
    })
}
