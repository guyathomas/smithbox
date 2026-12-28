//! The tab Parts: copies map pieces and objects of another loaded map, with their models and textures
//! (`MapPartTransferTool.cs`).

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use ed_map::actions::{duplicate, rename, set_fields};
use ed_map::entities::Role;
use ed_map::session::{MapSession, MapViews, NewValue, OpenMap};
use ed_material::containers::Containers;
use sb_contract::list::{ListContent, ListRow, ListSource};
use sb_contract::{AppError, Description, DocId, Project, ProjectType, Registry, Result, TaskContext};
use sb_core::filter::{Candidate, Filter};
use sb_edit::Edit;
use sb_fields::Value;
use sb_maps::query_core::Random;
use sb_maps::read::map_alias;
use sb_project::locators::asset_map_id;
use sb_project::locators::models::map_asset_name;
use sb_project::project_model::ProjectModel;
use sb_project::vfs::NewProjectFile;
use sb_settings::{Localization, Settings};
use serde::{Deserialize, Serialize};
use serde_json::Value as Json;
use ts_rs::TS;

use super::apply::{copy_reviewed, has_bank, Review, TextureRequest};
use super::names::{can_port, sort_key, MapTextures};
use super::port::{plan, source_path, Plan};
use super::scan::{binders_of, scan, ScanInput};
use super::textures::{model_name, models_of};
use crate::query::scope::shown_map;

pub(super) fn register(r: &mut Registry) {
    r.query("map/part-transfer/state", state);
    r.query("map/part-transfer/find", find);
    r.query("map/part-transfer/plan", |project, args: Transfer| Ok(Pending::new(project, &args)?.summary));
    r.task("map/part-transfer/scan", |cx, args: Transfer| {
        let input = cx.read(|project| Pending::new(project, &args)?.scan_input(project))?;
        scan(&cx, &input)
    });
    r.task("map/part-transfer/run", |cx, args: RunTransfer| run(&cx, args));
    r.list("map/part-transfer/parts", Arc::new(Parts));
}

/// A part that can be copied.
struct Row {
    object: u32,
    model: String,
    is_piece: bool,
}

fn row(map: &OpenMap, object: u32) -> Option<Row> {
    let is_piece = match Role::of(map.entity(object).ok()?.entry()?)? {
        Role::MapPiece => true,
        Role::Asset | Role::DummyAsset => false,
        _ => return None,
    };
    Some(Row { object, model: model_name(map, object)?, is_piece })
}

fn rows(map: &OpenMap) -> impl Iterator<Item = Row> + '_ {
    map.objects().iter().filter_map(|object| row(map, *object))
}

fn game(project: &Project) -> Result<ProjectType> {
    Ok(project.parts.get::<ProjectModel>()?.descriptor.project_type)
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "MapPartTransferArgs")]
pub struct Transfer {
    /// The view whose map gets the parts.
    pub view: u32,
    /// The map that has them.
    pub source: Option<DocId>,
    pub parts: Vec<u32>,
}

/// Whether the parts of a game bring textures along.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "MapPartTextures")]
pub enum PartTextures {
    /// They can be copied.
    Copy,
    /// All maps share them.
    Shared,
    Unsupported,
}

impl PartTextures {
    pub(super) fn of(game: ProjectType) -> Self {
        match MapTextures::of(game) {
            MapTextures::PerArea | MapTextures::PerMap => Self::Copy,
            MapTextures::Shared => Self::Shared,
            MapTextures::Unsupported => Self::Unsupported,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "MapPartTransferState")]
pub struct State {
    pub target: Option<TransferTarget>,
    /// The map whose folder has the map pieces of both, which then stay as they are.
    pub same_folder: Option<String>,
    /// Whether the map pieces of the game can be copied.
    pub can_port: bool,
    pub textures: PartTextures,
    /// How many the source has.
    pub pieces: usize,
    pub objects: usize,
    /// How many of those that were asked about are there and can be copied.
    pub checked_pieces: usize,
    pub checked_objects: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "MapPartTransferTarget")]
pub struct TransferTarget {
    pub map: DocId,
    pub name: String,
    pub alias: String,
}

