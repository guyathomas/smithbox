//! Moving a cut: its placements one by one (`CutscenePropertiesView.DisplayPlacementEditor`), or the whole of it so that the
//! player stands somewhere (`CutscenePlacementTool.cs`).

use std::sync::Arc;

use sb_contract::{Action, AppError, Changes, DocId, Project, PropertyEdit, PropertyProvider, PropertyRow};
use sb_contract::{Registry, Result, Target, TaskContext};
use sb_edit::Edit;
use sb_fields::Value;
use sb_io::Vector3;
use sb_maps::read::{entries, find_map, open_map, MapFile, MapReader};
use sb_msb::MsbEntry;
use sb_project::project_model::ProjectModel;
use sb_settings::{Localization, Settings};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::camera::{edited_vector, vector_row};
use super::overview::parts;
use super::scene::{is_human, Scene};
use super::views::{changes, CutsceneViews, OfView};
use super::{no_cut, words};
use crate::core::bank::{self, CutsceneBank};
use crate::core::cast::part_names;
use crate::core::events::add_offsets;
use crate::core::placement::{self, placements, player, root_of, root_world, shift, Placement, Stand};
use crate::core::resource_types::MODEL;
use crate::core::{Content, Cut};

/// Where a placement begins. The object is the resource of its animation.
pub(super) const PLACEMENT: &str = "cutscene/placement";

pub(super) fn register(r: &mut Registry) {
    r.provider(PLACEMENT, Arc::new(PlacementProvider));
    r.query("cutscene/placement", tool);
    r.edit("cutscene/placement/move", move_cut);
    r.edit("cutscene/placement/add-offsets", |project, args: OfView| {
        let name = "CUTSCENE_Offset_Add";
        let edited =
            super::views::edit_cut(project, args.view, name, |content, new_id, cut| add_offsets(content, cut, new_id))?;
        if edited.is_some() {
            CutsceneViews::select_event(project, args.view, None)?;
        }
        Ok(changes(edited))
    });
    r.task("cutscene/map/objects", |cx, args: OfMap| map_objects(&cx, &args.map));
}

struct PlacementProvider;

const POSITION: &str = "Position";
const ROTATION: &str = "Rotation";
const MOVE_STEP: f64 = 0.01;
const TURN_STEP: f64 = 0.25;

fn find(project: &Project, target: &Target) -> Result<(DocId, Placement)> {
    let gone = || AppError::not_found("The placement isn't there any more");
    let [animation] = target.objects[..] else { return Err(gone()) };
    let of_cut = |content: &Content, cut: &Cut| {
        placements(content, cut).into_iter().find(|placement| placement.animation == animation && placement.can_move())
    };
    let bank = project.parts.get::<CutsceneBank>()?;
    let found = bank.cutscenes().find_map(|cutscene| {
        let content = cutscene.content()?;
        content.resource(animation)?;
        Some((cutscene.doc, content.cuts.iter().find_map(|cut| of_cut(content, cut))?))
    });
    found.ok_or_else(gone)
}

fn degrees(angles: Vector3) -> Vector3 {
    angles * (180.0 / std::f32::consts::PI)
}

impl PropertyProvider for PlacementProvider {
    fn rows(&self, project: &Project, target: &Target, _open: &[String]) -> Result<Vec<PropertyRow>> {
        let (_, placement) = find(project, target)?;
        let first = &placement.keys[0];
        let help = words(project, "CUTSCENE_Properties_Placement_Fields_TT", &[]);
        let row = |path: &str, label: &str, step, value| {
            let label = words(project, label, &[]);
            PropertyRow { help: help.clone(), ..vector_row(path.to_owned(), label, ["X", "Y", "Z"], step, value) }
        };
        let turn = degrees(first.rotation);
        Ok(vec![
            row(POSITION, "CUTSCENE_Place_Position", MOVE_STEP, first.translation),
            row(ROTATION, "CUTSCENE_Gizmo_Rotate", TURN_STEP, turn),
        ])
    }

