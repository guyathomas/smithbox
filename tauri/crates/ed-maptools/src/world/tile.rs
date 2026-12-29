//! MAPINFOTEXBND has two independently optional images. Keep the original binder,
//! including every BMP header, row order, trailing bytes and ignored file.
use sb_containers::{read_file_with, Bnd4, DcxType, ReadOptions};
use sb_contract::{AppError, Result};
use sb_io::SoulsFile;
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use ts_rs::TS;

pub(super) const SIDE: i32 = 256;
const LEN: usize = 3 * 256 * 256;
pub(super) type Slot = Arc<[u8]>;
pub(super) type Images = [Option<Slot>; 2];

#[derive(Clone, Copy, Deserialize, Serialize, Debug, PartialEq, Eq, TS)]
pub(super) enum Layer {
    MapPiece,
    MapName,
    Weather,
    Mimicry,
}

impl Layer {
    pub const ALL: [Self; 4] = [Self::MapPiece, Self::MapName, Self::Weather, Self::Mimicry];

    pub fn slot(self) -> usize {
        usize::from(self == Self::Mimicry)
    }
    pub fn index(self, x: usize, y: usize) -> usize {
        let byte = match self {
            Self::MapPiece | Self::Mimicry => 2,
            Self::MapName => 1,
            Self::Weather => 0,
        };
        ((255 - y) * 256 + x) * 3 + byte
    }

