use std::collections::HashMap;
use std::sync::Arc;

use sb_contract::list::SelectMode;
use sb_contract::services::OpenMaps;
use sb_contract::{DocId, Project, Registry, Result};
use sb_edit::Edit;
use sb_maps::read::maps;
use sb_project::project_model::ProjectModel;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::lights::LightBank;
use super::loading::{self, load_map, load_maps, LoadOptions, MapLoads};
use super::saving::{save_maps, SaveError};
use super::selection::select;
use super::services::Snapshots;
use super::unloading::{close_view, unload_all, unload_maps, UnsavedAnswer};
use super::{editor::MapEditor, MapBank, MapSession, MapViews, OpenMap};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
pub enum MapState {
    Closed,
    /// It is loaded after those that are loading now.
    Queued,
    Loading,
    /// In the view that asked.
    Open,
    OpenElsewhere,
}

/// A map in the map list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct MapItem {
    /// `m10_00_00_00`
    pub name: String,
    /// What the user knows it as. Can be empty.
    pub alias: String,
    pub state: MapState,
    /// The view that has it open, or that loads it.
    pub view: Option<u32>,
    /// Null when it isn't open.
    pub open: Option<OpenMapInfo>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct OpenMapInfo {
    pub doc: DocId,
    /// The object that everything else in the map is under.
    pub root: u32,
    /// The documents of its unsaved files. That of the map itself stands for its MSB.
    pub unsaved: Vec<DocId>,
    pub save_error: Option<SaveError>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ViewInfo {
    pub view: u32,
    /// The one that links use.
    pub is_active: bool,
    /// The map that is picked in the list. It needn't be open.
    pub map: Option<String>,
    /// In the order they were selected.
    pub objects: Vec<u32>,
}

#[derive(Debug, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
struct InView {
    view: u32,
}

#[derive(Debug, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
struct LoadArgs {
    view: u32,
    map: String,
    #[serde(flatten)]
    options: LoadOptions,
}

#[derive(Debug, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
struct LoadAllArgs {
    view: u32,
    maps: Vec<String>,
    /// Loaded first and picked at the end. Else the first of them is.
    preferred: Option<String>,
}

#[derive(Debug, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
struct MapsArgs {
    maps: Vec<String>,
}

#[derive(Debug, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
struct UnloadArgs {
    maps: Vec<String>,
    /// Null at first. The command then asks if something is unsaved.
    answer: Option<UnsavedAnswer>,
}

#[derive(Debug, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
struct CloseArgs {
    view: u32,
    /// Null at first. The command then asks if something is unsaved.
    answer: Option<UnsavedAnswer>,
}

#[derive(Debug, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
struct PickArgs {
    view: u32,
    map: Option<String>,
}

#[derive(Debug, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
struct SelectArgs {
    view: u32,
    objects: Vec<u32>,
    mode: SelectMode,
}

pub(super) fn register(r: &mut Registry) {
    r.editor(Arc::new(MapEditor));
    r.service::<dyn OpenMaps>(Arc::new(Snapshots));
    r.service::<dyn MapBank>(Arc::new(LightBank));

    r.query("map/maps", |project, args: InView| map_items(project, args.view));
    r.query("map/load-progress", |project, args: InView| {
        Ok(project.parts.get::<MapLoads>()?.progress(&project.shared, args.view))
    });
    r.edit("map/load", |project, args: LoadArgs| load_map(project, args.view, &args.map, args.options));
    r.edit("map/load-all", |project, args: LoadAllArgs| {
        load_maps(project, args.view, &args.maps, args.preferred.as_deref())
    });
    r.task_with_queued_cancel(
        loading::LOAD,
        |cx, args| loading::run(&cx, &args),
        |cx, args| loading::cancelled(&cx, &args),
    );
    r.task("map/unload", |cx, args: UnloadArgs| unload_maps(&cx, &args.maps, args.answer));
    r.task("map/unload-all", |cx, args: CloseArgs| unload_all(&cx, args.view, args.answer));
    r.task("map/save", |cx, args: MapsArgs| save_maps(&cx, Some(&args.maps)));

    r.query("map/views", |project, (): ()| views(project));
    r.edit("map/open-view", |project, (): ()| MapViews::open(project));
    r.edit("map/restore-view", |project, (): ()| MapViews::restore(project));
    r.edit("map/activate-view", |project, args: InView| MapViews::activate(project, args.view));
    r.task("map/close-view", |cx, args: CloseArgs| close_view(&cx, args.view, args.answer));
    r.edit("map/pick", |project, args: PickArgs| {
        MapViews::update(project, args.view, |view| view.show_map(args.map.as_deref()))
    });
    r.edit("map/select", |project, args: SelectArgs| select(project, args.view, &args.objects, args.mode));
}

/// Every map of the project in the order of its list of files.
pub fn map_items(project: &Project, view: u32) -> Result<Vec<MapItem>> {
    let session = project.parts.get::<MapSession>()?;
    let pending = project.parts.get::<MapLoads>()?.pending(&project.shared).into_iter();
    let pending: HashMap<_, _> = pending.map(|(map, view, is_queued)| (map, (view, is_queued))).collect();
    let item = |info: sb_maps::read::MapInfo| {
        let open = session.find(&info.name);
        let (state, view) = match (open, pending.get(info.name.as_str()).copied()) {
            (Some(map), _) if map.view() == view => (MapState::Open, Some(view)),
            (Some(map), _) => (MapState::OpenElsewhere, Some(map.view())),
            (None, Some((view, true))) => (MapState::Queued, Some(view)),
            (None, Some((view, false))) => (MapState::Loading, Some(view)),
            (None, None) => (MapState::Closed, None),
        };
        let open = open.map(|map| open_info(project, session, map));
        MapItem { name: info.name, alias: info.alias, state, view, open }
    };
    Ok(maps(project.parts.get::<ProjectModel>()?).into_iter().map(item).collect())
}

fn open_info(project: &Project, session: &MapSession, map: &OpenMap) -> OpenMapInfo {
    OpenMapInfo {
        doc: map.id(),
        root: map.root(),
        unsaved: map.docs().filter(|doc| project.documents().is_unsaved(*doc)).collect(),
        save_error: session.save_error(map.id()).cloned(),
    }
}

pub fn views(project: &Project) -> Result<Vec<ViewInfo>> {
    let views = project.parts.get::<MapViews>()?;
    let info = |(number, view): (u32, &super::MapView)| ViewInfo {
        view: number,
        is_active: number == views.active(),
        map: view.map().map(str::to_owned),
        objects: view.objects().to_vec(),
    };
    Ok(views.open_views().map(info).collect())
}
