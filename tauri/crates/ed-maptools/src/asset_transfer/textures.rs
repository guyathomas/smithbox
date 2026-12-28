//! The tab Textures: finds the textures that a map lacks and copies them (`MapTextureTransferTool.cs`).

use std::collections::{BTreeMap, HashSet};

use ed_map::entities::Role;
use ed_map::session::{MapViews, OpenMap};
use ed_texture::bank::TextureBank;
use sb_contract::{AppError, Project, Registry, Result, TaskContext};
use sb_core::filter::{Candidate, Filter};
use sb_edit::Edit;
use sb_fields::Value;
use sb_project::locators::models::{map_asset_name, map_piece, object};
use sb_project::locators::{asset_map_id, ResourceDescriptor};
use sb_project::project_model::ProjectModel;
use sb_project::vfs::VfsPath;
use sb_settings::{Localization, Settings};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::apply::{copy_reviewed, has_bank, Copied, Review, TextureRequest};
use super::names::{sort_key, MapTextures};
use super::scan::{binders_of, scan, Model, ScanInput};
use crate::query::scope::shown_map;

pub(super) fn register(r: &mut Registry) {
    r.query("map/texture-transfer/review", Review::new);
    r.query("map/texture-transfer/state", |project, args: OfView| state(project, args.view));
    r.query("map/texture-transfer/find", |_, args: FindTextures| {
        let filter = Filter::parse(&args.search, args.exact);
        let found = args.names.into_iter().filter(|name| filter.matches(&Candidate::new(name)));
        Ok(found.collect::<Vec<String>>())
    });
    r.task("map/texture-transfer/scan", |cx, args: OfView| {
        let input = cx.read(|project| scan_input(project, args.view))?;
        let found = scan(&cx, &input)?;
        found.problems.iter().for_each(|problem| tracing::warn!("{problem}"));
        Ok(found)
    });
    r.task("map/texture-transfer/add", |cx, args: AddTextures| add(&cx, &args));
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[ts(rename = "MapTextureTransferView")]
pub struct OfView {
    pub view: u32,
}

/// The found textures are the page's, which has them searched here.
#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "FindMapTextures")]
pub struct FindTextures {
    pub names: Vec<String>,
    pub search: String,
    pub exact: bool,
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "AddMapTextures")]
pub struct AddTextures {
    /// The name of the map whose binders get them.
    pub map: String,
    pub textures: Vec<TextureRequest>,
    #[serde(default)]
    #[ts(optional)]
    pub(super) review: Option<Review>,
}

/// What can be done for the map that a view shows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "MapTextureTransferState")]
pub struct State {
    /// Whether the textures of maps are in binders that others don't share.
    pub is_supported: bool,
    /// `None` when none is loaded.
    pub map: Option<TargetMap>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "MapTextureTransferMap")]
pub struct TargetMap {
    pub name: String,
    /// What the binders belong to: an area, or the map.
    pub key: String,
    /// The names of the binders' files.
    pub binders: Vec<String>,
    /// Whether the Texture Editor has unsaved changes in one of them.
    pub has_unsaved: bool,
}

fn state(project: &Project, view: u32) -> Result<State> {
    let model = project.parts.get::<ProjectModel>()?;
    let kind = MapTextures::of(model.descriptor.project_type);
    let map = shown_map(project, view)?.filter(|_| kind.has_binders());
    let map = map.map(|map| {
        let binders = binders_of(model, map.name());
        let bank = project.parts.get::<TextureBank>().ok();
        let is_unsaved = |path: &VfsPath| {
            let container = bank.and_then(|bank| bank.find(path));
            container.is_some_and(|container| project.documents().is_unsaved(container.doc))
        };
        TargetMap {
            name: map.name().to_owned(),
            key: kind.key_of_map(map.name()).unwrap_or_default(),
            has_unsaved: binders.iter().any(is_unsaved),
            binders: binders.iter().map(|path| path.file_name().to_owned()).collect(),
        }
    });
    Ok(State { is_supported: kind.has_binders(), map })
}

