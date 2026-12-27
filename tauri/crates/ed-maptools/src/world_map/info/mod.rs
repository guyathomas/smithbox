//! The map information of Elden Ring: which rows of four params hold at each spot of the world, painted over its map
//! (`Map Info/*`).

mod paint;
mod palette;
mod tile;

pub use paint::{split, Canvas};
pub use tile::{parse_name, InfoTile, Layer, NONE, SIZE};

use ed_map::session::EDITOR;
use sb_contract::{AppError, Bytes, HistoryId, Project, Registry, Result, SaveReport, TaskContext};
use sb_edit::Edit;
use sb_project::project_model::ProjectModel;
use sb_project::vfs::VfsPath;
use sb_settings::localization::Argument;
use sb_settings::Localization;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::layout::info_grid;
use crate::list_files::store;
use palette::{entries, find, value_text};

pub fn register(r: &mut Registry) {
    r.task("map/map-info/open", |cx, (): ()| open(&cx));
    r.task("map/map-info/reload", |cx, (): ()| {
        cx.edit(|project| {
            if project.is_saving() {
                return Err(AppError::refused(words(project, "MAPLST_Is_Saving", &[])));
            }
            store::close::<InfoTile>(project);
            Ok(())
        })?;
        open(&cx)
    });
    r.task("map/map-info/save", |cx, (): ()| -> Result<SaveReport> {
        sb_edit::save(&cx, |project| Ok(store::pending::<InfoTile>(project)))
    });
    r.query("map/map-info/state", |project, OfArea { area }: OfArea| Ok(state(project, &area)));
    r.query("map/map-info/palette", |project, args: PaletteOf| Ok(entries(project, args.layer, &args.area)));
    r.query("map/map-info/find", |project, args: InPalette| Ok(find(project, &args)));
    r.query("map/map-info/at", |project, args: At| Ok(at(project, &args)));
    r.task("map/map-info/pixels", |cx, args: PixelsOf| {
        let tile = cx.read(|project| {
            let mut tiles = tiles(project).map(|(_, tile)| tile);
            tiles
                .find(|tile| tile.stamp == args.stamp)
                .cloned()
                .ok_or_else(|| AppError::not_found("Another stroke was faster"))
        })?;
        let values = tile.values(args.layer).ok_or_else(|| AppError::not_found("The tile doesn't have this layer"))?;
        Ok(Bytes(values))
    });
    r.edit("map/map-info/paint", |project, args: Stroke| {
        let radius = args.size as f32 * 0.5;
        let name = words(project, "MAPWLD_Step_Brush", &[]);
        edit(project, &args.area, args.layer, name, |canvas| {
            let from = args.points.iter().take(1).chain(&args.points);
            for (from, to) in from.zip(&args.points) {
                canvas.line(*from, *to, radius, args.value);
            }
        })
    });
    r.edit("map/map-info/fill", |project, args: Fill| {
        let name = words(project, "MAPWLD_Step_Fill", &[]);
        edit(project, &args.area, args.layer, name, |canvas| canvas.fill(args.x, args.y, args.value))
    });
}

/// All views show the same files, so it is that of a view that there never is.
pub const HISTORY: HistoryId = HistoryId { editor: EDITOR, view: u32::MAX };

fn words(project: &Project, key: &str, values: &[&dyn Argument]) -> String {
    project.shared.get::<Localization>().format(key, values)
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "MapInfoArea")]
struct OfArea {
    /// `m60` or `m61`.
    area: String,
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "MapInfoPaletteOf")]
pub(super) struct PaletteOf {
    area: String,
    layer: Layer,
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "MapInfoInPalette")]
struct InPalette {
    #[serde(flatten)]
    #[ts(flatten)]
    of: PaletteOf,
    search: String,
    exact: bool,
}

/// A pixel, counted over all tiles.
#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "MapInfoAt")]
struct At {
    area: String,
    x: i32,
    y: i32,
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[ts(rename = "MapInfoPixelsOf")]
struct PixelsOf {
    /// That of the tile.
    stamp: u32,
    layer: Layer,
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "MapInfoStroke")]
struct Stroke {
    area: String,
    layer: Layer,
    /// The diameter of the brush in pixels.
    size: u32,
    value: u8,
    /// Where it went, in pixels counted over all tiles.
    points: Vec<(f32, f32)>,
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "MapInfoFill")]
struct Fill {
    area: String,
    layer: Layer,
    value: u8,
    x: i32,
    y: i32,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "MapInfoState")]
struct State {
    is_open: bool,
    tiles: Vec<TileState>,
    /// How many tiles of all areas are unsaved, and how many files couldn't be read.
    unsaved: usize,
    failed: usize,
    layers: Vec<LayerInfo>,
    history: HistoryId,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "MapInfoTile")]