fn state(project: &Project, args: Transfer) -> Result<State> {
    let model = project.parts.get::<ProjectModel>()?;
    let session = project.parts.get::<MapSession>()?;
    let game = game(project)?;
    let target = shown_map(project, args.view)?;
    // It can have been closed
    let source = args.source.and_then(|map| session.map(map).ok());
    let folder = |map: &OpenMap| asset_map_id(model, map.name());
    let mut state = State {
        target: target.map(|map| TransferTarget {
            map: map.id(),
            name: map.name().to_owned(),
            alias: map_alias(model, map.name()).to_owned(),
        }),
        same_folder: source
            .zip(target)
            .and_then(|(source, target)| folder(source).filter(|_| is_same(model, source, target))),
        can_port: can_port(game),
        textures: PartTextures::of(game),
        pieces: 0,
        objects: 0,
        checked_pieces: 0,
        checked_objects: 0,
    };
    let checked: HashSet<_> = args.parts.into_iter().collect();
    for row in source.into_iter().flat_map(rows) {
        let is_checked = checked.contains(&row.object) && (state.can_port || !row.is_piece);
        let (count, checked) = match row.is_piece {
            true => (&mut state.pieces, &mut state.checked_pieces),
            false => (&mut state.objects, &mut state.checked_objects),
        };
        *count += 1;
        *checked += usize::from(is_checked);
    }
    Ok(state)
}

fn is_same(model: &ProjectModel, a: &OpenMap, b: &OpenMap) -> bool {
    asset_map_id(model, a.name()) == asset_map_id(model, b.name())
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "FindMapParts")]
pub struct FindParts {
    pub source: DocId,
    pub search: String,
    pub exact: bool,
    /// Only those that are selected in a view.
    pub selected: Option<u32>,
}

/// The parts that can be copied and match a search, to check them all.
fn find(project: &Project, args: FindParts) -> Result<Vec<u32>> {
    let map = project.parts.get::<MapSession>()?.map(args.source)?;
    let can_port = can_port(game(project)?);
    let selected = match args.selected {
        Some(view) => {
            Some(project.parts.get::<MapViews>()?.get(view)?.objects().iter().copied().collect::<HashSet<_>>())
        }
        None => None,
    };
    let filter = Filter::parse(&args.search, args.exact);
    let is_wanted = |row: &Row| {
        (can_port || !row.is_piece)
            && selected.as_ref().is_none_or(|selected| selected.contains(&row.object))
            && matches(&filter, map, row)
    };
    Ok(rows(map).filter(is_wanted).map(|row| row.object).collect())
}

fn matches(filter: &Filter, map: &OpenMap, row: &Row) -> bool {
    filter.matches(&Candidate::new(&map.name_of(row.object)).alias(&row.model))
}

/// `map/part-transfer/parts`: the map pieces and objects of a map: name, model and whether it is a map piece.
struct Parts;

#[derive(Debug, Clone, Deserialize)]
struct PartsArgs {
    source: Option<DocId>,
    search: String,
    exact: bool,
}

impl ListSource for Parts {
    fn build(&self, project: &Project, args: &Json) -> Result<ListContent> {
        let args = parsed(args)?;
        let map = args.source.and_then(|map| project.parts.get::<MapSession>().ok()?.map(map).ok());
        let Some(map) = map else { return Ok(ListContent::default()) };
        let filter = Filter::parse(&args.search, args.exact);
        let shown = rows(map).filter(|row| matches(&filter, map, row)).map(|row| row.object).collect();
        Ok(ListContent { rows: shown, docs: vec![map.id()] })
    }

    fn rows(&self, project: &Project, _: &Json, ids: &[u32]) -> Result<Vec<ListRow>> {
        let session = project.parts.get::<MapSession>().ok();
        let row = |id: &u32| {
            let map = session?.map_of(*id).ok()?;
            let row = row(map, *id)?;
            let kind = if row.is_piece { "piece" } else { "object" };
            Some(ListRow::new(*id, vec![map.name_of(*id).into_owned(), row.model, kind.to_owned()]))
        };
        Ok(ids.iter().map(|id| row(id).unwrap_or_else(|| ListRow::gone(*id))).collect())
    }

