//! The game's own images of the world map (`WorldMapTileSet.cs`): squares of 256 pixels in several levels, in the menu's files.

use std::collections::HashMap;
use std::sync::Arc;

use fancy_regex::Regex;
use parking_lot::Mutex;
use sb_assets::Tpf;
use sb_containers::binder::BinderFileHeader;
use sb_containers::{Bnd4, Bxf4, Game, ReadOptions};
use sb_contract::{AppError, Bytes, InFile, Part, Project, ProjectType, Registry, Result, TaskContext};
use sb_project::project_model::{containers_game, read_options, ProjectModel};
use sb_project::vfs::VfsPath;
use sb_settings::{Localization, Settings};
use sb_texture::dds::Texture;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::layout::WorldMapSource;

pub(super) fn register(r: &mut Registry) {
    r.task("map/world-map/image", |cx, args: ImageOf| image(&cx, args));
    r.task("map/world-map/picture", |cx, args: PictureOf| picture(&cx, &args));
}

pub(super) fn unload(project: &mut Project) {
    project.parts.remove::<Images>();
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[ts(rename = "WorldMapImageOf")]
struct ImageOf {
    source: WorldMapSource,
    /// The layer below the ground, where there is one.
    underground: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "WorldMapImage")]
struct ImageInfo {
    /// Which image it is, for `map/world-map/picture`.
    image: String,
    /// The width and height in pixels of the finest level.
    size: f32,
    has_underground: bool,
    /// The finest first.
    levels: Vec<LevelInfo>,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "WorldMapLevel")]
struct LevelInfo {
    /// How large it is, the finest being 1.
    scale: f32,
    /// The row that is at the top. They count from below.
    top_row: u32,
    /// The columns and rows of the squares that there are.
    cells: Vec<(u32, u32)>,
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "WorldMapPictureOf")]
struct PictureOf {
    image: String,
    level: u32,
    x: u32,
    y: u32,
}

/// An image, a level, a column and a row.
type Cell = (String, u32, u32, u32);

enum Picture {
    /// In the menu's data file of Elden Ring, which has more than a gigabyte.
    Stored(BinderFileHeader),
    Read(Arc<Tpf>, usize),
}

struct Pictures {
    size: f32,
    scales: &'static [f32],
    cells: HashMap<Cell, Picture>,
}

/// Read when the world map is shown for the first time.
#[derive(Default, Clone)]
struct Images(Arc<Mutex<Option<Arc<Pictures>>>>);

impl Part for Images {}

const UNDERGROUND: &str = "_B1";
const DATA: &str = "/menu/71_maptile.tpfbdt";

fn image(cx: &TaskContext, ImageOf { source, underground }: ImageOf) -> Result<ImageInfo> {
    let pictures = pictures(cx)?;
    let below = format!("{}{UNDERGROUND}", source.image());
    let has_underground = pictures.cells.keys().any(|(image, ..)| *image == below);
    let image = if underground && has_underground { below } else { source.image().to_owned() };
    let levels = (0..).zip(pictures.scales).map(|(level, &scale)| {
        let cells = pictures.cells.keys().filter(|(of, at, ..)| *of == image && *at == level);
        let mut cells: Vec<_> = cells.map(|(_, _, x, y)| (*x, *y)).collect();
        cells.sort_unstable();
        LevelInfo { scale, top_row: (pictures.size * scale / 256.0).ceil() as u32 - 1, cells }
    });
    Ok(ImageInfo { levels: levels.collect(), image, size: pictures.size, has_underground })
}

/// The answer is the width and the height, little-endian numbers of 32 bits, and then the pixels: red, green, blue and alpha.
fn picture(cx: &TaskContext, PictureOf { image, level, x, y }: &PictureOf) -> Result<Bytes> {
    let pictures = pictures(cx)?;
    let missing = || AppError::not_found("The world map has no such square");
    let decoded = match pictures.cells.get(&(image.clone(), *level, *x, *y)).ok_or_else(missing)? {
        Picture::Read(tpf, index) => decode(tpf, *index)?,
        Picture::Stored(header) => {
            let (model, options) = model(cx)?;
            let part = |value: i64| usize::try_from(value).map_err(|_| missing());
            let path = VfsPath::new(DATA)?;
            let fs = model.files.fs();
            let stored = fs.try_read_part(&path, part(header.data_offset)?, part(header.compressed_size)?)?;
            let stored = stored.ok_or_else(|| fs.missing(&path))?;
            cx.check()?;
            let name = header.name.as_deref().unwrap_or_default();
            let (data, _) = header.unpack(&stored, &options).in_file(name)?;
            decode(&sb_containers::read_file_with::<Tpf>(&data, &options).in_file(name)?.0, 0)?
        }
    };
    let mut answer: Vec<u8> =
        [decoded.width(), decoded.height()].iter().flat_map(|n| (*n as u32).to_le_bytes()).collect();
    answer.extend(decoded.pixels());
    Ok(Bytes(answer))
}

