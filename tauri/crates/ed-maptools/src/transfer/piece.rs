//! Port a map piece under a free number, without overwriting an existing model.
use std::collections::HashSet;

use ed_model::model_core::{ModelBank, ModelList};
use sb_contract::{AppError, Project, ProjectType, Result, TaskContext};
use sb_edit::Edit;
use sb_project::locators::{asset_map_id, models};
use sb_project::project_model::{containers_game, read_options, FileData, FileEntry, FileKind, ProjectModel};
use sb_project::vfs::{NewProjectFile, VfsPath};
use sb_settings::Settings;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::profile::{map_id, Piece};

#[derive(Clone, Serialize, Deserialize, PartialEq, Eq, TS, Debug)]
pub(super) struct PieceRequest {
    pub source_map: String,
    pub stem: String,
    pub target: String,
    pub number: Option<String>,
}

#[derive(Clone, Serialize, Deserialize, PartialEq, Eq, TS, Debug)]
pub(super) struct PiecePlan {
    pub request: PieceRequest,
    pub source_path: String,
    pub target_path: String,
    pub asset_map: String,
    pub target_stem: String,
    pub model: String,
}

pub(crate) fn assets<'a>(
    project: &'a ProjectModel,
    map: &'a str,
) -> impl Iterator<Item = &'a sb_project::project_model::FileEntry> {
    project.locator.list(FileKind::MapPieces).iter().filter(move |entry| {
        entry.folder().trim_end_matches('/').rsplit('/').next().is_some_and(|s| s.eq_ignore_ascii_case(map))
    })
}

pub(crate) fn folder(project: &ProjectModel, map: &str) -> Result<String> {
    if !map_id(map) {
        return Err(AppError::invalid("Expected a map ID"));
    }
    asset_map_id(project, map).filter(|id| map_id(id)).ok_or_else(|| AppError::invalid("Unknown asset map"))
}

pub(crate) fn path(project: &ProjectModel, map: &str, stem: &str) -> Option<VfsPath> {
    let expected = models::map_piece(project, map, stem).container(project);
    assets(project, map)
        .filter(|entry| entry.name.eq_ignore_ascii_case(stem))
        .min_by_key(|entry| (expected.as_ref() != Some(&entry.path), !entry.path.has_extension("dcx")))
        .map(|entry| entry.path.clone())
        .or(expected)
}

pub(super) fn prepare(
    project: &ProjectModel,
    mut request: PieceRequest,
    reserved: &mut HashSet<String>,
) -> Result<PiecePlan> {
    if !map_id(&request.source_map) {
        return Err(AppError::invalid("Invalid source asset map"));
    }
    let game = project.descriptor.project_type;
    let piece = Piece::parse(game, &request.stem)
        .ok_or_else(|| AppError::invalid(format!("Unrecognized map piece {}", request.stem)))?;
    let target = folder(project, &request.target)?;
    let occupied: HashSet<_> = assets(project, &target).map(|e| e.name.to_ascii_lowercase()).collect();
    let used = |stem: &str| {
        let name = stem.to_ascii_lowercase();
        occupied.contains(&name) || reserved.contains(&name)
    };
    let number = match &request.number {
        Some(number) => number.clone(),
        None => piece.suggest(&target, used).ok_or_else(|| AppError::conflict("No free model number"))?,
    };
    let (stem, model) = piece
        .names(&target, &number)
        .ok_or_else(|| AppError::invalid(format!("Use exactly {} digits", piece.number.len())))?;
    if used(&stem) {
        return Err(AppError::conflict(format!("{stem} already exists")));
    }
    let source =
        path(project, &request.source_map, &request.stem).ok_or_else(|| AppError::not_found("Map piece not found"))?;
    let (_, ext) =
        source.file_name().split_once('.').ok_or_else(|| AppError::invalid("Missing map piece extension"))?;
    let target_path = models::map_piece(project, &target, &stem)
        .container(project)
        .ok_or_else(|| AppError::invalid("This map has no models"))?
        .parent()
        .join(&format!("{stem}.{ext}"))?;
    reserved.insert(stem.to_ascii_lowercase());
    request.number = Some(number);
    Ok(PiecePlan {
        request,
        source_path: source.as_str().into(),
        target_path: target_path.as_str().into(),
        asset_map: target,
        target_stem: stem,
        model,
    })
}

pub(super) fn plan(project: &Project, args: PieceRequest) -> Result<PiecePlan> {
    prepare(project.parts.get()?, args, &mut HashSet::new())
}

pub(super) struct Prepared {
    plan: PiecePlan,
    entry: FileData,
    file: NewProjectFile,
}

/// Both transfer tools publish files after the Model Editor built its own index.
pub(crate) fn register_piece(project: &mut Project, entry: FileEntry) -> Result<()> {
    let model = project.parts.get_mut::<ProjectModel>()?;
    let game = model.descriptor.project_type;
    model.locator.add(vec![entry.clone()]);
    if let Some(mut bank) = project.parts.remove::<ModelBank>() {
        bank.add_file(project, ModelList::MapPieces, &entry, game);
        project.parts.insert(bank);
    }
    Ok(())
}