    pub fn param(self, area: u8) -> String {
        let table = match self {
            Self::MapPiece => "MapPieceTexParam",
            Self::MapName => "MapNameTexParam",
            Self::Weather => "WeatherLotTexParam",
            Self::Mimicry => "MimicryEstablishmentTexParam",
        };
        if area == 61 {
            format!("{table}_m61")
        } else {
            table.to_owned()
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Key {
    pub area: u8,
    pub x: i32,
    pub y: i32,
}

impl Key {
    pub fn parse(name: &str) -> Option<Self> {
        let (area, x, y, variant) = super::layout::parse(name)?;
        (variant == 2).then_some(Self { area, x, y })
    }
    pub fn split(area: u8, x: i32, y: i32) -> (Self, usize, usize) {
        let key = Self { area, x: x.div_euclid(SIDE), y: -y.div_euclid(SIDE) };
        (key, x.rem_euclid(SIDE) as usize, y.rem_euclid(SIDE) as usize)
    }
}

pub(super) struct Template {
    binder: Bnd4,
    pub compression: DcxType,
    offsets: [Option<(usize, usize)>; 2],
    pub errors: [Option<&'static str>; 2],
}

fn slot(name: &str, file: &str) -> Option<usize> {
    let file = file.rsplit(['\\', '/']).next()?;
    let stem = file.rsplit_once('.').map_or(file, |(s, _)| s);
    if !stem.get(..name.len())?.eq_ignore_ascii_case(name) {
        return None;
    }
    match &stem[name.len()..] {
        "" | "_00" => Some(0),
        "_01" => Some(1),
        _ => None,
    }
}

fn pixels(bytes: &[u8]) -> Option<usize> {
    if bytes.len() < 0x36 || !bytes.starts_with(b"BM") {
        return None;
    }
    let integer = |i: usize| i32::from_le_bytes(bytes[i..i + 4].try_into().unwrap());
    let start = usize::try_from(integer(10)).ok()?;
    (integer(18) == SIDE
        && integer(22) == SIDE
        && bytes[28..30] == [24, 0]
        && integer(30) == 0
        && start >= 0x36
        && start.checked_add(LEN)? <= bytes.len())
    .then_some(start)
}

impl Template {
    pub fn read(name: &str, data: &[u8], options: &ReadOptions) -> Result<(Self, Images)> {
        let (binder, compression) = read_file_with::<Bnd4>(data, options)?;
        let mut offsets = [None; 2];
        let mut errors = [Some("MAP_MapInfo_Error_No_Slot"); 2];
        let mut images = [None, None];
        let mut seen = [false; 2];
        for (i, file) in binder.files.iter().enumerate() {
            let Some(s) = file.name.as_deref().and_then(|file| slot(name, file)) else { continue };
            if std::mem::replace(&mut seen[s], true) {
                continue;
            }
            if let Some(offset) = pixels(&file.bytes) {
                offsets[s] = Some((i, offset));
                images[s] = Some(Arc::from(&file.bytes[offset..offset + LEN]));
                errors[s] = None;
            } else {
                errors[s] = Some("MAP_MapInfo_Error_Bad_Bmp");
            }
        }
        Ok((Self { binder, compression, offsets, errors }, images))
    }
    /// Patch only slots edited since this document's previous save. Resolve each slot again
    /// in the current binder so reordered files and unrelated edits keep their disk contents.
    pub fn merge(
        &self,
        name: &str,
        original: &Self,
        saved: &Images,
        edited: &Images,
        mut disk: Images,
    ) -> Result<Vec<u8>> {
        for i in 0..disk.len() {
            if saved[i] == edited[i] {
                continue;
            }
            let conflict = || {
                AppError::conflict(format!(
                "The map information bitmap {name} (slot {i}) changed on disk. Reload the tile before editing it again."
            ))
            };
            let (old, _) = original.offsets[i].ok_or_else(conflict)?;
            let (new, _) = self.offsets[i].ok_or_else(conflict)?;
            let previous = &original.binder.files[old];
            let current = &self.binder.files[new];
            if previous.id != current.id || previous.name != current.name || disk[i] != saved[i] {
                return Err(conflict());
            }
            disk[i] = edited[i].clone();
        }
        self.write(&disk)
    }

    fn write(&self, images: &Images) -> Result<Vec<u8>> {
        let mut binder = self.binder.clone();
        for (slot, offset) in images.iter().zip(self.offsets) {
            match (slot, offset) {
                (None, None) => (),
                (Some(bytes), Some((i, start))) if bytes.len() == LEN => {
                    binder.files[i].bytes[start..start + LEN].copy_from_slice(bytes)
                }
                _ => return Err(AppError::invalid("Map information image changed size")),
            }
        }
        Ok(binder.to_bytes()?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const BEFORE: &[u8] = include_bytes!("../../tests/fixtures/world/tile.before");
    const AFTER: &[u8] = include_bytes!("../../tests/fixtures/world/tile.after");
    const NAME: &str = "m60_08_10_02";

    #[derive(Deserialize)]
    struct Pixel {
        layer: Layer,
        x: usize,
        y: usize,
        value: u8,
    }

    #[test]
    fn original_loader_reads_and_replaces_four_channels() {
        let (template, mut images) = Template::read(NAME, BEFORE, &ReadOptions::default()).unwrap();
        let pixels: Vec<Pixel> = serde_json::from_str(include_str!("../../tests/fixtures/world/pixels.json")).unwrap();
        assert_eq!(pixels.len(), 4);
        for p in pixels {
            let bytes = Arc::make_mut(images[p.layer.slot()].as_mut().unwrap());
            let index = p.layer.index(p.x, p.y);
            assert_eq!(bytes[index], p.value);
            bytes[index] = 250;
        }
        let (after, compression) = read_file_with::<Bnd4>(AFTER, &ReadOptions::default()).unwrap();
        assert_eq!(compression, template.compression);
        assert!(template.write(&images).unwrap() == after.to_bytes().unwrap());
    }

    #[test]
    fn first_slot_wins_even_if_invalid() {
        let (mut binder, _) = read_file_with::<Bnd4>(BEFORE, &ReadOptions::default()).unwrap();
        let mut first = binder.files[2].clone();
        first.name = Some(format!("{NAME}_00.bmp"));
        first.bytes[22..26].copy_from_slice(&(-256i32).to_le_bytes());
        binder.files.insert(0, first);
        let data = binder.to_bytes().unwrap();
        let (template, images) = Template::read(NAME, &data, &ReadOptions::default()).unwrap();
        assert!(images[0].is_none() && images[1].is_some());
        assert_eq!(template.errors, [Some("MAP_MapInfo_Error_Bad_Bmp"), None]);
        assert!(template.write(&images).unwrap() == data);
        assert!(slot(NAME, "💡💡💡💡.bmp").is_none());
    }

    #[test]
    fn south_is_positive_and_north_is_a_higher_tile() {
        let (key, x, y) = Key::split(60, 8 * 256, -9 * 256 - 1);
        assert_eq!((key, x, y), (Key::parse(NAME).unwrap(), 0, 255));
        assert_eq!(Key::split(60, -1, 0).1, 255);
    }

    #[test]
    fn both_areas_and_broken_slots_keep_their_bytes() {
        let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/world_map");
        let cases: serde_json::Value =
            serde_json::from_slice(&std::fs::read(folder.join("cases.json")).unwrap()).unwrap();
        for name in ["m60_08_10_02", "m60_09_10_02", "m60_08_11_02", "m60_09_11_02", "m61_11_09_02"] {
            let data = std::fs::read(folder.join(format!("{name}.mapinfotexbnd"))).unwrap();
            let (template, images) = Template::read(name, &data, &ReadOptions::default()).unwrap();
            assert!(template.write(&images).unwrap() == data, "{name}");
            for case in cases["pixels"].as_array().unwrap().iter().filter(|case| case["name"] == name) {
                let (x, y) = (case["x"].as_u64().unwrap() as usize, case["y"].as_u64().unwrap() as usize);
                let values = Layer::ALL.map(|layer| images[layer.slot()].as_ref().map(|p| p[layer.index(x, y)]));
                assert_eq!(serde_json::json!(values), case["values"], "{name}");
            }
        }
    }
}
