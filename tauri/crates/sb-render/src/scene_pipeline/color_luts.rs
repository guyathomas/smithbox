use std::sync::Arc;

use sb_assets::tpf::{headerize, Texture};
use sb_assets::Tpf;
use sb_io::{Error, Result, SoulsFile};

use super::LutFiles;

const SIDE: usize = 16;
const HEIGHT: usize = SIDE * SIDE;
/// Of one row of a table
const ROW: usize = SIDE * 4;
const DDS_HEADER: usize = 128;

/// The tables that grade the colours of the maps of a game. A GPARAM names two of them by their number.
///
/// Each is a cube of 16 colours along each side, kept as 16 slices below each other: red goes across, green down a slice and blue from
/// slice to slice. All tables are side by side in one picture.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ColorLuts {
    /// The area that a table is of, such as `m10_00`, and its number
    entries: Vec<(String, i32)>,
    pixels: Vec<u8>,
}

/// The tables of a map
#[derive(Debug, Clone, Copy)]
pub struct MapLuts<'a> {
    pub luts: &'a Arc<ColorLuts>,
    /// Such as `m10_00`
    pub area: &'a str,
}

impl ColorLuts {
    /// `read` gives a file of the game, or `None` if there is none. `failed` is told of those that can't be read, which are left out.
    /// `None` if there is no table.
    pub fn load(
        files: LutFiles,
        mut read: impl FnMut(&str) -> Result<Option<Vec<u8>>>,
        mut failed: impl FnMut(&str, Error),
    ) -> Option<Self> {
        let mut entries = Vec::new();
        let mut tables = Vec::new();
        for path in (0..100).filter_map(|area| files.path(area)) {
            let tpf = match read(&path).and_then(|bytes| bytes.map(|bytes| Tpf::from_bytes(&bytes)).transpose()) {
                Ok(Some(tpf)) => tpf,
                Ok(None) => continue,
                Err(error) => {
                    failed(&path, error);
                    continue;
                }
            };
            for texture in &tpf.textures {
                match dds(texture) {
                    Ok(bytes) => {
                        if let Some((entry, pixels)) = entry(&texture.name).zip(pixels(&bytes)) {
                            entries.push(entry);
                            tables.push(pixels.to_vec());
                        }
                    }
                    Err(error) => failed(&format!("{path} {}", texture.name), error),
                }
            }
        }
        let rows = (0..HEIGHT).flat_map(|row| tables.iter().map(move |table| &table[row * ROW..][..ROW]));
        let pixels = rows.flatten().copied().collect();
        (!entries.is_empty()).then_some(Self { entries, pixels })
    }

    /// Of the picture, in pixels of RGBA
    pub fn size(&self) -> [u32; 2] {
        [self.entries.len() * SIDE, HEIGHT].map(|length| length as u32)
    }

    pub fn pixels(&self) -> &[u8] {
        &self.pixels
    }

    pub fn entries(&self) -> &[(String, i32)] {
        &self.entries
    }

    /// The place of the table that `area` means by a number: its own, else one of an area that begins alike, as `m60_00` for
    /// `m60_10`, else that of any
    pub fn find(&self, area: &str, id: i32, own_area_only: bool) -> Option<usize> {
        let start = area.get(..3);
        let rank = |owner: &str| match owner {
            _ if owner.eq_ignore_ascii_case(area) => 0,
            _ if start.is_some_and(|start| owner.get(..3).is_some_and(|own| own.eq_ignore_ascii_case(start))) => 1,
            _ => 2,
        };
        let named = self.entries.iter().enumerate().filter(|(_, entry)| id >= 0 && entry.1 == id);
        let ranked = named.map(|(place, (owner, _))| (rank(owner), place));
        ranked.filter(|(rank, _)| *rank == 0 || !own_area_only).min().map(|(_, place)| place)
    }
}

/// Those of Bloodborne are without the header of a DDS file
fn dds(texture: &Texture) -> Result<Arc<[u8]>> {
    if texture.bytes.len() >= 4 && !texture.bytes.starts_with(b"DDS ") {
        return Ok(headerize(texture)?.0);
    }
    Ok(texture.bytes.clone())
}

/// `m10_00_CGrading0005`
fn entry(name: &str) -> Option<(String, i32)> {
    let name = name.to_ascii_lowercase();
    let (area, id) = name.split_once("_cgrading")?;
    let is_number = |text: &str, length| text.len() == length && text.bytes().all(|byte| byte.is_ascii_digit());
    let (map, block) = area.strip_prefix('m')?.split_once('_')?;
    let is_right = is_number(map, 2) && is_number(block, 2) && is_number(id, 4);
    is_right.then(|| Some((area.to_owned(), id.parse().ok()?)))?
}

/// Of a file with the layout above, in RGBA
fn pixels(dds: &[u8]) -> Option<&[u8]> {
    let word = |at: usize| Some(u32::from_le_bytes(*dds.get(at..at + 4)?.first_chunk()?));
    let is_right = dds.starts_with(b"DDS ")
        && [(12, HEIGHT as u32), (16, SIDE as u32), (88, 32), (92, 0xFF)]
            .iter()
            .all(|&(at, value)| word(at) == Some(value));
    dds.get(DDS_HEADER..DDS_HEADER + HEIGHT * ROW).filter(|_| is_right)
}
