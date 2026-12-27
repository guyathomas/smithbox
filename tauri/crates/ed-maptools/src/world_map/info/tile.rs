//! A map information file of Elden Ring (`MapInfoTexTile.cs`): one for each large map, with two pictures of 256 x 256 pixels
//! whose colours are IDs of params.

use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::Arc;

use sb_containers::Bnd4;
use sb_io::{Error, SoulsFile};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::list_files::store::ListFile;

pub const SIZE: usize = 256;
const STRIDE: usize = SIZE * 3;
const PIXEL_BYTES: usize = STRIDE * SIZE;

/// What a pixel says when it has no row.
pub const NONE: u8 = 255;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(rename = "MapInfoLayer")]
pub enum Layer {
    MapPiece,
    MapName,
    Weather,
    Mimicry,
}

impl Layer {
    pub const ALL: [Self; 4] = [Self::MapPiece, Self::MapName, Self::Weather, Self::Mimicry];

    /// Which of the two pictures has it.
    fn slot(self) -> usize {
        usize::from(self == Self::Mimicry)
    }

    /// Which byte of a pixel it is. They are blue, green and red.
    fn channel(self) -> usize {
        match self {
            Self::Weather => 0,
            Self::MapName => 1,
            Self::MapPiece | Self::Mimicry => 2,
        }
    }

    /// The param whose rows the pixels name.
    pub fn param(self, area: &str) -> String {
        let name = match self {
            Self::MapPiece => "MapPieceTexParam",
            Self::MapName => "MapNameTexParam",
            Self::Weather => "WeatherLotTexParam",
            Self::Mimicry => "MimicryEstablishmentTexParam",
        };
        format!("{name}{}", if area == "m61" { "_m61" } else { "" })
    }

    /// The key of its name.
    pub fn title(self) -> &'static str {
        match self {
            Self::MapPiece => "MAP_MapInfo_Layer_MapPiece",
            Self::MapName => "MAP_MapInfo_Layer_MapName",
            Self::Weather => "MAP_MapInfo_Layer_Weather",
            Self::Mimicry => "MAP_MapInfo_Layer_Mimicry",
        }
    }
}

/// One of the pictures. Those of steps that didn't change it are the same in memory.
#[derive(Debug, Clone)]
struct Picture {
    /// The file in the binder, and where in it the pixels are.
    file: usize,
    offset: usize,
    pixels: Arc<Vec<u8>>,
}

#[derive(Debug, Clone)]
pub struct InfoTile {
    /// `m60`, and which large map of it.
    pub area: String,
    pub x: i32,
    pub y: i32,
    /// Another number for other pixels, for as long as the program runs.
    pub stamp: u32,
    binder: Arc<Bnd4>,
    /// Or the key of why the game doesn't use it.
    pictures: [Result<Picture, &'static str>; 2],
}

fn new_stamp() -> u32 {
    static NEXT: AtomicU32 = AtomicU32::new(1);
    NEXT.fetch_add(1, Relaxed)
}

/// `m60_08_10_02` as its area, column and row.
pub fn parse_name(name: &str) -> Option<(String, i32, i32)> {
    let name = name.to_ascii_lowercase();
    let parts: Vec<_> = name.split('_').collect();
    let [area, x, y, "02"] = parts[..] else { return None };
    let number =
        |text: &str| (text.len() == 2 && text.bytes().all(|b| b.is_ascii_digit())).then(|| text.parse().ok())?;
    area.strip_prefix('m').and_then(number)?;
    Some((area.to_owned(), number(x)?, number(y)?))
}

/// Which picture a file of the binder is: named as the tile, or with a number after it.
fn slot_of(tile: &str, file: &str) -> Option<usize> {
    let file = file.rsplit(['\\', '/']).next()?;
    let stem = file.rsplit_once('.').map_or(file, |(stem, _)| stem);
    if stem.eq_ignore_ascii_case(tile) {
        return Some(0);
    }
    let (start, end) = stem.split_at_checked(tile.len())?;
    let slot = match end {
        "_00" => 0,
        "_01" => 1,
        _ => return None,
    };
    start.eq_ignore_ascii_case(tile).then_some(slot)
}

/// Where the pixels are in a bitmap that the game takes.
fn pixels_of(data: &[u8]) -> Option<usize> {
    let number = |at: usize| Some(i32::from_le_bytes(data.get(at..at + 4)?.try_into().ok()?));
    let is_right = data.len() >= 0x36
        && data.starts_with(b"BM")
        && data[0x1C..0x1E] == [24, 0]
        && number(0x1E)? == 0
        && number(0x12)? == SIZE as i32
        && number(0x16)? == SIZE as i32;
    let offset = usize::try_from(number(0x0A)?).ok()?;
    (is_right && offset >= 0x36 && offset + PIXEL_BYTES <= data.len()).then_some(offset)
}

/// The rows of a bitmap begin at the bottom.
fn index(layer: Layer, x: usize, y: usize) -> usize {
    (SIZE - 1 - y) * STRIDE + x * 3 + layer.channel()
}

impl InfoTile {
    pub fn get(&self, layer: Layer, x: usize, y: usize) -> Option<u8> {
        self.picture(layer).ok().map(|pixels| pixels[index(layer, x, y)])
    }

