//! The world map images are game assets. Decode on demand and use one source
//! record for both levels of an NR tile that has no separate underground layer.
use ed_map::session::MapSession;
use fancy_regex::Regex;
use sb_assets::{tpf::names::packed_files, Tpf};
use sb_containers::{read_file_with, BinderFileHeader, Bnd4, ReadOptions};
use sb_contract::{AppError, Bytes, Part, ProjectType, Result, TaskContext};
use sb_project::vfs::{ProjectFiles, VfsPath};
use sb_texture::dds::Texture;
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    sync::{Arc, LazyLock},
};
use ts_rs::TS;

#[derive(Clone, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord, Debug, TS)]
pub(super) struct WorldCell {
    map: String,
    level: u8,
    x: u8,
    y: u8,
}
impl WorldCell {
    fn mask_id(&self) -> u32 {
        u32::from(self.level) * 10_000 + u32::from(self.x) * 100 + u32::from(self.y)
    }
    fn underground(&self) -> Self {
        Self { map: format!("{}_B1", self.map), ..self.clone() }
    }
}

type Masks = BTreeMap<(String, u32), u32>;

static MASK: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)MENU_MapTile_(M[0-9]{2})\.mtmsk").unwrap());
static ER: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)MENU_MapTile_(M[0-9]{2})_L([0-2])_([0-9]{2})_([0-9]{2})_([0-9a-f]{8})").unwrap());
static NR: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)^MENU_MapTile_L([01])_([0-9]{2})_([0-9]{2})(_B1)?$").unwrap());

fn masks(bytes: &[u8], options: &ReadOptions) -> Result<Masks> {
    let mut masks = Masks::new();
    for file in read_file_with::<Bnd4>(bytes, options)?.0.files {
        let Some(caps) = file.name.as_deref().and_then(|s| MASK.captures(s).ok().flatten()) else { continue };
        let name = caps[1].to_ascii_uppercase();
        let xml = std::str::from_utf8(&file.bytes).map_err(|e| AppError::invalid(e.to_string()))?;
        let doc = roxmltree::Document::parse(xml).map_err(|e| AppError::invalid(e.to_string()))?;
        for element in doc.descendants().filter(|e| e.has_tag_name("MapTileMask")) {
            let number = |key| element.attribute(key).and_then(|v| v.trim().parse::<u32>().ok());
            if let (Some(id), Some(mask)) = (number("id"), number("mask")) {
                masks.insert((name.clone(), id), mask);
            }
        }
    }
    Ok(masks)
}

fn er_entries(headers: Vec<BinderFileHeader>, masks: &Masks) -> BTreeMap<WorldCell, BinderFileHeader> {
    let mut picked = BTreeMap::<WorldCell, (u32, BinderFileHeader)>::new();
    for file in headers {
        let Some(c) = file.name.as_deref().and_then(|s| ER.captures(s).ok().flatten()) else { continue };
        let cell = WorldCell {
            map: c[1].to_ascii_uppercase(),
            level: c[2].parse().unwrap(),
            x: c[3].parse().unwrap(),
            y: c[4].parse().unwrap(),
        };
        let flags = u32::from_str_radix(&c[5], 16).unwrap();
        let mask = masks.get(&(cell.map.clone(), cell.mask_id())).copied().unwrap_or(0);
        // The exact mask always has the highest population count of all its
        // subsets. Among equal subsets the first entry in the binder wins.
        if flags & !mask == 0 && picked.get(&cell).is_none_or(|(bits, _)| *bits < flags.count_ones()) {
            picked.insert(cell, (flags.count_ones(), file));
        }
    }
    picked.into_iter().map(|(k, (_, file))| (k, file)).collect()
}

/// Read only the requested part of the data file, including when it lives in an archive.
struct Data {
    files: ProjectFiles,
    path: VfsPath,
}
impl Data {
    fn open(files: ProjectFiles) -> Result<Self> {
        let path = VfsPath::new("/menu/71_maptile.tpfbdt")?;
        if files.fs().try_read_part(&path, 0, 4)?.as_deref() != Some(b"BDF4") {
            return Err(AppError::invalid("Invalid world map tile data"));
        }
        Ok(Self { files, path })
    }

