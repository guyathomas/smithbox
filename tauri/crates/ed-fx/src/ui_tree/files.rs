//! The textures, models and animations that a value can name: which file it is, all of a kind, and importing one
//! (`FxInspector.Resources.cs`).

use sb_contract::list::ListContent;
use sb_contract::{AppError, DocId, ListRow, ListSource, Project, Registry, Result};
use sb_core::filter::{Candidate, Filter};
use sb_project::vfs::VfsPath;
use serde::{Deserialize, Serialize};
use serde_json::Value as Json;
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::Arc;
use ts_rs::TS;

use super::codec::GameTextures;
use crate::core::binders::resource_key;
use crate::core::{extensions, import_resource, parse_int, FxBank, IndexedResource, NewImport, ResourceKind};

pub(super) fn register(r: &mut Registry) {
    r.list("fx/resource/files", Arc::new(Files));
    r.query("fx/resource/id", |_, args: ReadFxResource| Ok(read_id(&args.text)));
    r.query("fx/resource/suggest", |project, args: SuggestFxResource| {
        let free = project.parts.get::<FxBank>()?.free_resource_id();
        let own = resource_key(&args.path).map(|key| key.id).filter(|id| *id > 0);
        Ok(SuggestedFxResource { id: own.unwrap_or(free), free })
    });
    r.query("fx/resource/plan", |project, args: OfFxResource| plan(project, &args));
    r.task("fx/resource/import", |cx, args: ImportFxResource| {
        let OfFxResource { doc, kind, id, texture_type } = args.resource;
        let new = NewImport { doc, kind: kind.into(), id, texture_type, path: args.path };
        Ok(import_resource(&cx, &new, &GameTextures)?.file_name.clone())
    });
}

/// What a value can be the number of.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(rename = "FxResourceKind")]
pub(super) enum Kind {
    Texture,
    Model,
    Animation,
}

impl From<Kind> for ResourceKind {
    fn from(kind: Kind) -> Self {
        match kind {
            Kind::Texture => Self::Texture,
            Kind::Model => Self::Model,
            Kind::Animation => Self::Animation,
        }
    }
}

impl From<ResourceKind> for Kind {
    fn from(kind: ResourceKind) -> Self {
        match kind {
            ResourceKind::Texture => Self::Texture,
            ResourceKind::Model => Self::Model,
            ResourceKind::Animation => Self::Animation,
        }
    }
}

#[derive(Debug, Deserialize, TS)]
struct ReadFxResource {
    text: String,
}

#[derive(Debug, Deserialize, TS)]
struct SuggestFxResource {
    /// The file to import.
    path: String,
}

#[derive(Debug, Serialize, TS)]
struct SuggestedFxResource {
    /// The number in the name of the file, else the free one.
    id: i32,
    free: i32,
}

#[derive(Debug, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
struct OfFxResource {
    /// The effect that uses it.
    doc: DocId,
    kind: Kind,
    id: i32,
    texture_type: Option<String>,
}

#[derive(Debug, Deserialize, TS)]
struct ImportFxResource {
    resource: OfFxResource,
    #[ts(type = "string")]
    path: PathBuf,
}

/// Reads `88300`, `s88300`, `s88300_a`, `s88300_a.tpf`, `s88300.flver.dcx` or a path to one as the number 88300.
fn read_id(text: &str) -> Option<i32> {
    let name = text.trim().rsplit(['/', '\\']).next()?;
    let mut name = name;
    while let Some(dot) = name.rfind('.').filter(|dot| *dot > 0) {
        if name[dot + 1..].starts_with(|c: char| c.is_ascii_digit()) {
            break;
        }
        name = &name[..dot];
    }
    let number = name.strip_prefix(['s', 'S']).filter(|rest| rest.starts_with(|c: char| c.is_ascii_digit()));
    let name = number.unwrap_or(name);
    // The value says itself which type of texture it is
    let end = name.find('_').filter(|end| *end > 0).unwrap_or(name.len());
    parse_int(&name[..end]).filter(|id| *id >= 0)
}

// ---- The file of a value ----

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
pub(super) enum FxFileState {
    /// In a binder, or the binders haven't been looked at.
    Found,
    Missing,
    /// Imported, and in the binders with the next save.
    Pending,
}

/// The number of a resource, and the file that the game loads for it.
#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub(super) struct FxResourceValue {
    pub kind: Kind,
    pub texture_type: Option<String>,
    /// None for the number of no file.
    pub file: Option<String>,
    pub state: FxFileState,
    /// Whether the binders have been looked at, so that there are files to choose from.
    pub can_browse: bool,
    pub can_import: bool,
    /// Whether an animation can be imported for this model.
    pub has_animation: bool,
    /// The extensions of the files that can be imported, without the dot.
    pub extensions: &'static [&'static str],
}

impl FxResourceValue {
    pub fn new(bank: &FxBank, doc: DocId, kind: ResourceKind, texture_type: Option<String>, id: i32) -> Self {
        let has_binders = bank.entry(doc).is_ok_and(|entry| !entry.binders().is_empty());
        let (file, state) =
            if id > 0 { find(bank, kind, texture_type.as_deref(), id) } else { (None, FxFileState::Found) };
        Self {
            kind: kind.into(),
            texture_type,
            file,
            state,
            can_browse: bank.is_indexed(),
            can_import: bank.is_indexed() && has_binders,
            has_animation: kind == ResourceKind::Model && !bank.resources(ResourceKind::Animation).is_empty(),
            extensions: extensions(kind),
        }
    }
}