fn decode(tpf: &Tpf, index: usize) -> Result<sb_texture::Image> {
    let texture = tpf.textures.get(index).ok_or_else(|| AppError::not_found("The square has no texture"))?;
    let failed =
        |error: &dyn std::fmt::Display| AppError::invalid(format!("{} can't be shown ({error})", texture.name));
    let dds = sb_texture::get_dds_bytes(Some(tpf), texture)?;
    let read = Texture::read_dds(&dds).map_err(|error| failed(&error))?;
    let image = read.images.first().ok_or_else(|| failed(&"it has no image"))?;
    sb_texture::to_rgba8(image).map_err(|error| failed(&error))
}

fn model(cx: &TaskContext) -> Result<(ProjectModel, ReadOptions)> {
    let model = cx.read(|project| project.parts.get::<ProjectModel>().cloned())?;
    let game = containers_game(model.descriptor.project_type).unwrap_or(Game::Er);
    let options = read_options(game, &cx.shared().get::<Settings>());
    Ok((model, options))
}

fn pictures(cx: &TaskContext) -> Result<Arc<Pictures>> {
    let find = |project: &Project| project.parts.get::<Images>().ok().cloned();
    let images = match cx.read(|project| Ok(find(project)))? {
        Some(images) => images,
        None => cx.edit(|project| Ok(project.parts.get_or_default::<Images>().clone()))?,
    };
    // Whoever comes second waits for the first
    let mut kept = images.0.lock();
    if let Some(pictures) = &*kept {
        return Ok(pictures.clone());
    }
    let (model, options) = model(cx)?;
    let read = match model.descriptor.project_type {
        ProjectType::ER => elden_ring(&model, &options),
        ProjectType::NR => nightreign(cx, &model, &options),
        _ => Err(AppError::unsupported("This game has no world map")),
    };
    let read = read.inspect_err(|error| {
        tracing::error!("{}: {error}", cx.shared().get::<Localization>().get("MAP_WorldMapTiles_Failed_Load"));
    });
    let read = Arc::new(read?);
    *kept = Some(read.clone());
    Ok(read)
}

fn elden_ring(model: &ProjectModel, options: &ReadOptions) -> Result<Pictures> {
    let name = pattern(r"(?i)MENU_MapTile_(M\d\d)_L(\d)_(\d\d)_(\d\d)_([0-9a-f]{8})")?;
    let read = |path: &str| -> Result<_> { model.files.fs().read(&VfsPath::new(path)?) };
    let header = "/menu/71_maptile.tpfbhd";
    let files = Bxf4::read_header(&read(header)?, options).in_file(header)?.files;
    let masks = "/menu/71_maptile.mtmskbnd.dcx";
    let masks = read_masks(&read(masks)?, options).in_file(masks)?;

    // A square has one picture for each set of map fragments that the player can have
    let scales: &[f32] = &[1.0, 0.75, 0.2];
    let mut variants = HashMap::<Cell, Vec<(u32, BinderFileHeader)>>::new();
    for file in files {
        let Some(found) = groups(&name, file.name.as_deref().unwrap_or_default()) else { continue };
        let [Some(image), Some(level), Some(x), Some(y), Some(flags)] = &found[..] else { continue };
        let (Ok(level), Ok(x), Ok(y)) = (level.parse::<u32>(), x.parse(), y.parse()) else { continue };
        let Ok(flags) = u32::from_str_radix(flags, 16) else { continue };
        if (level as usize) < scales.len() {
            variants.entry((image.to_uppercase(), level, x, y)).or_default().push((flags, file));
        }
    }
    let cells = variants.into_iter().filter_map(|(cell, variants)| {
        let number = cell.1 * 10000 + cell.2 * 100 + cell.3;
        let mask = masks.get(&(cell.0.clone(), number)).copied().unwrap_or_default();
        Some((cell, Picture::Stored(most_complete(variants, mask)?)))
    });
    Ok(Pictures { size: 41.0 * 256.0, scales, cells: cells.collect() })
}

