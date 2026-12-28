//! EntDuplicateAction to another map, followed by the model and placement changes
//! in the same undo group. Copied model files remain available after undo.
use std::collections::{BTreeMap, HashMap, HashSet};

use ed_map::actions::{duplicate, rename, set_fields, set_transforms, DuplicateOptions};
use ed_map::entities::{find_field, Places, Role};
use ed_map::session::{history, EntityKind, MapSession, MapViews, NewValue, OpenMap};
use sb_contract::{AppError, Description, DocId, Project, Result, TaskContext};
use sb_edit::Edit;
use sb_fields::Value;
use sb_io::Vector3;
use sb_maps::query_core::Random;
use sb_project::locators::models;
use sb_project::project_model::ProjectModel;
use sb_settings::{Localization, Settings};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::piece::{self, PiecePlan, PieceRequest, Prepared};
use crate::asset_transfer::names::{can_port, sort_key};

#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, TS)]
pub(super) struct TransferRow {
    pub id: u32,
    name: String,
    pub model: String,
    pub piece: bool,
    pub dummy: bool,
    selected: bool,
}

#[derive(Deserialize, TS)]
pub(super) struct View {
    view: u32,
    source: Option<DocId>,
    filter: String,
    start: u32,
    count: u32,
    #[ts(optional)]
    for_texture_scan: Option<bool>,
}

#[derive(Serialize, TS)]
pub(super) struct SourceMap {
    id: DocId,
    name: String,
    version: u32,
    active: bool,
}

#[derive(Serialize, TS)]
pub(super) struct TransferPage {
    maps: Vec<SourceMap>,
    rows: Vec<TransferRow>,
    matching: Vec<u32>,
    selected: Vec<u32>,
    selected_pieces: Vec<u32>,
}

pub(super) fn get(project: &Project, view: u32, doc: DocId) -> Result<&OpenMap> {
    let map = project.parts.get::<MapSession>()?.map(doc)?;
    if map.view() != view {
        return Err(AppError::conflict("Map opened in another view"));
    }
    Ok(map)
}

pub(super) fn rows(project: &Project, map: &OpenMap, requested: Option<&[u32]>) -> Result<Vec<TransferRow>> {
    let view = project.parts.get::<MapViews>()?.get(map.view())?;
    let mut ids = requested.map(|v| v.iter().copied().collect::<HashSet<_>>());
    let mut rows = vec![];
    for (id, entity) in map.of_kind(EntityKind::Part) {
        let Some(role @ (Role::MapPiece | Role::Asset | Role::DummyAsset)) = entity.role() else { continue };
        if ids.as_ref().is_some_and(|v| !v.contains(&id)) {
            continue;
        }
        let Some(model) = map.value(id, "ModelName")?.as_str().filter(|s| !s.is_empty()).map(str::to_owned) else {
            continue;
        };
        if let Some(ids) = ids.as_mut() {
            ids.remove(&id);
        }
        rows.push(TransferRow {
            id,
            name: map.name_of(id).into_owned(),
            model,
            piece: role == Role::MapPiece,
            dummy: role == Role::DummyAsset,
            selected: view.is_selected(id),
        });
    }
    if ids.is_some_and(|remaining| !remaining.is_empty()) {
        return Err(AppError::conflict("The source parts have changed"));
    }
    Ok(rows)
}

pub(super) fn page(project: &Project, args: View) -> Result<TransferPage> {
    let active = project.parts.get::<MapViews>()?.get(args.view)?.map();
    let maps = project
        .parts
        .get::<MapSession>()?
        .maps()
        .iter()
        .filter(|m| m.view() == args.view)
        .map(|m| SourceMap {
            id: m.id(),
            name: m.name().to_owned(),
            active: Some(m.name()) == active,
            version: project.documents().version(m.id()).unwrap_or_default(),
        })
        .collect();
    let mut page = TransferPage { maps, rows: vec![], matching: vec![], selected: vec![], selected_pieces: vec![] };
    if let Some(doc) = args.source {
        // A selected DS2 map piece may be scanned, but cannot be transferred.
        let include_pieces = args.for_texture_scan == Some(true)
            || can_port(project.parts.get::<ProjectModel>()?.descriptor.project_type);
        let filter = args.filter.to_lowercase();
        for row in rows(project, get(project, args.view, doc)?, None)? {
            if row.piece && !include_pieces {
                continue;
            }
            if row.selected {
                page.selected.push(row.id);
                if row.piece {
                    page.selected_pieces.push(row.id);
                }
            }
            if !filter.is_empty()
                && !row.name.to_lowercase().contains(&filter)
                && !row.model.to_lowercase().contains(&filter)
            {
                continue;
            }
            page.matching.push(row.id);
            if page.matching.len() > args.start as usize && page.rows.len() < args.count.min(500) as usize {
                page.rows.push(row);
            }
        }
    }
    Ok(page)
}