    fn text(&self, project: &Project, _: &Json, id: u32) -> Result<String> {
        Ok(project.parts.get::<MapSession>()?.map_of(id)?.name_of(id).into_owned())
    }
}

fn parsed(args: &Json) -> Result<PartsArgs> {
    serde_json::from_value(args.clone()).map_err(|error| AppError::invalid(error.to_string()))
}

/// What a transfer will do, to confirm it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "MapPartTransferPlan")]
pub struct TransferPlan {
    pub source: String,
    pub target: String,
    pub source_doc: DocId,
    pub target_doc: DocId,
    pub source_version: u32,
    pub target_version: u32,
    pub parts: Vec<u32>,
    /// How many parts are copied.
    pub count: usize,
    /// Both maps read their map pieces from one folder, so none gets a new model.
    pub is_same_folder: bool,
    pub ports: Vec<PiecePort>,
    pub problems: Vec<String>,
    /// How many map pieces stay behind, as their models can't be copied.
    pub skipped: usize,
}

/// A model that is copied for the target map.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(rename = "MapPiecePort")]
pub struct PiecePort {
    pub source: String,
    pub target: String,
    /// How many of the parts have it.
    pub parts: usize,
}

struct Pending {
    source: DocId,
    target: DocId,
    source_folder: String,
    rows: Vec<Row>,
    /// With the name of the model in the source map.
    plans: Vec<(String, Plan)>,
    summary: TransferPlan,
}

impl Pending {
    fn new(project: &Project, args: &Transfer) -> Result<Self> {
        let words = project.shared.get::<Localization>();
        let model = project.parts.get::<ProjectModel>()?;
        let refused = |key: &str| AppError::refused(words.get(key));
        let target = shown_map(project, args.view)?.ok_or_else(|| refused("MAP_PartTransfer_No_Map"))?;
        let source = args.source.ok_or_else(|| refused("MAP_PartTransfer_No_Source"))?;
        let source = project.parts.get::<MapSession>()?.map(source)?;
        if source.id() == target.id() {
            return Err(refused("MAP_PartTransfer_Same_Map"));
        }
        let game = game(project)?;
        let wanted: HashSet<_> = args.parts.iter().copied().collect();
        let is_wanted = |row: &Row| wanted.contains(&row.object) && (can_port(game) || !row.is_piece);
        let rows: Vec<_> = rows(source).filter(is_wanted).collect();
        let source_folder = asset_map_id(model, source.name()).unwrap_or_default();
        let is_same_folder = is_same(model, source, target);

        let (mut plans, mut ports, mut problems) = (Vec::new(), Vec::new(), Vec::new());
        let mut skipped = 0;
        if !is_same_folder {
            let mut models: Vec<(&str, usize)> = Vec::new();
            let mut known = HashMap::new();
            for row in rows.iter().filter(|row| row.is_piece) {
                let index = *known.entry(sort_key(&row.model)).or_insert_with(|| {
                    models.push((&row.model, 0));
                    models.len() - 1
                });
                models[index].1 += 1;
            }
            let mut reserved = HashSet::new();
            for (name, parts) in models {
                let stem = map_asset_name(model, &source_folder, name).unwrap_or_else(|| name.to_owned());
                match plan(model, &words, (&source_folder, &stem), target.name(), &mut reserved) {
                    Ok(plan) => {
                        ports.push(PiecePort { source: stem, target: plan.stem(model), parts });
                        plans.push((name.to_owned(), plan));
                    }
                    Err(problem) => {
                        problems.push(words.format("MAP_PartTransfer_Problem_Model", &[&name, &problem]));
                        skipped += parts;
                    }
                }
            }
        }
        let version = |doc| project.documents().version(doc).ok_or_else(|| AppError::conflict("The map was closed"));
        let summary = TransferPlan {
            source: source.name().to_owned(),
            target: target.name().to_owned(),
            source_doc: source.id(),
            target_doc: target.id(),
            source_version: version(source.id())?,
            target_version: version(target.id())?,
            parts: args.parts.clone(),
            count: rows.len() - skipped,
            is_same_folder,
            ports,
            problems,
            skipped,
        };
        Ok(Self { source: source.id(), target: target.id(), source_folder, rows, plans, summary })
    }