/// The name of the model that a part has.
pub(super) fn model_name(map: &OpenMap, part: u32) -> Option<String> {
    match map.value(part, "ModelName") {
        Ok(Value::String(name)) if !name.is_empty() => Some(name),
        _ => None,
    }
}

/// The models of parts, each once. `piece` gives the file of a map piece and its name there.
pub(super) fn models_of<'a>(
    model: &ProjectModel,
    parts: impl Iterator<Item = (bool, &'a str)>,
    piece: impl Fn(&str) -> (Option<VfsPath>, String),
) -> Vec<Model> {
    let mut counts: BTreeMap<(String, bool), (&str, usize)> = BTreeMap::new();
    for (is_piece, name) in parts {
        counts.entry((sort_key(name), !is_piece)).or_insert((name, 0)).1 += 1;
    }
    let models = counts.into_iter().map(|((_, is_object), (name, parts))| {
        let (container, inner) = match is_object {
            true => (object(model, name).container(model), name.to_owned()),
            false => piece(name),
        };
        Model { name: name.to_owned(), container, inner, parts }
    });
    models.collect()
}

fn scan_input(project: &Project, view: u32) -> Result<ScanInput> {
    let words = project.shared.get::<Localization>();
    let model = project.parts.get::<ProjectModel>()?;
    let map = shown_map(project, view)?.ok_or_else(|| AppError::refused(words.get("MAP_TextureTransfer_No_Map")))?;
    let only_selected = project.shared.get::<Settings>().map_editor.MapEditor_TextureTransfer_SelectionOnly;
    let selected: HashSet<_> = project.parts.get::<MapViews>()?.get(view)?.objects().iter().copied().collect();
    let objects = map.objects().iter().copied().filter(|object| !only_selected || selected.contains(object));
    let parts = objects.filter_map(|object| {
        let is_piece = match Role::of(map.entity(object).ok()?.entry()?)? {
            Role::MapPiece => true,
            Role::Asset => false,
            _ => return None,
        };
        Some((is_piece, model_name(map, object)?))
    });
    let parts: Vec<_> = parts.collect();
    if parts.is_empty() {
        return Err(AppError::refused(words.get("MAP_TextureTransfer_No_Parts")));
    }
    let folder = asset_map_id(model, map.name()).unwrap_or_default();
    let models = models_of(model, parts.iter().map(|(is_piece, name)| (*is_piece, name.as_str())), |name| {
        let inner = map_asset_name(model, &folder, name).unwrap_or_default();
        let file: ResourceDescriptor = map_piece(model, &folder, &inner);
        (file.container(model), inner)
    });
    ScanInput::new(project, map.name(), models)
}

/// What came of copying textures, for the page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "AddedMapTextures")]
pub struct Added {
    pub text: String,
    pub errors: Vec<String>,
}

fn add(cx: &TaskContext, args: &AddTextures) -> Result<Added> {
    let words = cx.shared().get::<Localization>();
    if !has_bank(cx)? {
        return Err(AppError::refused(words.get("MAP_TextureTransfer_Error_No_Bank")));
    }
    let targets = cx.read(|project| {
        Review::check(project, &args.map, args.review.as_ref())?;
        Ok(binders_of(project.parts.get::<ProjectModel>()?, &args.map))
    })?;
    let Copied { added, low_detail, saved, skipped, errors } =
        copy_reviewed(cx, &targets, &args.textures, args.review.as_ref())?;
    let mut text = words.format("MAP_TextureTransfer_Added", &[&added, &low_detail, &saved]);
    if skipped > 0 {
        text = format!("{text}\n{}", words.format("MAP_TextureTransfer_Added_Skipped", &[&skipped]));
    }
    errors.iter().for_each(|error| tracing::error!("{error}"));
    tracing::info!("{text}");
    Ok(Added { text, errors })
}
