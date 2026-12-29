//! The lightmaps of the map pieces of Dark Souls III and Bloodborne. C#: `DolLightmapBank`.
//!
//! A map piece has two textures, one with the light and one with where it comes from. A piece that is there more than once shares
//! them with others, and has a place in them.

use std::collections::{BTreeSet, HashMap, HashSet};

use rayon::prelude::*;
use sb_assets::Tpf;
use sb_containers::{read_file, Bxf4, Bxf4Reader, ReadOptions};
use sb_contract::Result;
use sb_io::{Vector3, Vector4};
use sb_project::project_model::ProjectModel;
use sb_project::vfs::VfsPath;
use sb_render::lighting::LightmapRecord;

/// The state of a map that its light is baked for. Others are for what changes in it.
const BAKE: &str = "0000";

/// The light of a part of Bloodborne without a lightmap. The game has a texture of one pixel for them; this was matched by eye.
pub const BLOODBORNE_MISSING_LIGHT: f32 = 0.25;

/// The lightmaps that the files of an area have
#[derive(Debug, Default)]
pub struct AreaLightmaps {
    /// In lower case
    names: HashSet<String>,
    /// What the colours of a texture are to be multiplied with
    scales: HashMap<String, Vector3>,
}

fn texture_name(path: Option<&str>) -> Option<String> {
    let leaf = path?.rsplit(['/', '\\']).next()?.to_ascii_lowercase();
    let name = leaf.strip_suffix(".tpf.dcx")?;
    // The lower-resolution copies end in _l.
    (!name.ends_with("_l")).then(|| name.to_owned())
}

fn archive(area: &str) -> Result<[VfsPath; 2]> {
    let path = |end: &str| VfsPath::new(&format!("/map/{area}/gi_env_{area}.{end}"));
    Ok([path("tpfbhd")?, path("tpfbdt")?])
}

impl AreaLightmaps {
    /// The atlas picker only needs names. Keep the large data file and the HDR scales out of this read.
    pub(crate) fn catalog(project: &ProjectModel, area: &str) -> Result<Self> {
        let [header, data] = archive(area)?;
        let fs = project.files.fs();
        let [index, _] = project.files.read_pair(&header, &data, |path| {
            if path == &header && fs.exists(&header) && fs.exists(&data) {
                fs.read(&header).map(Some)
            } else {
                Ok(None)
            }
        })?;
        let Some(index) = index else { return Ok(Self::default()) };
        let binder = Bxf4::read_header(&index, &ReadOptions::default())?;
        let names = binder.files.iter().filter_map(|file| texture_name(file.name.as_deref())).collect();
        Ok(Self { names, ..Self::default() })
    }

    /// `area` is such as `m30`. Reads much.
    pub fn read(project: &ProjectModel, area: &str) -> Self {
        let read = || -> Result<Self> {
            let fs = project.files.fs();
            let [header, data] = archive(area)?;
            if !fs.exists(&header) || !fs.exists(&data) {
                return Ok(Self::default());
            }
            let [header, data] = project.files.read_pair(&header, &data, |path| fs.read(path))?;
            let binder = Bxf4Reader::new(&header, data.to_vec(), &ReadOptions::default())?;
            let mut found = Self::default();
            let mut scaled = Vec::new();
            for file in &binder.files {
                let Some(name) = texture_name(file.name.as_deref()) else { continue };
                if name.contains("_dol_00") && name.contains(&format!("_gi_{BAKE}_")) {
                    scaled.push((name.clone(), file));
                }
                found.names.insert(name);
            }
            let scale = |(name, file)| {
                let tpf = read_file::<Tpf>(&binder.read_file(file).ok()?).ok()?.0;
                match *tpf.textures.first()?.float_struct.as_ref()?.values {
                    [x, y, z, ..] => Some((name, Vector3 { x, y, z })),
                    _ => None,
                }
            };
            found.scales = scaled.into_par_iter().filter_map(scale).collect();
            Ok(found)
        };
        read().unwrap_or_else(|error| {
            tracing::error!("gi_env_{area}: {error}");
            Self::default()
        })
    }

    fn has(&self, name: &str) -> bool {
        self.names.contains(&name.to_ascii_lowercase())
    }

    fn scale(&self, name: &str) -> Vector3 {
        self.scales.get(&name.to_ascii_lowercase()).copied().unwrap_or(Vector3::ONE)
    }

    /// The numbers of the shared textures that a model of a map has for a bake such as `0000`
    pub fn atlas_ids(&self, map: &str, model: &str, bake: &str) -> BTreeSet<i32> {
        let Some(code) = map_code(map).filter(|_| !model.is_empty()) else { return BTreeSet::new() };
        let start = |part: &str| format!("{code}_{model}_gi_{bake}_00_dol_{part}_atlas").to_ascii_lowercase();
        let (color, direction) = (start("00"), start("01"));
        let ids = self.names.iter().filter_map(|name| name.strip_prefix(&color)?.parse::<i32>().ok());
        ids.filter(|id| self.names.contains(&format!("{direction}{id:03}"))).collect()
    }
}

/// `m30` of a map whose name is right
pub fn area_of(map: &str) -> Option<&str> {
    map_code(map).and(map.get(..3))
}

/// `30000000` of `m30_00_00_00`
fn map_code(map: &str) -> Option<String> {
    let parts = [map.get(1..3)?, map.get(4..6)?, map.get(7..9)?, map.get(10..12)?];
    map.starts_with(['m', 'M']).then(|| parts.concat())
}

/// A map piece, with what the light atlas of the map says of it
#[derive(Debug, Clone, PartialEq)]
pub struct Piece {
    pub object: u32,
    pub model: String,
    pub atlas: Option<AtlasPlace>,
}

/// The place of a piece in shared textures
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AtlasPlace {
    pub id: i32,
    /// xy: scales the second UV set, zw: moves it
    pub scale_offset: Vector4,
}

/// The textures of a map piece
#[derive(Debug, Clone, PartialEq)]
pub struct Lightmap {
    /// With the light, and with where it comes from
    pub textures: [String; 2],
    scale_offset: Vector4,
    scale: Vector3,
}

impl Lightmap {
    /// `None` for a piece without any
    pub fn of(area: &AreaLightmaps, map: &str, piece: &Piece) -> Option<Self> {
        let code = map_code(map).filter(|_| !piece.model.is_empty())?;
        let end = piece.atlas.map(|atlas| format!("_atlas{:03}", atlas.id)).unwrap_or_default();
        let textures = ["00", "01"].map(|part| format!("{code}_{}_gi_{BAKE}_00_dol_{part}{end}", piece.model));
        let is_there = textures.iter().all(|name| area.has(name));
        is_there.then(|| Self {
            scale: area.scale(&textures[0]),
            textures,
            scale_offset: piece.atlas.map_or(Vector4::new(1.0, 1.0, 0.0, 0.0), |atlas| atlas.scale_offset),
        })
    }

    /// `textures` are the numbers of its own in the table of textures
    pub fn record(&self, [color, direction]: [u16; 2]) -> LightmapRecord {
        LightmapRecord::new(color, direction, self.scale_offset, self.scale)
    }
}