struct TileState {
    name: String,
    /// Which large map it is.
    column: i32,
    row: i32,
    /// Its upper left corner on the image of the world map, and how wide it is there.
    x: f32,
    y: f32,
    size: f32,
    /// Changes with its pixels, and comes back with them.
    stamp: u32,
    is_unsaved: bool,
    /// The game doesn't use one of its pictures.
    has_errors: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "MapInfoLayerInfo")]
struct LayerInfo {
    layer: Layer,
    title: &'static str,
    param: String,
}

/// What is said of a pixel.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "MapInfoSpot")]
struct Spot {
    /// The tile and the pixel in it, or that there is none.
    text: String,
    /// Empty without a tile.
    layers: Vec<SpotLayer>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "MapInfoSpotLayer")]
struct SpotLayer {
    layer: Layer,
    /// Null when the tile doesn't have the layer.
    value: Option<u8>,
    text: String,
}

fn tiles(project: &Project) -> impl Iterator<Item = (&VfsPath, &InfoTile)> {
    store::all::<InfoTile>(project).filter_map(|(path, file)| Some((path, &*file.ok()?.now)))
}

fn open(cx: &TaskContext) -> Result<()> {
    let model = cx.read(|project| project.parts.get::<ProjectModel>().cloned())?;
    let files = model.locator.files().iter().filter(|file| &*file.extension == "mapinfotexbnd");
    // The game doesn't have every file of the dictionary
    let is_there = |path: &VfsPath| model.files.fs().exists(path);
    let paths = files.filter(|file| parse_name(&file.name).is_some()).map(|file| file.path.clone()).filter(is_there);
    store::open::<InfoTile>(cx, &paths.collect::<Vec<_>>())?;
    cx.edit(|project| {
        // Also when there is none
        project.parts.get_or_default::<store::Store<InfoTile>>();
        Ok(())
    })
}

fn state(project: &Project, area: &str) -> State {
    let grid = info_grid();
    let all: Vec<_> = tiles(project).collect();
    let is_unsaved = |path: &VfsPath| store::is_unsaved::<InfoTile>(project, path);
    let of_area = all.iter().filter(|(_, tile)| tile.area == area).map(|(path, tile)| {
        let (x, y) = grid.origin(tile.x, tile.y);
        TileState {
            name: format!("{area}_{:02}_{:02}_02", tile.x, tile.y),
            column: tile.x,
            row: tile.y,
            x,
            y,
            size: grid.size,
            stamp: tile.stamp,
            is_unsaved: is_unsaved(path),
            has_errors: tile.has_errors(),
        }
    });
    let layer = |layer: Layer| LayerInfo { layer, title: layer.title(), param: layer.param(area) };
    State {
        is_open: project.parts.contains::<store::Store<InfoTile>>(),
        tiles: of_area.collect(),
        unsaved: all.iter().filter(|(path, _)| is_unsaved(path)).count(),
        failed: store::all::<InfoTile>(project).filter(|(_, file)| file.is_err()).count(),
        layers: Layer::ALL.map(layer).to_vec(),
        history: HISTORY,
    }
}

/// `MapInfoEditor.DisplayTooltip`.
fn at(project: &Project, At { area, x, y }: &At) -> Spot {
    let ((column, row), (x, y)) = split(*x, *y);
    let name = format!("{area}_{column:02}_{row:02}_02");
    let mut tiles = tiles(project).map(|(_, tile)| tile);
    let Some(tile) = tiles.find(|tile| tile.area == *area && (tile.x, tile.y) == (column, row)) else {
        return Spot { text: words(project, "MAP_MapInfo_Tooltip_No_Tile", &[&name]), layers: Vec::new() };
    };
    let layers = Layer::ALL.map(|layer| {
        let value = tile.get(layer, x, y);
        let text = match value {
            Some(value) => value_text(project, layer, area, value),
            None => words(project, tile.error(layer).unwrap_or("MAP_MapInfo_Tooltip_No_Layer"), &[]),
        };
        SpotLayer { layer, value, text }
    });
    Spot { text: words(project, "MAP_MapInfo_Tooltip_Tile", &[&name, &x, &y]), layers: layers.to_vec() }
}

/// Changes tiles as one step.
fn edit(project: &mut Project, area: &str, layer: Layer, name: String, change: impl FnOnce(&mut Canvas)) -> Result<()> {
    project.take_back()?;
    let of_area: Vec<_> = tiles(project).filter(|(_, tile)| tile.area == area).collect();
    let mut canvas = Canvas::new(layer, of_area.iter().map(|(_, tile)| (*tile).clone()));
    let paths: Vec<_> = of_area.iter().map(|(path, tile)| ((tile.x, tile.y), (*path).clone())).collect();
    change(&mut canvas);
    let changed = canvas.changed().filter_map(|tile| {
        let (_, path) = paths.iter().find(|(of, _)| *of == (tile.x, tile.y))?;
        Some((path.clone(), tile))
    });
    store::replace(project, HISTORY, name, changed.collect())
}