    fn scan_input(&self, project: &Project) -> Result<ScanInput> {
        let model = project.parts.get::<ProjectModel>()?;
        let parts = self.rows.iter().map(|row| (row.is_piece, row.model.as_str()));
        let models = models_of(model, parts, |name| {
            let stem = map_asset_name(model, &self.source_folder, name).unwrap_or_default();
            (source_path(model, &self.source_folder, &stem), stem)
        });
        ScanInput::new(project, &self.summary.target, models)
    }
}

#[derive(Debug, Clone, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "RunMapPartTransfer")]
pub struct RunTransfer {
    #[serde(flatten)]
    #[ts(flatten)]
    pub transfer: Transfer,
    pub plan: TransferPlan,
    pub textures: TexturesToCopy,
    #[serde(default)]
    #[ts(optional)]
    pub(super) review: Option<Review>,
}

/// What of the textures comes along.
#[derive(Debug, Clone, Deserialize, TS)]
#[serde(tag = "kind", rename_all_fields = "camelCase")]
#[ts(rename = "MapTexturesToCopy")]
pub enum TexturesToCopy {
    None,
    /// Those that a scan finds first.
    Missing,
    /// Those that a scan has found, and how many textures no map has.
    Found {
        textures: Vec<TextureRequest>,
        not_found: usize,
    },
}

/// What was done, for the page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "MapPartTransferReport")]
pub struct TransferReport {
    pub text: String,
    pub problems: Vec<String>,
}

impl RunTransfer {
    fn reviewed(&self, project: &Project) -> Result<Pending> {
        let pending = Pending::new(project, &self.transfer)?;
        if pending.summary != self.plan {
            return Err(AppError::conflict("The maps, parts or model names changed since the transfer preview"));
        }
        if pending.summary.count == 0 {
            return Err(AppError::refused("No parts could be copied"));
        }
        if !matches!(self.textures, TexturesToCopy::None) {
            Review::check(project, &pending.summary.target, self.review.as_ref())?;
        }
        Ok(pending)
    }
}