#[derive(Serialize, Deserialize, TS, PartialEq, Eq, Clone)]
pub(super) struct PartRequest {
    pub view: u32,
    pub source: DocId,
    source_version: u32,
    target: DocId,
    target_version: u32,
    pub objects: Vec<u32>,
}

#[derive(Serialize, Deserialize, TS, PartialEq, Eq, Clone)]
pub(super) struct PartPlan {
    request: PartRequest,
    target: String,
    models: Vec<(String, PiecePlan)>,
    failed: BTreeMap<String, String>,
    transferable: u32,
}

pub(super) fn plan(project: &Project, req: PartRequest) -> Result<PartPlan> {
    if req.source == req.target || req.objects.is_empty() {
        return Err(AppError::invalid("Choose parts and a different map"));
    }
    project.check_version(req.source, req.source_version)?;
    project.check_version(req.target, req.target_version)?;
    let source = get(project, req.view, req.source)?;
    let target = get(project, req.view, req.target)?;
    let model = project.parts.get::<ProjectModel>()?;
    let asset = piece::folder(model, source.name())?;
    let same = piece::folder(model, target.name())?.eq_ignore_ascii_case(&asset);
    let mut seen = HashMap::new();
    let mut reserved = HashSet::new();
    let mut plans = Vec::new();
    let mut failed = BTreeMap::new();
    let mut transferable = 0;
    for row in rows(project, source, Some(&req.objects))? {
        if row.piece && !can_port(model.descriptor.project_type) {
            failed.entry(row.model).or_insert_with(|| {
                project.shared.get::<Localization>().get("MAP_PartTransfer_No_Map_Pieces").to_owned()
            });
            continue;
        }
        if same || !row.piece {
            transferable += 1;
            continue;
        }
        // MapPartTransferTool groups by model name without regard to case.
        // Retain the first spelling in the preview and failure report.
        let ready = seen.entry(sort_key(&row.model)).or_insert_with(|| {
            let stem = models::map_asset_name(model, &asset, &row.model).unwrap_or_default();
            let request =
                PieceRequest { source_map: asset.clone(), stem, target: target.name().to_owned(), number: None };
            match piece::prepare(model, request, &mut reserved) {
                Ok(plan) => {
                    plans.push((row.model.clone(), plan));
                    true
                }
                Err(error) => {
                    failed.insert(row.model.clone(), error.message);
                    false
                }
            }
        });
        if *ready {
            transferable += 1;
        }
    }
    Ok(PartPlan { request: req, target: target.name().into(), models: plans, failed, transferable })
}

pub(crate) use ed_map::scene::placement;

/// Part transfer inherits duplicate IDs and names, but never random rotation.
/// Like MapPartTransferTool, only move to the orb when a viewport is open.
pub(crate) fn transfer_options(
    project: &Project,
    settings: &Settings,
    view: u32,
    target: DocId,
) -> Result<(DuplicateOptions, Option<Vector3>)> {
    let options = DuplicateOptions { turn: None, ..DuplicateOptions::from_settings(settings, Some(target)) };
    let point = if settings.map_editor.MapEditor_PartTransfer_Move_To_Orb {
        match placement(project, view) {
            Ok(point) => Some(point),
            Err(error) if error.code == sb_contract::ErrorCode::NotFound => None,
            Err(error) => return Err(error),
        }
    } else {
        None
    };
    Ok((options, point))
}

pub(crate) fn pull(project: &mut Project, doc: DocId, ids: &[u32], point: Vector3) -> Result<()> {
    if ids.is_empty() {
        return Ok(());
    }
    let map = project.parts.get::<MapSession>()?.map(doc)?;
    let places = Places::of(project, map);
    let positions = ids.iter().map(|&id| Ok(places.world_matrix(id)?.translation())).collect::<Result<Vec<_>>>()?;
    let centre = positions.iter().copied().fold(Vector3::ZERO, |a, b| a + b) / (ids.len() as f32);
    let mut next = Vec::new();
    for (&id, position) in ids.iter().zip(positions) {
        let parent = places.parent_world(id)?.invert().ok_or_else(|| AppError::invalid("The parent has zero scale"))?;
        let mut transform = places.local_transform(id)?;
        transform.position = (point + position - centre).transform(&parent);
        next.push((id, transform));
    }
    if let Some(step) = set_transforms(project, &next, false)? {
        step.run(project)?;
    }
    Ok(())
}