    /// All keys move by as much as the first.
    fn action(&self, project: &Project, target: &Target, edit: &PropertyEdit) -> Result<Option<Box<dyn Action>>> {
        let (doc, placement) = find(project, target)?;
        let first = &placement.keys[0];
        let texts = project.shared.get::<Localization>();
        let (mut by, mut turn) = (Vector3::ZERO, Vector3::ZERO);
        match edit.path() {
            POSITION => by = edited_vector(first.translation, MOVE_STEP, edit, &texts)? - first.translation,
            ROTATION => {
                let shown = degrees(first.rotation);
                turn = (edited_vector(shown, TURN_STEP, edit, &texts)? - shown) * (std::f32::consts::PI / 180.0);
            }
            _ => return Err(AppError::unsupported("This can't be changed")),
        }
        let Some(offset) = placement.offset else { return Ok(None) };
        bank::prepare(project, doc, words(project, "CUTSCENE_Properties_Move", &[]), |content| {
            shift(content, offset, by, turn)
        })
    }

    fn docs(&self, project: &Project, target: &Target) -> Result<Vec<DocId>> {
        Ok(vec![find(project, target)?.0])
    }
}

/// Whether a cut can be moved, and where its player is.
#[derive(Debug, Clone, Default, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct CutPlacement {
    pub cut: Option<u32>,
    pub player: Option<PlayerStand>,
    /// Whether a part of it has an `offset.sib`, which can be moved.
    pub can_move: bool,
    /// Whether a part of it has none, and stays where it is.
    pub has_fixed: bool,
    /// The animation whose placement the player is in, or else the first that can be moved.
    pub placement: Option<u32>,
    pub docs: Vec<DocId>,
    pub version: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
pub struct PlayerStand {
    pub name: String,
    pub position: (f32, f32, f32),
    /// In degrees.
    pub facing: f32,
    /// The first frame of the player, which this is for.
    pub frame: i32,
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[ts(rename = "MoveCutTo")]
pub struct MoveCut {
    pub view: u32,
    pub cut: u32,
    /// Where the player will be when the cut begins.
    pub position: (f32, f32, f32),
    pub facing: f32,
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "OfCutsceneMap")]
pub struct OfMap {
    pub map: String,
}

/// Where the player stands at its first frame. `None` without a player.
pub(super) fn player_stand(scene: &Scene) -> Option<(String, Stand, i32)> {
    let (resource, frame) = player(scene.content, scene.cut)?;
    let at = root_of(&scene.placements, resource.parent.id(), frame as f32);
    let actor = scene.actors.iter().find(|actor| actor.resource.id == resource.id);
    let track = actor.and_then(|actor| actor.track);
    let root = track.map(|track| root_world(&track.skeleton, track.clip.as_ref(), frame as f32));
    let world = root.map_or(at, |root| root * at);
    Some((resource.data.name.clone(), placement::stand(&world), frame))
}

fn tool(project: &Project, args: OfView) -> Result<CutPlacement> {
    let empty = CutPlacement { version: project.version(), ..CutPlacement::default() };
    let Some((shown, scene)) = Scene::of_view(project, args.view)? else { return Ok(empty) };
    let own = player(scene.content, scene.cut).and_then(|(player, _)| player.parent.id());
    let mut movable = scene.placements.iter().filter(|placement| placement.can_move());
    let is_own = |placement: &&Placement| Some(placement.animation) == own;
    let placement = movable.clone().find(is_own).or_else(|| movable.next()).map(|placement| placement.animation);
    Ok(CutPlacement {
        cut: Some(scene.cut.id),
        player: player_stand(&scene).map(|(name, stand, frame)| PlayerStand {
            name,
            position: parts(stand.position),
            facing: stand.facing,
            frame,
        }),
        can_move: placement.is_some(),
        has_fixed: scene.placements.iter().any(|placement| !placement.can_move()),
        placement,
        docs: vec![shown.cutscene.doc],
        ..empty
    })
}