fn run(cx: &TaskContext, args: RunTransfer) -> Result<TransferReport> {
    let words = cx.shared().get::<Localization>();
    let (pending, pieces, mut problems, input, files, containers) = cx.read(|project| {
        let mut pending = args.reviewed(project)?;
        let model = project.parts.get::<ProjectModel>()?;
        let mut problems = std::mem::take(&mut pending.summary.problems);
        let mut pieces = Vec::new();
        for (name, plan) in std::mem::take(&mut pending.plans) {
            match plan.prepare(model, &words) {
                Ok(piece) => pieces.push((name, piece)),
                Err(problem) => problems.push(words.format("MAP_PartTransfer_Problem_Model", &[&name, &problem])),
            }
        }
        let input =
            matches!(args.textures, TexturesToCopy::Missing).then(|| pending.scan_input(project)).transpose()?;
        let containers = Containers::new(model.descriptor.project_type, &project.shared.get::<Settings>())?;
        Ok((pending, pieces, problems, input, model.files.clone(), containers))
    })?;
    let stage = cx.part(0.0, 0.3);
    let total = pieces.len();
    let mut staged = Vec::new();
    let mut entries = Vec::new();
    let mut models = HashMap::new();
    for (index, (name, file)) in pieces.into_iter().enumerate() {
        stage.progress(index, total)?;
        match file.stage(&stage, &files, &containers) {
            Err(error) if error.code == sb_contract::ErrorCode::Cancelled => return Err(error),
            Err(error) => problems.push(words.format("MAP_PartTransfer_Problem_Model", &[&name, &error.message])),
            Ok((file_on_disk, entry)) => {
                staged.push(file_on_disk);
                entries.push(entry);
                models.insert(sort_key(&name), file.model_name);
            }
        }
    }

    // A map piece whose model wasn't copied would show whatever the target map has under that name
    let is_same_folder = pending.summary.is_same_folder;
    let is_ready = |row: &&Row| !row.is_piece || is_same_folder || models.contains_key(&sort_key(&row.model));
    let parts: Vec<_> = pending.rows.iter().filter(is_ready).map(|row| row.object).collect();
    let copied = if parts.is_empty() {
        // As in FinishParts, a valid transfer can still copy the requested
        // textures after every port failed. It must still be the same transfer.
        cx.read(|project| args.reviewed(project).map(|_| ()))?;
        cx.check()?;
        0
    } else {
        cx.edit(|project| {
            project.take_back()?;
            let checked = args.reviewed(project)?;
            cx.check()?;
            let mut count = 0;
            NewProjectFile::commit_group(staged, || {
                count = copy_parts(project, args.transfer.view, &checked, &parts, &models)?;
                if count == 0 {
                    return Err(AppError::conflict("No parts could be copied"));
                }
                Ok(())
            })?;
            for entry in entries {
                crate::transfer::register_piece(project, entry)?;
            }
            Ok(count)
        })?
    };
    let target = &pending.summary.target;
    let mut text = words.format("MAP_PartTransfer_Done", &[&copied, target, &models.len()]);
    let mut add = |line: String| text = format!("{text}\n{line}");
    if !problems.is_empty() {
        add(words.format("MAP_PartTransfer_Done_Problems", &[&problems.len()]));
    }

    // The part transfer has finished. Report any texture errors separately.
    match copy_textures(
        &cx.part(0.3, 1.0),
        &words,
        TextureTexts::PARTS,
        target,
        args.textures,
        input,
        args.review.as_ref(),
    ) {
        Ok(None) => {}
        Ok(Some((lines, errors))) => {
            add(lines);
            problems.extend(errors);
        }
        Err(error) if error.code == sb_contract::ErrorCode::Cancelled => {
            add(words.get("MAP_PartTransfer_Cancelled").to_owned());
        }
        Err(error) => problems.push(words.format("MAP_PartTransfer_Failed", &[&error.message])),
    }
    problems.iter().for_each(|problem| tracing::warn!("{problem}"));
    tracing::info!("{text}");
    Ok(TransferReport { text, problems })
}

/// Copies the parts, gives the map pieces their new models and names. All of it is one step. Gives the number of copies.
fn copy_parts(
    project: &mut Project,
    view: u32,
    pending: &Pending,
    parts: &[u32],
    models: &HashMap<String, String>,
) -> Result<usize> {
    let settings = project.shared.get::<Settings>();
    let source = project.parts.get::<MapSession>()?.map(pending.source)?;
    let (options, point) = crate::transfer::transfer_options(project, &settings, view, pending.target)?;
    let Some(copies) = duplicate(project, parts, &options, &mut Random::new())? else { return Ok(0) };
    let count = copies.pairs.len();
    let new_model = |(original, copy): &(u32, u32)| {
        let row = row(source, *original).filter(|row| row.is_piece)?;
        Some((*copy, models.get(&sort_key(&row.model))?.clone()))
    };
    let changed: Vec<_> = copies.pairs.iter().filter_map(new_model).collect();
    let title = project.shared.get::<Localization>().get("MAP_PartTransfer_Confirm_Title").to_owned();
    let description = Description::new(format!("{title}: {}", pending.summary.target));
    project.group(copies.step.history(), description, |project| {
        copies.step.run(project)?;
        let value = |(object, model): &(u32, String)| {
            Ok(NewValue { object: *object, path: "ModelName".parse()?, value: Value::String(model.clone()) })
        };
        let values = changed.iter().map(value).collect::<Result<Vec<_>>>()?;
        if let Some(step) = set_fields(project, values)? {
            step.run(project)?;
        }
        if settings.map_editor.MapEditor_PartTransfer_Rename_Parts && !changed.is_empty() {
            let target = project.parts.get::<MapSession>()?.map(pending.target)?;
            let names = names_after_models(target, &changed);
            if let Some(step) = rename(project, names, true)? {
                step.run(project)?;
            }
        }
        if let Some(point) = point {
            let ids: Vec<_> = copies.pairs.iter().map(|&(_, copy)| copy).collect();
            crate::transfer::pull(project, pending.target, &ids, point)?;
        }
        Ok(())
    })?;
    Ok(count)
}

