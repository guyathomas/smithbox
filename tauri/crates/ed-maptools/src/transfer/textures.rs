//! The plan also controls which project paths the apply task may read or modify.
use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use ed_map::session::MapViews;
use sb_contract::{AppError, DocId, Part, Project, Result, TaskContext};
use sb_edit::Edit;
use sb_project::locators::models;
use sb_project::project_model::{containers_game, read_options, FileKind, ProjectModel};
use sb_settings::Settings;
use serde::Deserialize;
use ts_rs::TS;

use super::{parts, piece, profile, scan};

#[derive(Deserialize, TS)]
pub(super) enum Origin {
    Piece { asset_map: String, stem: String },
    Map { doc: DocId, objects: Option<Vec<u32>> },
}

#[derive(Deserialize, TS)]
pub(super) struct Scan {
    pub view: u32,
    pub target: String,
    pub origin: Origin,
}

struct Analysis {
    id: u32,
    version: Option<(DocId, u32)>,
    result: Option<Arc<scan::TextureScan>>,
}

#[derive(Default)]
struct Plans(HashMap<u32, Analysis>);
impl Part for Plans {}

fn input(project: &Project, args: &Scan) -> Result<scan::Input> {
    let model = project.parts.get::<ProjectModel>()?;
    let game = model.descriptor.project_type;
    if !profile::textures(game) || !profile::map_id(&args.target) {
        return Err(AppError::invalid("This map has no transferable texture binders"));
    }
    let target = profile::key(game, &args.target).ok_or_else(|| AppError::invalid("Unknown target"))?;
    let mut paths = model
        .locator
        .list(FileKind::PackedTextures)
        .iter()
        .filter(|entry| profile::binder(game, entry.path.as_str()).is_some())
        .map(|entry| entry.path.clone())
        .collect::<Vec<_>>();
    paths.sort_by(|a, b| a.key().cmp(b.key()));
    let models = match &args.origin {
        Origin::Piece { asset_map, stem } => {
            if !profile::map_id(asset_map) || profile::Piece::parse(game, stem).is_none() {
                return Err(AppError::invalid("Invalid map piece"));
            }
            vec![scan::Model {
                name: stem.clone(),
                parts: 1,
                path: piece::path(model, asset_map, stem),
                inner: stem.clone(),
            }]
        }
        Origin::Map { doc, objects } => {
            let map = parts::get(project, args.view, *doc)?;
            let asset = piece::folder(model, map.name())?;
            let mut grouped = BTreeMap::new();
            for part in parts::rows(project, map, objects.as_deref())? {
                if part.dummy && objects.is_none() {
                    continue;
                }
                *grouped.entry((part.model, part.piece)).or_insert(0usize) += 1;
            }
            grouped
                .into_iter()
                .map(|((name, is_piece), parts)| {
                    let (inner, path) = if is_piece {
                        let stem = models::map_asset_name(model, &asset, &name).unwrap_or_default();
                        let path = piece::path(model, &asset, &stem);
                        (stem, path)
                    } else {
                        (name.clone(), models::object(model, &name).container(model))
                    };
                    scan::Model { name, parts, path, inner }
                })
                .collect()
        }
    };
    let options = read_options(containers_game(game)?, &project.shared.get::<Settings>());
    Ok(scan::Input { game, target, paths, models, options })
}

fn stale() -> AppError {
    AppError::conflict("Scan the textures again before copying")
}

pub(super) fn scan(cx: TaskContext, args: Scan) -> Result<scan::TextureScan> {
    let (input, files, id) = cx.edit(|project| {
        project.parts.get::<MapViews>()?.get(args.view)?;
        let input = input(project, &args)?;
        let files = project.parts.get::<ProjectModel>()?.files.clone();
        let id = project.new_id();
        let version = match args.origin {
            Origin::Map { doc, .. } => Some((doc, project.documents().version(doc).ok_or_else(stale)?)),
            Origin::Piece { .. } => None,
        };
        project.parts.get_or_default::<Plans>().0.insert(args.view, Analysis { id, version, result: None });
        Ok((input, files, id))
    })?;
    let mut result = input.run(
        |path| files.fs().read(path),
        |a, b| files.read_pair(a, b, |file| files.fs().read(file)),
        |i, n, label| {
            cx.message(label);
            cx.progress(i, n)
        },
    )?;
    result.id = id;
    // Only immutable rows of a finished scan can authorize a copy.
    let result = Arc::new(result);
    cx.edit(|project| {
        current(project, args.view, id)?;
        project.parts.get_mut::<Plans>()?.0.get_mut(&args.view).ok_or_else(stale)?.result = Some(result.clone());
        Ok(())
    })?;
    Ok((*result).clone())
}

fn current(project: &Project, view: u32, id: u32) -> Result<&Analysis> {
    project.parts.get::<MapViews>()?.get(view)?;
    let plan = project.parts.get::<Plans>()?.0.get(&view).filter(|p| p.id == id).ok_or_else(stale)?;
    if let Some((doc, version)) = plan.version {
        project.check_version(doc, version)?;
    }
    Ok(plan)
}

pub(super) fn snapshot(project: &Project, view: u32, id: u32) -> Result<Arc<scan::TextureScan>> {
    current(project, view, id)?.result.clone().ok_or_else(stale)
}

pub(super) fn consume(project: &mut Project, view: u32, id: u32) -> Result<()> {
    current(project, view, id)?;
    project.parts.get_mut::<Plans>()?.0.remove(&view);
    Ok(())
}