fn switch(
    project: &mut Project,
    doc: DocId,
    ids: &[u32],
    changes: &HashMap<String, String>,
    change_names: bool,
) -> Result<()> {
    if changes.is_empty() {
        return Ok(());
    }
    let map = project.parts.get::<MapSession>()?.map(doc)?;
    let mut names = map.objects().iter().map(|&id| map.name_of(id).to_lowercase()).collect::<HashSet<_>>();
    let mut fields = Vec::new();
    let mut renames = Vec::new();
    let mut next = HashMap::new();
    for &id in ids {
        if map.entity(id)?.role() != Some(Role::MapPiece) {
            continue;
        }
        let before = map.value(id, "ModelName")?;
        let Some(model) = before.as_str().and_then(|s| changes.get(&sort_key(s))) else { continue };
        let path = map
            .fields(id)
            .and_then(|o| find_field(o, "ModelName"))
            .ok_or_else(|| AppError::invalid("Missing ModelName"))?;
        fields.push(NewValue { object: id, path, value: Value::String(model.clone()) });
        if change_names {
            let start = next.entry(model).or_insert(0u32);
            let name = loop {
                let name = format!("{model}_{:04}", *start);
                *start += 1;
                if names.insert(name.to_ascii_lowercase()) {
                    break name;
                }
            };
            renames.push((id, name));
        }
    }
    if let Some(step) = set_fields(project, fields)? {
        step.run(project)?;
    }
    if !renames.is_empty() {
        if let Some(step) = rename(project, renames, true)? {
            step.run(project)?;
        }
    }
    Ok(())
}

#[derive(Default, Serialize, TS)]
pub(super) struct PartReport {
    parts: Vec<u32>,
    files: Vec<String>,
    failed: BTreeMap<String, String>,
}

pub(super) fn transfer(cx: TaskContext, args: PartPlan) -> Result<PartReport> {
    let check = |project: &Project| -> Result<()> {
        if plan(project, args.request.clone())? != args {
            return Err(AppError::conflict("The source map or target has changed"));
        }
        Ok(())
    };
    let project = cx.read(|project| {
        check(project)?;
        Ok(project.parts.get::<ProjectModel>()?.clone())
    })?;
    let mut report = PartReport { failed: args.failed.clone(), ..Default::default() };
    let mut prepared = Vec::new();
    for (i, (model, plan)) in args.models.iter().enumerate() {
        cx.progress(i, args.models.len())?;
        cx.message(&plan.source_path);
        match Prepared::stage(&cx, &project, plan.clone()) {
            Ok(piece) => prepared.push((model.clone(), plan, piece)),
            Err(e) => {
                report.failed.insert(model.clone(), e.message);
            }
        }
    }
    cx.check()?;
    cx.edit(|project| {
        project.take_back()?;
        check(project)?;
        let req = &args.request;
        let settings = project.shared.get::<Settings>();
        let (options, point) = transfer_options(project, &settings, req.view, req.target)?;
        let mut changes = HashMap::new();
        let mut files = Vec::new();
        for (model, piece, file) in prepared {
            changes.insert(sort_key(&model), piece.model.clone());
            report.files.push(piece.target_path.clone());
            files.push(file);
        }
        let source = get(project, req.view, req.source)?;
        let failed = report.failed.keys().map(|name| sort_key(name)).collect::<HashSet<_>>();
        let objects = rows(project, source, Some(&req.objects))?
            .into_iter()
            .filter(|row| !row.piece || !failed.contains(&sort_key(&row.model)))
            .map(|r| r.id)
            .collect::<Vec<_>>();
        if let Some(copies) = duplicate(project, &objects, &options, &mut Random::new())? {
            report.parts = copies.pairs.iter().map(|p| p.1).collect();
            let description = Description::new(format!("Transfer {} parts to {}", report.parts.len(), args.target));
            cx.check()?;
            Prepared::publish_all(project, files, |project| {
                project.group(history(req.view), description, |project| {
                    copies.step.run(project)?;
                    switch(
                        project,
                        req.target,
                        &report.parts,
                        &changes,
                        settings.map_editor.MapEditor_PartTransfer_Rename_Parts,
                    )?;
                    if let Some(point) = point {
                        pull(project, req.target, &report.parts, point)?;
                    }
                    Ok(())
                })?;
                Ok(())
            })?;
        } else if !files.is_empty() {
            return Err(AppError::conflict("No parts could be copied"));
        }
        Ok(report)
    })
}