fn move_cut(project: &mut Project, args: MoveCut) -> Result<Option<Changes>> {
    project.take_back()?;
    let (doc, from) = {
        let (shown, scene) = Scene::of_view(project, args.view)?.ok_or_else(no_cut)?;
        if scene.cut.id != args.cut {
            return Err(no_cut());
        }
        let refuse = |key: &str| AppError::refused(words(project, key, &[]));
        let (_, from, _) = player_stand(&scene).ok_or_else(|| refuse("CUTSCENE_Place_No_Player"))?;
        if !scene.placements.iter().any(Placement::can_move) {
            return Err(refuse("CUTSCENE_Place_Not_Movable"));
        }
        (shown.cutscene.doc, from)
    };
    let (x, y, z) = args.position;
    let to = Stand { position: Vector3::new(x, y, z), facing: args.facing };
    let edited = bank::edit(project, args.view, doc, "CUTSCENE_Place_Apply", |content, _| {
        placement::move_cut(content, args.cut, from, to)
    });
    edited.map(changes)
}

/// The parts and regions of a map, to put something where one of them is.
#[derive(Debug, Clone, Default, PartialEq, Serialize, TS)]
pub struct MapObjects {
    pub places: Vec<MapPlace>,
    pub enemies: Vec<MapEnemy>,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(rename = "CutsceneMapPlace")]
pub struct MapPlace {
    pub name: String,
    /// Its class: `Enemy`, `Player`...
    pub kind: String,
    pub position: (f32, f32, f32),
    /// In degrees.
    pub facing: f32,
}

/// A character that can be an actor.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "CutsceneMapEnemy")]
pub struct MapEnemy {
    /// Its index in `places`.
    pub place: usize,
    /// In lower case.
    pub model: String,
    pub is_human: bool,
    /// What it wears, or -1.
    pub chara_init: i32,
    pub npc_param: i32,
}

fn vector(entry: &dyn MsbEntry, name: &str) -> Vector3 {
    let field = entry.object_type().fields.iter().position(|field| field.name == name);
    match field.and_then(|field| entry.get_at(field)) {
        Some(Value::Vector3(vector)) => vector,
        _ => Vector3::ZERO,
    }
}

fn objects(file: &MapFile) -> MapObjects {
    let mut objects = MapObjects::default();
    let regions = entries(file.regions()).map(|entry| (entry, false));
    for (entry, is_part) in regions.chain(entries(file.parts()).map(|entry| (entry, true))) {
        let kind = entry.kind().name;
        if is_part && matches!(kind, "Enemy" | "DummyEnemy") {
            let model = match sb_fields::get(entry, "ModelName") {
                Ok(Value::String(model)) => model.to_ascii_lowercase(),
                _ => String::new(),
            };
            objects.enemies.push(MapEnemy {
                place: objects.places.len(),
                is_human: is_human(&model),
                model,
                chara_init: crate::core::cast::number(entry, ["CharaInitID", "CharaInitParamId"]),
                npc_param: crate::core::cast::number(entry, ["NPCParamID", "NpcParamId"]),
            });
        }
        objects.places.push(MapPlace {
            name: entry.name().to_owned(),
            kind: kind.to_owned(),
            position: parts(vector(entry, "Position")),
            facing: vector(entry, "Rotation").y,
        });
    }
    objects
}

/// With the unsaved edits of the Map Editor, if it has the map open.
fn map_objects(cx: &TaskContext, map: &str) -> Result<MapObjects> {
    let (reader, map, open) = cx.read(|project| {
        let model = project.parts.get::<ProjectModel>()?;
        let reader = MapReader::new(model, &project.shared.get::<Settings>(), &bank::text_of(project));
        let missing = || AppError::not_found(words(project, "CUTSCENE_Map_Not_Found", &[&map]));
        Ok((reader, find_map(model, map).ok_or_else(missing)?, open_map(project, map)))
    })?;
    Ok(objects(&reader.read_open_or_saved(&map, open.as_deref())?))
}

/// The parts of maps that an actor of the cutscene stands for already, in lower case.
pub(super) fn used_parts(content: &Content) -> Vec<String> {
    let models = content.resources.iter().filter(|resource| resource.kind() == MODEL);
    models.flat_map(|model| part_names(&model.data.name)).map(|name| name.to_ascii_lowercase()).collect()
}