/// The one with every fragment of the mask, or else the first with the most of them and no other.
fn most_complete<T>(variants: Vec<(u32, T)>, mask: u32) -> Option<T> {
    let mut best: Option<(u32, T)> = None;
    for (flags, variant) in variants {
        if flags & !mask == 0 && best.as_ref().is_none_or(|(most, _)| flags.count_ones() > most.count_ones()) {
            best = Some((flags, variant));
        }
    }
    best.map(|(_, variant)| variant)
}

/// The fragments that each square has, by image and number.
fn read_masks(data: &[u8], options: &ReadOptions) -> Result<HashMap<(String, u32), u32>> {
    let name = pattern(r"(?i)MENU_MapTile_(M\d\d)\.mtmsk")?;
    let mut masks = HashMap::new();
    for file in sb_containers::read_file_with::<Bnd4>(data, options)?.0.files {
        let Some(found) = groups(&name, file.name.as_deref().unwrap_or_default()) else { continue };
        let image = found[0].clone().unwrap_or_default().to_uppercase();
        let text = String::from_utf8_lossy(&file.bytes);
        let xml = roxmltree::Document::parse(text.trim_start_matches('\u{feff}'))
            .map_err(|error| AppError::invalid(format!("{image}: {error}")))?;
        for element in xml.descendants().filter(|node| node.has_tag_name("MapTileMask")) {
            let number = |name| element.attribute(name).and_then(|text| text.trim().parse::<u32>().ok());
            if let (Some(id), Some(mask)) = (number("id"), number("mask")) {
                masks.insert((image.clone(), id), mask);
            }
        }
    }
    Ok(masks)
}

fn nightreign(cx: &TaskContext, model: &ProjectModel, options: &ReadOptions) -> Result<Pictures> {
    let name = pattern(r"(?i)^MENU_MapTile_L(\d)_(\d\d)_(\d\d)(_B1)?$")?;
    let scales: &[f32] = &[1.0, 0.5];
    let mut cells = HashMap::new();
    let path = |image: u32| VfsPath::new(&format!("/menu/71_maptile_m{image:02}.tpf.dcx"));
    for image in 0..6 {
        cx.check()?;
        let Some(data) = model.files.fs().try_read(&path(image)?)? else { continue };
        let tpf: Arc<Tpf> = Arc::new(sb_containers::read_file_with(&data, options).in_file(path(image)?.as_str())?.0);
        let key = format!("M{image:02}");
        let (mut above, mut below) = (Vec::new(), Vec::new());
        for (index, texture) in tpf.textures.iter().enumerate() {
            let Some(found) = groups(&name, &texture.name) else { continue };
            let [Some(level), Some(x), Some(y), is_below] = &found[..] else { continue };
            let (Ok(level), Ok(x), Ok(y)) = (level.parse::<u32>(), x.parse(), y.parse()) else { continue };
            if (level as usize) < scales.len() {
                if is_below.is_some() { &mut below } else { &mut above }.push(((level, x, y), index));
            }
        }
        // Below the ground only some squares are different
        let underground = if below.is_empty() { Vec::new() } else { above.iter().chain(&below).copied().collect() };
        let mut add = |image: &str, found: Vec<((u32, u32, u32), usize)>| {
            for ((level, x, y), index) in found {
                cells.insert((image.to_owned(), level, x, y), Picture::Read(tpf.clone(), index));
            }
        };
        add(&key, above);
        add(&format!("{key}{UNDERGROUND}"), underground);
    }
    if cells.is_empty() {
        return Err(model.files.fs().missing(&path(0)?));
    }
    Ok(Pictures { size: 6.0 * 256.0, scales, cells })
}

fn pattern(pattern: &str) -> Result<Regex> {
    Regex::new(pattern).map_err(|error| AppError::internal(error.to_string()))
}

/// What the groups of the first match have.
fn groups(pattern: &Regex, text: &str) -> Option<Vec<Option<String>>> {
    let found = pattern.captures(text).ok()??;
    Some(found.iter().skip(1).map(|group| group.map(|group| group.as_str().to_owned())).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_picture_with_the_most_fragments_is_shown() {
        let of = |mask| most_complete(vec![(0, 'a'), (1, 'b'), (2, 'c'), (3, 'd'), (7, 'e')], mask);
        assert_eq!([of(0), of(1), of(3), of(6), of(12)], [Some('a'), Some('b'), Some('d'), Some('c'), Some('a')]);
        assert_eq!(most_complete(vec![(4, 'a')], 3), None);
    }
}