    fn tpf(&self, header: &BinderFileHeader, options: &ReadOptions) -> Result<Tpf> {
        let extent = |n: i64| usize::try_from(n).map_err(|_| AppError::invalid("Invalid tile extent"));
        let fs = self.files.fs();
        let bytes = fs
            .try_read_part(&self.path, extent(header.data_offset)?, extent(header.compressed_size)?)?
            .ok_or_else(|| fs.missing(&self.path))?;
        let (data, _) = header.unpack(&bytes, options)?;
        Ok(read_file_with::<Tpf>(&data, options)?.0)
    }
}

enum Image {
    Packed(BinderFileHeader),
    Night(Arc<Tpf>, usize),
}

type Cells = BTreeMap<WorldCell, Image>;

fn night(cells: &mut Cells, map: &str, tpf: Arc<Tpf>) {
    let mut underground = Vec::new();
    let mut base = Vec::new();
    for (i, texture) in tpf.textures.iter().enumerate() {
        let Some(c) = NR.captures(texture.name.as_str()).ok().flatten() else { continue };
        let cell = WorldCell {
            map: map.to_owned(),
            level: c[1].parse().unwrap(),
            x: c[2].parse().unwrap(),
            y: c[3].parse().unwrap(),
        };
        if c.get(4).is_some() {
            underground.push((cell.underground(), i))
        } else {
            base.push((cell, i))
        }
    }
    for (cell, i) in base {
        if !underground.is_empty() {
            cells.insert(cell.underground(), Image::Night(tpf.clone(), i));
        }
        cells.insert(cell, Image::Night(tpf.clone(), i));
    }
    for (cell, i) in underground {
        cells.insert(cell, Image::Night(tpf.clone(), i));
    }
}

/// All views of this Map Editor session share the first successful load.
/// Lock this only outside of the project lock. A failed read can be retried.
#[derive(Default, Clone)]
pub(super) struct Sources(Arc<parking_lot::Mutex<Option<Arc<Set>>>>);
impl Part for Sources {}
struct Set {
    cells: Cells,
    data: Option<Data>,
    options: ReadOptions,
    nr: bool,
}

#[derive(Serialize, TS)]
pub(super) struct Sheet {
    cells: Vec<WorldCell>,
    scales: Vec<f32>,
    size: u32,
}
impl Set {
    fn manifest(&self) -> Sheet {
        let (size, scales) = if self.nr { (6 * 256, vec![1., 0.5]) } else { (41 * 256, vec![1., 0.75, 0.2]) };
        Sheet { size, scales, cells: self.cells.keys().cloned().collect() }
    }
    /// Width and height as little-endian u32, followed by tightly packed RGBA pixels.
    fn decode(&self, cell: &WorldCell) -> Result<Bytes> {
        let missing = || AppError::not_found("World map tile is unavailable");
        let decode = |tpf: &Tpf, index: usize| -> Result<sb_texture::Image> {
            let texture = tpf.textures.get(index).ok_or_else(missing)?;
            let failed = |error: &dyn std::fmt::Display| AppError::invalid(format!("{}: {error}", texture.name));
            let dds = sb_texture::get_dds_bytes(Some(tpf), texture)?;
            let read = Texture::read_dds(&dds).map_err(|error| failed(&error))?;
            let image = read.images.first().ok_or_else(missing)?;
            sb_texture::to_rgba8(image).map_err(|error| failed(&error))
        };
        let image = match self.cells.get(cell).ok_or_else(missing)? {
            Image::Packed(header) => decode(&self.data.as_ref().ok_or_else(missing)?.tpf(header, &self.options)?, 0)?,
            Image::Night(tpf, i) => decode(tpf, *i)?,
        };
        let mut bytes = Vec::with_capacity(8 + image.pixels().len());
        bytes.extend((image.width() as u32).to_le_bytes());
        bytes.extend((image.height() as u32).to_le_bytes());
        bytes.extend(image.pixels());
        Ok(Bytes(bytes))
    }
}

