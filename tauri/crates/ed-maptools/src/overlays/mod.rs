//! Opaque debug additions to a map viewport. Selection changes do not
//! discard pinned enemy radii. Nothing here modifies an MSB or a param.
mod detection;
mod patrol;
mod ruler;
mod tiles;

use detection::{Radii, Sense};
use ed_map::{
    entities::{find_field, Places, Role},
    page,
    scene::{self, Overlay},
    session::{MapSession, MapViews, OpenMap},
};
use sb_contract::{
    event::{ViewChange, ViewChanged},
    AppError, Bytes, Event, Part, Project, ProjectType, Registry, Result,
};
use sb_fields::Value;
use sb_io::{Matrix4x4, Vector3};
use sb_project::project_model::ProjectModel;
use sb_settings::{Assets, Settings};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use ts_rs::TS;

pub fn register(r: &mut Registry) {
    ruler::register(r);
    r.query("map/overlays/page", overview);
    r.query("map/overlays/quick", quick);
    r.query("map/overlays/compass", |_, _: ()| compass());
    r.edit("map/overlays/action", action);
    r.edit("map/overlays/draw", draw);
}

#[derive(Default)]
struct Views(HashMap<u32, Active>);
impl Part for Views {}

#[derive(Clone, Default)]
struct Active {
    instance: u32,
    patrol: bool,
    radii: BTreeMap<(u32, Sense), f32>,
    drawn: bool,
}
impl Active {
    fn get(p: &Project, view: u32) -> Result<Self> {
        let instance = p.parts.get::<MapViews>()?.get(view)?.instance();
        Ok(p.parts
            .get::<Views>()
            .ok()
            .and_then(|v| v.0.get(&view))
            .filter(|a| a.instance == instance)
            .cloned()
            .unwrap_or(Self { instance, ..Default::default() }))
    }
}

fn game(p: &Project) -> Result<ProjectType> {
    Ok(p.parts.get::<ProjectModel>()?.descriptor.project_type)
}

fn field(map: &OpenMap, id: u32, name: &str) -> Option<Value> {
    let object = map.fields(id)?;
    if let Ok(value) = sb_fields::get(object, name) {
        return Some(value);
    }
    find_field(object, name)?.get(object).ok()
}

#[derive(Serialize, TS)]
struct Page {
    ruler: Option<ruler::DistanceLabel>,
    patrol: Option<bool>,
    radii: Option<Radii>,
    spheres: usize,
    tiles: bool,
}

fn overview(p: &Project, view: u32) -> Result<Page> {
    let current = Active::get(p, view)?;
    let game = game(p)?;
    Ok(Page {
        ruler: ruler::label(p, view),
        patrol: patrol::supports(game).then_some(current.patrol),
        radii: detection::supports(game).then(|| detection::info(p, view, &current)).transpose()?,
        spheres: current.radii.len(),
        tiles: tiles::supports(game),
    })
}

#[derive(Deserialize, TS)]
struct Request {
    view: u32,
    action: Action,
}

#[derive(Deserialize, TS)]
enum Action {
    Patrol(Option<bool>),
    Toggle(Sense),
    Clear,
}

fn action(p: &mut Project, args: Request) -> Result<()> {
    let view = args.view;
    let game = game(p)?;
    let mut state = Active::get(p, view)?;
    match args.action {
        Action::Patrol(on) if patrol::supports(game) => state.patrol = on.unwrap_or(!state.patrol),
        Action::Toggle(sense) if detection::supports(game) => detection::toggle(p, view, &mut state, sense)?,
        Action::Clear => state.radii.clear(),
        _ => return Err(AppError::unsupported("This game does not support this overlay")),
    }
    p.parts.get_or_default::<Views>().0.insert(view, state);
    p.emit(Event::ViewChanged(ViewChanged { project: p.id, editor: "map".into(), view, change: ViewChange::Filter }));
    Ok(())
}

fn draw(p: &mut Project, view: u32) -> Result<()> {
    const OWNER: &str = "maptools/guides";
    ruler::sync(p, view)?;
    let mut state = Active::get(p, view)?;
    let cfg = p.shared.get::<Settings>();
    let game = game(p)?;
    let tiles = cfg.map_editor.MapEditor_Display_Tile_Outlines && tiles::supports(game);
    if !tiles && !state.drawn && !state.patrol && state.radii.is_empty() {
        return Ok(());
    }
    if scene::stage(p, view).is_err() {
        return Ok(());
    }
    let mut out = Overlay::default();
    let maps = p.parts.get::<MapSession>()?;
    state.radii.retain(|&(id, _), _| maps.map_of(id).is_ok_and(|map| map.view() == view));
    if !state.radii.is_empty() {
        detection::draw(p, &state, &mut out)?;
    }
    if state.patrol && cfg.map_editor.MapEditor_BasicFilter_Region {
        for map in maps.maps().iter().filter(|m| m.view() == view) {
            patrol::draw(p, map, game, &mut out)?;
        }
    }
    if tiles {
        tiles::draw(p, view, &mut out)?;
    }
    state.drawn = tiles || state.patrol || !state.radii.is_empty();
    scene::set_overlay(p, view, OWNER, out)?;
    p.parts.get_or_default::<Views>().0.insert(view, state);
    Ok(())
}

fn compass() -> Result<Bytes> {
    let dds = std::fs::read(Assets::path("MSB/compass.dds"))?;
    let png = sb_texture::export(&dds, sb_texture::ExportFormat::Png).map_err(|e| AppError::invalid(e.to_string()))?;
    Ok(Bytes(png))
}

fn quick(p: &Project, view: u32) -> Result<Vec<(String, String)>> {
    let cfg = p.shared.get::<Settings>();
    let settings = &cfg.map_editor;
    if !settings.QuickView_DisplayTooltip {
        return Ok(Vec::new());
    }
    let Some(&id) = p.parts.get::<MapViews>()?.get(view)?.objects().first() else {
        return Ok(Vec::new());
    };
    let map = p.parts.get::<MapSession>()?.map_of(id)?;
    Ok(settings
        .QuickView_TargetProperties
        .iter()
        .filter(|key| !key.is_empty())
        .filter_map(|key| {
            let value = field(map, id, key)?;
            (!matches!(value, Value::Null)).then(|| (key.clone(), value.to_string()))
        })
        .collect())
}

#[test]
fn bindings() {
    sb_contract::assert_bindings("ed-maptools/overlays", register);
}

#[test]
fn bundled_compass_has_the_reference_aspect() {
    let png = compass().unwrap();
    assert_eq!(&png.0[..8], b"\x89PNG\r\n\x1a\n");
    let (w, h) = sb_texture::image_file_size(&png.0, ".png").unwrap();
    assert_eq!((w, h), (320, 320));
}
