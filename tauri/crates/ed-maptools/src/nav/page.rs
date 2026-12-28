use super::{
    check::{self, Report, Summary},
    data::{self, Body, Game, MapItem, Source},
    display::{Display, Legend},
    faces::{self, Inspector},
    Session, View,
};
use sb_contract::{Project, Result};
use sb_navmesh::nav_model::{self, NavmeshSet};
use serde::Serialize;
use ts_rs::TS;

#[derive(Serialize, TS)]
pub struct Maps {
    pub game: Game,
    pub maps: Vec<MapItem>,
    pub overlay: bool,
    pub selected: Option<u32>,
    pub version: Option<u32>,
    pub stale: bool,
    pub loading: bool,
}

pub fn maps(project: &Project, args: View) -> Result<Maps> {
    let (game, maps) = data::maps(project, args.view)?;
    let session = super::session(project, args.view);
    let selected = session.map(|s| s.source.id.0);
    let version = session.map(|s| s.version);
    let stale = session.is_some_and(|s| !s.matches(project));
    let overlay = session.is_some_and(|s| s.display.shown);
    let loading =
        project.parts.get::<super::Sessions>().is_ok_and(|sessions| sessions.requests.contains_key(&args.view));
    Ok(Maps { game, maps, overlay, selected, version, stale, loading })
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct Item {
    pub object: Option<u32>,
    pub entry: usize,
    pub file: Option<String>,
    pub label: String,
    pub model: Option<i32>,
    pub legacy_model: Option<String>,
    pub entities: usize,
    pub name_id: Option<u32>,
    pub binder_id: Option<i32>,
    pub o_set: bool,
    pub quarter: Option<u8>,
    pub vertices: usize,
    pub faces: usize,
    pub gates: usize,
}

impl Item {
    fn new(source: &Source, entry: usize) -> Self {
        let mut item = Self {
            entry,
            object: source.entries[entry].object,
            file: None,
            label: String::new(),
            model: None,
            legacy_model: None,
            entities: 0,
            name_id: None,
            binder_id: None,
            o_set: false,
            quarter: None,
            vertices: 0,
            faces: source.face_count(entry),
            gates: 0,
        };
        match &source.body {
            Body::Havok(s) => {
                let map = s.data();
                let e = &map.navmeshes()[entry];
                item.label = map.file_name_of(e);
                item.name_id = Some(e.name_id as u32);
                item.model = Some(e.model_id);
                item.o_set = nav_model::set_of(e, map.profile) == NavmeshSet::O;
                item.quarter = nav_model::quarter_of(e, map.profile);
                item.gates = e.gate_nodes.len();
                if let Some(file) = map.file_of(e) {
                    item.file = Some(file.name.clone());
                    item.binder_id = file.binder_id;
                    item.vertices = file.mesh.as_ref().map_or(0, |m| m.vertices.len());
                }
            }
            Body::Nvm(_, v) => {
                let room = &v.rooms[entry];
                item.label = room.part.name.clone();
                item.file = room.file.clone();
                item.legacy_model = Some(room.part.model.clone());
                item.entities = v.nvm(entry).map_or(0, |n| n.entities.len());
                item.vertices = v.nvm(entry).map_or(0, |n| n.vertices.len());
            }
            Body::Ngp(_, v) => {
                item.label = v.label(entry);
                item.file = Some(v.map_id.clone());
                item.legacy_model = v.parts.get(entry).map(|p| p.model.clone());
                item.gates = v.ngp.meshes[entry].gate_count.max(0) as usize;
                item.vertices = v.ngp.meshes[entry].vertices.len();
            }
        }
        item
    }
}

#[derive(Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct Page {
    pub version: u32,
    pub map: u32,
    pub name: String,
    pub game: Game,
    pub summary: Summary,
    pub items: Vec<Item>,
    pub has_o_set: bool,
    pub roster: Option<super::models::Roster>,
    pub layers: Vec<super::display::LayerOption>,
    pub face_bits: Vec<(u32, String)>,
    pub edge_bits: Vec<(u32, String)>,
    pub ngp_types: Vec<String>,
    pub display: Display,
    pub generation: super::generate::GenerateOptions,
    pub defaults: super::generate::GenerateOptions,
    pub legend: Vec<Legend>,
    pub unplaced_links: usize,
    pub selected: Option<usize>,
    pub inspector: Option<Inspector>,
    pub link_start: Option<super::display::Hit>,
    pub setups: Vec<super::links::Setup>,
    pub stitch: Option<super::stitch::Stitch>,
    pub gates: Option<super::gates::Gates>,
    pub nvm: Option<super::nvm::NvmInfo>,
    pub ngp: Option<super::ngp::NgpInfo>,
    pub pending: Vec<super::brush::Pending>,
    pub triangle: Option<super::topology::Triangle>,
    pub report: Option<Report>,
    pub message: Option<String>,
    pub error: Option<String>,
}