    fn picture(&self, layer: Layer) -> Result<&[u8], &'static str> {
        self.pictures[layer.slot()].as_ref().map(|picture| &picture.pixels[..]).map_err(|error| *error)
    }

    /// The key of why it doesn't have a layer.
    pub fn error(&self, layer: Layer) -> Option<&'static str> {
        self.picture(layer).err()
    }

    pub fn has_errors(&self) -> bool {
        self.pictures.iter().any(Result::is_err)
    }

    /// False when it has this value already.
    pub fn set(&mut self, layer: Layer, x: usize, y: usize, value: u8) -> bool {
        let Ok(picture) = &mut self.pictures[layer.slot()] else { return false };
        let index = index(layer, x, y);
        if picture.pixels[index] == value {
            return false;
        }
        Arc::make_mut(&mut picture.pixels)[index] = value;
        true
    }

    pub fn changed(&mut self) {
        self.stamp = new_stamp();
    }

    /// The values of a layer from the upper left corner, row by row.
    pub fn values(&self, layer: Layer) -> Option<Vec<u8>> {
        let pixels = self.picture(layer).ok()?;
        let at = |i: usize| pixels[index(layer, i % SIZE, i / SIZE)];
        Some((0..SIZE * SIZE).map(at).collect())
    }
}

/// Whether they have the same pixels.
impl PartialEq for InfoTile {
    fn eq(&self, other: &Self) -> bool {
        let is_same = |(a, b): (&Result<Picture, _>, &Result<Picture, _>)| match (a, b) {
            (Ok(a), Ok(b)) => Arc::ptr_eq(&a.pixels, &b.pixels) || a.pixels == b.pixels,
            (a, b) => a.is_err() == b.is_err(),
        };
        self.pictures.iter().zip(&other.pictures).all(is_same)
    }
}

impl ListFile for InfoTile {
    const TEXTS: &'static str = "MAP_MapInfo";

    fn read(name: &str, data: &[u8]) -> sb_io::Result<Self> {
        let unknown = || Error::invalid_data(format!("{name} isn't the name of a map information file."));
        let (area, x, y) = parse_name(name).ok_or_else(unknown)?;
        let binder = Bnd4::from_bytes(data)?;
        let picture = |slot: usize| {
            let is_it = |file: &sb_containers::BinderFile| {
                slot_of(name, file.name.as_deref().unwrap_or_default()) == Some(slot)
            };
            let file = binder.files.iter().position(is_it).ok_or("MAP_MapInfo_Error_No_Slot")?;
            let bytes = &binder.files[file].bytes;
            let offset = pixels_of(bytes).ok_or("MAP_MapInfo_Error_Bad_Bmp")?;
            Ok(Picture { file, offset, pixels: Arc::new(bytes[offset..offset + PIXEL_BYTES].to_vec()) })
        };
        let pictures = [picture(0), picture(1)];
        Ok(Self { area, x, y, stamp: new_stamp(), pictures, binder: Arc::new(binder) })
    }

    fn write(&self) -> sb_io::Result<Vec<u8>> {
        let mut binder = (*self.binder).clone();
        for picture in self.pictures.iter().flatten() {
            let bytes = &mut binder.files[picture.file].bytes;
            bytes[picture.offset..picture.offset + PIXEL_BYTES].copy_from_slice(&picture.pixels);
        }
        binder.to_bytes()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_tell_which_tile_and_picture_it_is() {
        assert_eq!(parse_name("M61_14_08_02"), Some(("m61".into(), 14, 8)));
        for name in ["m60_08_10_00", "m60_8_10_02", "m60_08_10_02_00", "x60_08_10_02", "m6_08_10_02"] {
            assert_eq!(parse_name(name), None, "{name}");
        }
        let slot = |file| slot_of("m60_08_10_02", file);
        assert_eq!(slot(r"N:\a\M60_08_10_02.bmp"), Some(0));
        assert_eq!([slot("m60_08_10_02_00.bmp"), slot("m60_08_10_02_01")], [Some(0), Some(1)]);
        assert_eq!([slot("m60_08_10_02_02.bmp"), slot("m60_08_11_02.bmp"), slot("a")], [None; 3]);
    }
}