/// The texture of the value's type if there is one, else the plain one.
fn find(bank: &FxBank, kind: ResourceKind, texture_type: Option<&str>, id: i32) -> (Option<String>, FxFileState) {
    let index = bank.resources(kind);
    let stem = bank.resource_stem(kind, id, texture_type);
    let found = if bank.format().is_ffx() {
        // Their names have 4 to 6 digits
        index.with_id(id)
    } else {
        let plain = || index.get(stem.split('_').next().unwrap_or(&stem));
        let typed = || index.get(&format!("{stem}_{}", texture_type?));
        index.get(&stem).or_else(|| (kind == ResourceKind::Texture).then(|| typed().or_else(plain))?)
    };
    let name = found.map_or(&*stem, |found| &found.name);
    let state = match found {
        _ if bank.pending_resource(kind, name).is_some() => FxFileState::Pending,
        None if bank.is_indexed() => FxFileState::Missing,
        _ => FxFileState::Found,
    };
    (Some(format!("{name}{}", bank.resource_extension(kind))), state)
}

/// What an import would do.
#[derive(Debug, Serialize, TS)]
#[serde(rename_all = "camelCase")]
struct FxResourcePlan {
    file: String,
    /// How many binders have a file with this name. Every effect that uses it there gets the new one.
    replaces: usize,
    /// The names of the binders that it goes into.
    binders: Vec<String>,
}

fn plan(project: &Project, new: &OfFxResource) -> Result<Option<FxResourcePlan>> {
    if new.id <= 0 {
        return Ok(None);
    }
    let bank = project.parts.get::<FxBank>()?;
    let kind = new.kind.into();
    let stem = bank.resource_stem(kind, new.id, new.texture_type.as_deref());
    let is_pending = bank.pending_resource(kind, &stem).is_some();
    let known = bank.resources(kind).get(&stem).filter(|_| !is_pending);
    let binders = bank.resource_binders(bank.entry(new.doc)?);
    Ok(Some(FxResourcePlan {
        replaces: known.map_or(0, |known| known.places.len()),
        binders: binders.iter().map(|binder| binder.path.file_name().to_owned()).collect(),
        file: format!("{stem}{}", bank.resource_extension(kind)),
    }))
}

// ---- All of a kind ----

/// Rows are by the place in the bank's index. Cells: the name, its number, how many binders have it, `1` if the binders of
/// the effect do, `1` if it waits to be saved.
struct Files;

#[derive(Debug, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "FxResourceFilesArgs")]
struct Args {
    doc: DocId,
    kind: Kind,
    texture_type: Option<String>,
    #[serde(default)]
    text: String,
    #[serde(default)]
    exact: bool,
}

impl Args {
    fn of(args: &Json) -> Result<Self> {
        Self::deserialize(args).map_err(|error| AppError::invalid(error.to_string()))
    }
}

impl ListSource for Files {
    fn build(&self, project: &Project, args: &Json) -> Result<ListContent> {
        let args = Args::of(args)?;
        let bank = project.parts.get::<FxBank>()?;
        // A value of a type loads only the textures of that type
        let is_typed = args.kind == Kind::Texture && bank.has_typed_textures();
        let ending = args.texture_type.filter(|name| is_typed && !name.is_empty()).map(|name| format!("_{name}"));
        let filter = Filter::parse(&args.text, args.exact);
        let fits = |resource: &IndexedResource| {
            let is_type = ending.as_ref().is_none_or(|ending| crate::core::has_extension(&resource.name, ending));
            is_type && (filter.is_empty() || filter.matches(&Candidate::new(&resource.name)))
        };
        let files = bank.resources(args.kind.into()).iter().enumerate().filter(|(_, resource)| fits(resource));
        let id = |resource: &IndexedResource| resource_key(&resource.name).map(|key| key.id).filter(|id| *id > 0);
        let mut rows: Vec<_> = files.filter_map(|(row, resource)| Some((id(resource)?, row as u32))).collect();
        rows.sort_unstable();
        Ok(ListContent { rows: rows.into_iter().map(|(_, row)| row).collect(), docs: vec![args.doc] })
    }

    fn rows(&self, project: &Project, args: &Json, rows: &[u32]) -> Result<Vec<ListRow>> {
        let args = Args::of(args)?;
        let bank = project.parts.get::<FxBank>()?;
        let kind = args.kind.into();
        let binders = bank.entry(args.doc).map(|entry| bank.resource_binders(entry)).unwrap_or_default();
        let own: HashSet<&VfsPath> = binders.iter().map(|binder| &binder.path).collect();
        let files: Vec<_> = bank.resources(kind).iter().collect();
        let flag = |is_it: bool| if is_it { "1" } else { "" }.to_owned();
        let row = |row: &u32| {
            let Some(resource) = files.get(*row as usize) else { return ListRow::gone(*row) };
            let id = resource_key(&resource.name).map_or(0, |key| key.id);
            let is_own = resource.places.iter().any(|place| own.contains(place.path()));
            let is_pending = bank.pending_resource(kind, &resource.name).is_some();
            let count = resource.places.len().to_string();
            ListRow::new(*row, vec![resource.name.to_string(), id.to_string(), count, flag(is_own), flag(is_pending)])
        };
        Ok(rows.iter().map(row).collect())
    }
}

#[cfg(test)]
mod tests {
    use super::read_id;

    #[test]
    fn numbers_of_files_are_read() {
        let same =
            ["88300", " 88300 ", "s88300", "S88300_a", "s88300_a.tpf", "s88300.flver.dcx", r"C:\sfx\s88300_3m.tpf"];
        assert!(same.into_iter().chain(["sfx/tex/s88300.tpf"]).all(|text| read_id(text) == Some(88300)));
        assert_eq!(read_id("0"), Some(0));
        for none in ["", "s", "abc", "-1", "s88300b", "1.5", "_a"] {
            assert_eq!(read_id(none), None, "{none}");
        }
    }
}