pub(super) fn open(cx: TaskContext, _: ()) -> Result<Sheet> {
    let sources = cx.edit(|p| {
        p.parts.get::<MapSession>()?;
        Ok(p.parts.get_or_default::<Sources>().clone())
    })?;
    let mut cached = sources.0.lock();
    cx.check()?;
    if let Some(set) = cached.as_ref() {
        return Ok(set.manifest());
    }
    let (model, options) = cx.read(super::bank::source)?;
    let fs = model.files.fs();
    let mut cells = Cells::new();
    let mut data = None;
    let nr = model.descriptor.project_type == ProjectType::NR;
    match model.descriptor.project_type {
        ProjectType::ER => {
            let header = fs.read(&VfsPath::new("/menu/71_maptile.tpfbhd")?)?;
            let files =
                packed_files(&header, &options).ok_or_else(|| AppError::invalid("Invalid world map tile header"))?;
            let masks = masks(&fs.read(&VfsPath::new("/menu/71_maptile.mtmskbnd.dcx")?)?, &options)?;
            cx.check()?;
            data = Some(Data::open(model.files.clone())?);
            cells.extend(er_entries(files, &masks).into_iter().map(|(k, v)| (k, Image::Packed(v))));
        }
        ProjectType::NR => {
            for i in 0..6 {
                cx.progress(i, 6)?;
                let path = VfsPath::new(&format!("/menu/71_maptile_m{i:02}.tpf.dcx"))?;
                if let Some(bytes) = fs.try_read(&path)? {
                    let (tpf, _) = read_file_with::<Tpf>(&bytes, &options)?;
                    night(&mut cells, &format!("M{i:02}"), Arc::new(tpf));
                }
            }
        }
        _ => return Err(AppError::refused("World maps require Elden Ring or Nightreign")),
    }
    if cells.is_empty() {
        return Err(AppError::not_found("No world map images in this project"));
    }
    let set = Arc::new(Set { cells, data, options, nr });
    cx.check()?;
    *cached = Some(set.clone());
    Ok(set.manifest())
}

pub(super) fn image(cx: TaskContext, cell: WorldCell) -> Result<Bytes> {
    let sources = cx.read(|p| p.parts.get::<Sources>().cloned())?;
    let set = sources.0.lock().clone().ok_or_else(|| AppError::not_found("No world map images loaded"))?;
    cx.check()?;
    set.decode(&cell)
}

#[cfg(test)]
mod tests {
    use super::*;
    use sb_containers::{BinderFile, Bxf4, Bxf4Reader};
    #[test]
    fn prefer_exact_mask_then_most_set_bits_in_the_mask_and_first_on_ties() {
        let mut b = Bxf4 { version: "07D7R6".into(), ..Bxf4::default() };
        for (i, variant) in [0, 1, 0b1011, 0b1101, 0b1111, 0b11111].into_iter().enumerate() {
            b.files.push(BinderFile {
                id: i as i32,
                name: Some(format!("menu_MapTile_m10_L2_03_04_{variant:08x}.tpf.dcx")),
                ..Default::default()
            });
        }
        let (header, data) = b.write().unwrap();
        let reader = Bxf4Reader::new(&header, data, &ReadOptions::default()).unwrap();
        for (mask, id) in [(0, 0), (0b101, 1), (0b1101, 3), (0b1111, 4), (0b11011, 2)] {
            let result = er_entries(reader.files.clone(), &Masks::from([(("M10".into(), 20304), mask)]));
            assert_eq!(result.values().next().unwrap().id, id);
        }
        let result = er_entries(reader.files[..4].to_vec(), &Masks::from([(("M10".into(), 20304), 15)]));
        assert_eq!(result.values().next().unwrap().id, 2);
    }
}