impl Page {
    fn new(project: &Project, view: u32, session: &Session) -> Result<Self> {
        let source = &session.source;
        let inspector = session.pick.map(|pick| faces::inspect(source, pick)).transpose()?;
        let items = (0..source.entries.len()).map(|entry| Item::new(source, entry)).collect();
        Ok(Self {
            version: session.version,
            map: source.id.0,
            name: source.name.clone(),
            game: source.body.game(),
            summary: check::summary(source),
            items,
            has_o_set: source.modern().is_ok_and(|m| m.profile.has_o_set),
            roster: source.roster.clone(),
            layers: super::display::options(source),
            face_bits: match source.body.game() {
                Game::Ngp => {
                    sb_navmesh::nav_ngp::flags::ATTRIBUTE_BITS.into_iter().map(|(v, k)| (v, k.to_owned())).collect()
                }
                Game::Nvm => [
                    "INSIDE_WALL",
                    "BLOCK_GATE",
                    "CLOSED_DOOR",
                    "DOOR",
                    "HOLE",
                    "LADDER",
                    "LARGE_SPACE",
                    "EDGE",
                    "EVENT",
                    "LANDING_POINT",
                    "FLOOR_TO_WALL",
                    "DEGENERATE",
                    "WALL",
                    "BLOCK",
                    "GATE",
                    "DISABLE",
                ]
                .into_iter()
                .enumerate()
                .map(|(i, k)| (1 << i, k.to_owned()))
                .collect(),
                _ => nav_model::FACE_DATA_BITS.into_iter().map(|(v, key)| (v, key.to_owned())).collect(),
            },
            ngp_types: sb_navmesh::nav_ngp::flags::TYPES.into_iter().map(str::to_owned).collect(),
            edge_bits: nav_model::EDGE_DATA_BITS.into_iter().map(|(v, key)| (v, key.to_owned())).collect(),
            display: session.display.clone(),
            generation: session.generation.options.clone(),
            defaults: super::generate::GenerateOptions::new(source.body.game()),
            legend: session.legend.as_ref().clone(),
            unplaced_links: session.unplaced_links,
            selected: session.selected,
            inspector,
            link_start: session.link_start,
            setups: super::links::setups(source, session.pick)?,
            stitch: session.stitch.as_ref().map(|preview| preview.summary.clone()),
            gates: super::gates::page(session),
            nvm: super::nvm::page(session),
            ngp: super::ngp::page(project, view, session)?,
            pending: session.work.as_ref().map(|w| w.pending()).unwrap_or_default(),
            triangle: session.triangle.clone(),
            report: session.report.as_deref().cloned(),
            message: session.message.clone(),
            error: session.error.clone(),
        })
    }
}

pub fn page(project: &Project, args: View) -> Result<Option<Page>> {
    super::session(project, args.view).map(|s| Page::new(project, args.view, s)).transpose()
}