impl Prepared {
    pub fn stage(cx: &TaskContext, project: &ProjectModel, piece: PiecePlan) -> Result<Self> {
        if prepare(project, piece.request.clone(), &mut HashSet::new())? != piece {
            return Err(AppError::conflict("The map piece plan has changed"));
        }
        let from = VfsPath::new(&piece.source_path)?;
        let to = VfsPath::new(&piece.target_path)?;
        let source = project.files.fs().read(&from)?;
        let settings = cx.shared().get::<Settings>();
        let options = read_options(containers_game(project.descriptor.project_type)?, &settings);
        let bytes = super::rename::rename(
            &source,
            &piece.request.stem,
            &piece.target_stem,
            &piece.request.source_map,
            &piece.asset_map,
            &options,
        )?;
        cx.check()?;
        let file = project.files.stage_new(&to, &bytes)?;
        let extension = to.file_name().split('.').nth(1).unwrap_or_default().to_ascii_lowercase().into();
        let entry = FileData {
            path: to,
            name: piece.target_stem.clone(),
            extension,
            archive: project.files.root().file_name().unwrap_or_default().to_string_lossy().as_ref().into(),
            is_added: true,
        };
        Ok(Self { plan: piece, entry, file })
    }

    pub fn publish_all(
        project: &mut Project,
        pieces: Vec<Self>,
        edit: impl FnOnce(&mut Project) -> Result<()>,
    ) -> Result<()> {
        let model = project.parts.get::<ProjectModel>()?;
        for piece in &pieces {
            if model.locator.find(&piece.entry.path).is_some()
                || assets(model, &piece.plan.asset_map).any(|entry| entry.name.eq_ignore_ascii_case(&piece.entry.name))
            {
                return Err(AppError::conflict("The destination is already in use"));
            }
        }
        // Publish only with the edit that needs these files. On an edit failure
        // the VFS backs out the files before the locator can expose them.
        let (files, entries): (Vec<_>, Vec<_>) = pieces.into_iter().map(|piece| (piece.file, piece.entry)).unzip();
        NewProjectFile::commit_group(files, || edit(project))?;
        for entry in entries {
            register_piece(project, entry.into())?;
        }
        project.update_unsaved();
        Ok(())
    }
}

#[derive(Deserialize, TS)]
pub(super) struct AssignPiece {
    view: u32,
    doc: sb_contract::DocId,
    version: u32,
    objects: Vec<u32>,
}

#[derive(Deserialize, TS)]
pub(super) struct Port {
    plan: PiecePlan,
    assign: Option<AssignPiece>,
}

pub(super) fn write(cx: TaskContext, args: Port) -> Result<PiecePlan> {
    let project = cx.read(|project| Ok(project.parts.get::<ProjectModel>()?.clone()))?;
    let prepared = Prepared::stage(&cx, &project, args.plan)?;
    cx.edit(|project| {
        project.take_back()?;
        let edit = if let Some(assign) = args.assign {
            project.check_version(assign.doc, assign.version)?;
            let map = super::parts::get(project, assign.view, assign.doc)?;
            let view = project.parts.get::<ed_map::session::MapViews>()?.get(assign.view)?;
            let selected = map.objects().iter().copied().filter(|&id| {
                view.is_selected(id)
                    && map.entity(id).ok().and_then(|e| e.role()) == Some(ed_map::entities::Role::MapPiece)
            });
            if map.name() != prepared.plan.request.target || !selected.eq(assign.objects.iter().copied()) {
                return Err(AppError::conflict("The selected map pieces have changed"));
            }
            Some(crate::browsers::models::switch(project, &assign.objects, &prepared.plan.model)?)
        } else {
            None
        };
        let result = prepared.plan.clone();
        cx.check()?;
        Prepared::publish_all(project, vec![prepared], |project| {
            if let Some(step) = edit {
                step.run(project)?;
            }
            Ok(())
        })?;
        Ok(result)
    })
}

#[derive(Serialize, TS)]
pub(super) struct TransferFiles {
    game: ProjectType,
    textures: bool,
    maps: Vec<String>,
    pieces: bool,
}

pub(super) fn files(project: &Project, _: ()) -> Result<TransferFiles> {
    let project = project.parts.get::<ProjectModel>()?;
    let game = project.descriptor.project_type;
    // The shared model browser pages the catalog itself. Tool availability
    // shouldn't serialize every piece in a retail project.
    let pieces = project.locator.list(FileKind::MapPieces).iter().any(|f| {
        f.folder().trim_end_matches('/').rsplit('/').next().is_some_and(map_id) && Piece::parse(game, &f.name).is_some()
    });
    let maps = sb_maps::read::map_names(project).into_iter().filter(|m| map_id(m)).map(str::to_owned).collect();
    Ok(TransferFiles { game, pieces, maps, textures: super::profile::textures(game) })
}