/// `m000500_0000`, with the first number that nothing in the map has.
fn names_after_models(map: &OpenMap, objects: &[(u32, String)]) -> Vec<(u32, String)> {
    let mut taken: HashSet<_> = map.objects().iter().map(|object| sort_key(&map.name_of(*object))).collect();
    let mut name = |model: &str| {
        let free = (0_u32..).map(|number| format!("{model}_{number:04}")).find(|name| taken.insert(sort_key(name)));
        free.unwrap_or_default()
    };
    objects.iter().map(|(object, model)| (*object, name(model))).collect()
}

/// The keys of the texts about textures, which both tools have.
#[derive(Clone, Copy)]
pub(super) struct TextureTexts {
    no_bank: &'static str,
    no_targets: &'static str,
    none_missing: &'static str,
    added: &'static str,
    errors: &'static str,
}

impl TextureTexts {
    pub const PARTS: Self = Self {
        no_bank: "MAP_PartTransfer_No_Texture_Bank",
        no_targets: "MAP_PartTransfer_No_Target_Binders",
        none_missing: "MAP_PartTransfer_Textures_None_Missing",
        added: "MAP_PartTransfer_Textures_Added",
        errors: "MAP_PartTransfer_Textures_Errors",
    };
    pub const PIECE: Self = Self {
        no_bank: "MAP_MapPiecePort_No_Texture_Bank",
        no_targets: "MAP_MapPiecePort_No_Target_Binders",
        none_missing: "MAP_MapPiecePort_Textures_None_Missing",
        added: "MAP_MapPiecePort_Textures_Added",
        errors: "MAP_MapPiecePort_Textures_Errors",
    };
}

/// Gives what to tell, and what went wrong with single textures. Nothing for a game or user that copies none.
pub(super) fn copy_textures(
    cx: &TaskContext,
    words: &Localization,
    texts: TextureTexts,
    map: &str,
    textures: TexturesToCopy,
    input: Option<ScanInput>,
    review: Option<&Review>,
) -> Result<Option<(String, Vec<String>)>> {
    let only = |text: String| Ok(Some((text, Vec::new())));
    let (kind, targets) = cx.read(|project| {
        let model = project.parts.get::<ProjectModel>()?;
        Ok((MapTextures::of(model.descriptor.project_type), binders_of(model, map)))
    })?;
    if matches!(textures, TexturesToCopy::None) || !kind.has_binders() {
        return Ok(None);
    }
    if !has_bank(cx)? {
        return only(words.get(texts.no_bank).to_owned());
    }
    if targets.is_empty() {
        let key = kind.key_of_map(map).unwrap_or_default();
        return only(words.format(texts.no_targets, &[&key]));
    }
    let (requests, not_found) = match (textures, input) {
        (TexturesToCopy::Found { textures, not_found }, _) => (textures, not_found),
        (_, Some(input)) => {
            let found = scan(&cx.part(0.0, 0.5), &input)?;
            let request = |mut texture: super::MissingTexture| TextureRequest {
                source: texture.sources.swap_remove(0),
                name: texture.name,
            };
            (found.missing.into_iter().map(request).collect(), found.not_found.len())
        }
        _ => return Ok(None),
    };
    if requests.is_empty() {
        return only(words.format(texts.none_missing, &[&not_found]));
    }
    let copied = copy_reviewed(&cx.part(0.5, 1.0), &targets, &requests, review)?;
    let counts: [&dyn sb_settings::localization::Argument; 4] =
        [&copied.added, &copied.low_detail, &copied.saved, &not_found];
    let mut text = words.format(texts.added, &counts);
    if !copied.errors.is_empty() {
        text = format!("{text}\n{}", words.format(texts.errors, &[&copied.errors.len()]));
    }
    Ok(Some((text, copied.errors)))
}
