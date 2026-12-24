//! Which event flags Elden Ring stores (`ErEventFlagAllocation.cs`).

use std::collections::{HashMap, HashSet};

use sb_containers::ReadOptions;
use sb_contract::{AppError, Result};
use sb_project::vfs::{ProjectFiles, VfsPath};
use sb_settings::settings::Localization;
use sb_settings::Assets;
use serde::Deserialize;

/// So many slots of 1000 flags a save has.
const SLOTS: u32 = 14667;

/// The thousands digits that are stored for a tile of the open world, and for a map with a line of its own.
const TILE_DIGITS: [u32; 7] = [0, 2, 4, 5, 7, 8, 9];
const LINE_DIGITS: [u32; 9] = [0, 1, 2, 3, 4, 5, 7, 8, 9];

/// In the order the game reads them. The first line for a map counts.
const FILES: [&str; 4] = ["legacymap", "openmap", "legacymap_dlc02", "openmap_dlc02"];

/// A flag whose block of 1000 isn't in here is ignored by the game: it always reads as off, and setting it does nothing.
///
/// It is what the game registers when it starts (`CSEventFlagManImp`, eldenring.exe 1405D3B20), from the four lists of the
/// project, so that those of a mod count, and the table of tiles in the program.
#[derive(Debug, Default)]
pub struct EventFlagAllocation {
    lines: Vec<Line>,
    /// The tiles of the expansion that use the slots of a tile of the base game, in the order of the table.
    donors: Vec<(Tile, Tile)>,
    donor_of: HashMap<Tile, Tile>,
    /// Those tiles of the base game. They have no slots of their own.
    excluded: HashSet<Tile>,
    blocks: HashSet<u32>,
}

/// One line of a list: `12,m10_01_00_00,0`.
#[derive(Debug, Clone, Copy)]
struct Line {
    index: u32,
    area: u32,
    block: u32,
    region: u32,
    kind: u32,
}

/// What the digits of a flag of the open world say: `t b xx yy`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Deserialize)]
struct Tile {
    #[serde(rename = "T")]
    world: u32,
    #[serde(rename = "B")]
    kind: u32,
    #[serde(rename = "X")]
    x: u32,
    #[serde(rename = "Y")]
    y: u32,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct TileTable {
    rows: Vec<TileRow>,
}

#[derive(Deserialize)]
struct TileRow {
    #[serde(flatten)]
    tile: Tile,
    #[serde(rename = "Dlc")]
    expansion: Option<Tile>,
}

/// What an event flag is, in the user's language.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EventFlagInfo {
    pub validity: Validity,
    /// Such as `Map m60_43_36_00 (open world tile)`. Empty for no flag.
    pub range: String,
    /// What the game uses flags of that range for, if that is known.
    pub usage: Option<String>,
    /// Why the game doesn't store it, or why 0 is none.
    pub reason: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Validity {
    Stored,
    /// 0 or less, which is no flag.
    None,
    Unallocated,
}

impl EventFlagAllocation {
    /// Reads the lists. Not under the lock of the project.
    pub fn read(files: &ProjectFiles, options: &ReadOptions, words: &Localization) -> Result<Self> {
        let mut texts = Vec::new();
        for name in FILES {
            let path = format!("/event/eventflag/{name}.eventflagalloclist.dcx");
            let missing = || AppError::not_found(words.format("EVENTFLAG_Log_Missing_Alloc_List", &[&path]));
            let bytes = files.fs().try_read(&VfsPath::new(&path)?)?.ok_or_else(missing)?;
            texts.push(String::from_utf8_lossy(&sb_containers::dcx::decompress_with(&bytes, options)?.0).into_owned());
        }
        let table = std::fs::read(Assets::path("EVENTFLAG").join("ER").join("Tile Table.json"))?;
        Self::new(&texts, &table)
    }

    /// From the text of the lists, in the order the game reads them, and the table of tiles.
    pub fn new<T: AsRef<str>>(lists: &[T], tile_table: &[u8]) -> Result<Self> {
        let mut new = Self::default();
        for line in lists.iter().flat_map(|list| list.as_ref().split('\n')) {
            new.lines.extend(Line::parse(line.trim())?);
        }
        for TileRow { tile, expansion } in serde_json::from_slice::<TileTable>(tile_table)?.rows {
            new.excluded.insert(tile);
            if let Some(expansion) = expansion.filter(|expansion| !new.donor_of.contains_key(expansion)) {
                new.donor_of.insert(expansion, tile);
                new.donors.push((expansion, tile));
            }
        }
        new.register();
        Ok(new)
    }

    /// How many blocks of 1000 flags there are.
    pub fn block_count(&self) -> usize {
        self.blocks.len()
    }

    /// Whether the game stores the flag. 0 and less are never stored.
    pub fn is_stored(&self, flag: i64) -> bool {
        u32::try_from(flag).is_ok_and(|flag| flag > 0 && self.blocks.contains(&(flag / 1000)))
    }

    // ---------------------------------------------------------------- What the game registers

    fn register(&mut self) {
        let mut blocks = HashSet::new();
        for digit in 0..10 {
            blocks.insert(digit);
            blocks.extend((6..=9).map(|block| map_block(0, block, digit)));
        }
        blocks.extend((10..=99).map(|block| map_block(0, block, 0)));

        let base = (24..=62).flat_map(|x| (25..=64).map(move |y| (x, y))).chain([(99, 0)]);
        let base = base.map(|(x, y)| Tile { world: 1, kind: 0, x, y });
        let expansion = self.donors.iter().map(|(tile, _)| *tile).filter(|tile| tile.world == 2 && tile.kind == 0);
        for tile in base.chain(expansion) {
            blocks.extend(
                TILE_DIGITS.iter().filter(|digit| self.has_tile(tile, **digit)).map(|digit| tile.block(*digit)),
            );
        }

        for line in &self.lines {
            for digit in LINE_DIGITS {
                if !(50..=88).contains(&line.area) {
                    if self.has_map(line.area, line.block, digit) {
                        blocks.insert(map_block(line.area, line.block, digit));
                    }
                } else if let Some(tile) = line.tile().filter(|tile| self.has_tile(*tile, digit)) {
                    blocks.insert(tile.block(digit));
                }
            }
        }
        self.blocks = blocks;
    }

    fn line(&self, area: u32, block: u32, region: u32, kind: u32) -> Option<u32> {
        let wanted = (area, block, region, kind);
        let line = self.lines.iter().find(|line| (line.area, line.block, line.region, line.kind) == wanted);
        line.map(|line| line.index)
    }

    /// Whether a line leads to slots that the save has.
    fn has_line(line: Option<u32>, digit: u32) -> bool {
        let at = LINE_DIGITS.iter().position(|known| *known == digit);
        line.zip(at).is_some_and(|(line, at)| 11067 + u64::from(line) * 9 + (at as u64) < SLOTS.into())
    }

    /// 1405D4B90
    fn has_map(&self, area: u32, block: u32, digit: u32) -> bool {
        match (area, block) {
            (0, 0 | 6..=9) => true,
            (0, 10..=99) => digit == 0,
            (90..=99, _) => false,
            _ => Self::has_line(self.line(area, block, 0, 0), digit),
        }
    }

    /// 1405D4D80
    fn has_open(&self, Tile { world, kind, x, y }: Tile, digit: u32) -> bool {
        match world {
            1 if kind == 0 && (24..=62).contains(&x) && (25..=64).contains(&y) => TILE_DIGITS.contains(&digit),
            1 => match self.line(60, x, y, kind) {
                None => (kind, x, y) == (0, 99, 0) && TILE_DIGITS.contains(&digit),
                line => Self::has_line(line, digit),
            },
            2 => Self::has_line(self.line(61, x, y, kind), digit),
            _ => false,
        }
    }

    /// 1405D4CC0
    fn has_tile(&self, tile: Tile, digit: u32) -> bool {
        match self.donor_of.get(&tile) {
            Some(donor) => self.has_open(*donor, digit),
            None => !self.excluded.contains(&tile) && self.has_open(tile, digit),
        }
    }

    // ---------------------------------------------------------------- What it is, in words

    pub fn describe(&self, flag: i64, words: &Localization) -> EventFlagInfo {
        let text = |key: &str| words.get(key).to_owned();
        let is_stored = self.is_stored(flag);
        let info = |range: String, usage: Option<String>, reason: String| EventFlagInfo {
            validity: if is_stored { Validity::Stored } else { Validity::Unallocated },
            range,
            usage,
            reason: (!is_stored).then_some(reason),
        };
        let digit = (flag / 1000 % 10) as u32;
        // The digits of the number from this one on, so many of them
        let part = |from: i64, count: i64| (flag / from % count) as u32;
        match flag {
            ..=0 => EventFlagInfo {
                validity: Validity::None,
                range: String::new(),
                usage: None,
                reason: Some(text("EVENTFLAG_Reason_Zero")),
            },
            1..1_000_000 => {
                let reason = match flag / 10_000 * 10_000 {
                    first if flag >= 60_000 => {
                        words.format("EVENTFLAG_Reason_Global_Thousands", &[&first, &(first + 999)])
                    }
                    _ => text("EVENTFLAG_Reason_Global_Gap"),
                };
                info(text("EVENTFLAG_Range_Global"), global_usage(flag).map(text), reason)
            }
            1_000_000..10_000_000 => {
                info(text("EVENTFLAG_Range_Seven_Digit"), None, text("EVENTFLAG_Reason_Seven_Digit"))
            }
            10_000_000..100_000_000 => {
                let (area, block) = (part(1_000_000, 100), part(10_000, 100));
                let map = format!("m{area:02}_{block:02}_00_00");
                let reason = if area >= 90 {
                    text("EVENTFLAG_Reason_Area_9x")
                } else if self.line(area, block, 0, 0).is_none() {
                    words.format("EVENTFLAG_Reason_Legacy_No_Alloc", &[&map])
                } else {
                    words.format("EVENTFLAG_Reason_Legacy_Digit", &[&digit])
                };
                info(words.format("EVENTFLAG_Range_Legacy", &[&map]), Some(text(map_usage(digit))), reason)
            }
            1_000_000_000..3_000_000_000 => {
                let (world, kind) = (part(1_000_000_000, 10), part(100_000_000, 10));
                let tile = Tile { world, kind, x: part(1_000_000, 100), y: part(10_000, 100) };
                let map = format!("m{}_{:02}_{:02}_00", if world == 1 { 60 } else { 61 }, tile.x, tile.y);
                let range = match kind {
                    0 => words.format("EVENTFLAG_Range_Tile", &[&map]),
                    _ => words.format("EVENTFLAG_Range_Tile_Extra", &[&map, &(world * 10 + kind)]),
                };
                let is_common = (world, kind, tile.x, tile.y) == (1, 0, 99, 0);
                let usage = if is_common { "EVENTFLAG_Usage_Open_World_Common" } else { map_usage(digit) };
                let reason = if LINE_DIGITS.iter().any(|digit| self.has_tile(tile, *digit)) {
                    words.format("EVENTFLAG_Reason_Tile_Digit", &[&digit])
                } else if kind != 0 {
                    words.format("EVENTFLAG_Reason_Tile_No_Alloc", &[&map, &kind])
                } else if self.excluded.contains(&tile) {
                    words.format("EVENTFLAG_Reason_Tile_Unused", &[&map])
                } else {
                    words.format("EVENTFLAG_Reason_Tile_Outside", &[&map])
                };
                info(range, Some(text(usage)), reason)
            }
            _ => info(text("EVENTFLAG_Range_Other"), None, text("EVENTFLAG_Reason_Other")),
        }
    }
}

impl EventFlagInfo {
    /// `Map m60_43_36_00 (open world tile) · item pickups`. None for no flag.
    pub fn summary(&self, words: &Localization) -> Option<String> {
        let text = match &self.usage {
            Some(usage) => format!("{} · {usage}", self.range),
            None => self.range.clone(),
        };
        match self.validity {
            Validity::None => None,
            Validity::Stored => Some(text),
            Validity::Unallocated => Some(words.format("EVENTFLAG_Summary_Unallocated", &[&text])),
        }
    }

    /// Whether it is stored, its range, what that is for, and why it isn't stored.
    pub fn tooltip(&self, words: &Localization) -> String {
        let first = match self.validity {
            Validity::None => return self.reason.clone().unwrap_or_default(),
            Validity::Stored => "EVENTFLAG_Tooltip_Valid",
            Validity::Unallocated => "EVENTFLAG_Tooltip_Unallocated",
        };
        let mut lines = vec![words.get(first).to_owned(), words.format("EVENTFLAG_Tooltip_Range", &[&self.range])];
        lines.extend(self.usage.as_ref().map(|usage| words.format("EVENTFLAG_Tooltip_Usage", &[usage])));
        lines.extend(self.reason.clone());
        lines.join("\n")
    }
}

impl Line {
    /// None for a line that says something else. The C# program gives up all of the lists for a number that is too great.
    fn parse(line: &str) -> Result<Option<Self>> {
        let digits = |text: &str| !text.is_empty() && text.bytes().all(|digit| digit.is_ascii_digit());
        let fields: Vec<_> = line.split(',').collect();
        let [index, map, kind] = fields[..] else { return Ok(None) };
        let map: Vec<_> = map.strip_prefix('m').unwrap_or_default().split('_').collect();
        if !digits(index) || !digits(kind) || map.len() != 4 || !map.iter().all(|part| part.len() == 2 && digits(part))
        {
            return Ok(None);
        }
        let number = |text: &str| {
            let number =
                text.parse::<i32>().map_err(|_| AppError::invalid(format!("{line} has a number that is too great")));
            number.map(|number| number as u32)
        };
        let (area, block, region) = (number(map[0])?, number(map[1])?, number(map[2])?);
        Ok(Some(Self { index: number(index)?, area, block, region, kind: number(kind)? }))
    }

    /// The tile of the open world that it is for.
    fn tile(&self) -> Option<Tile> {
        let world = match self.area {
            60 | 80 => 1,
            61 => 2,
            _ => return None,
        };
        Some(Tile { world, kind: self.kind, x: self.block, y: self.region })
    }
}

impl Tile {
    fn block(self, digit: u32) -> u32 {
        // As in C#, where a number that is too great for this wraps around
        let kind = self.world.wrapping_mul(10).wrapping_add(self.kind);
        ((kind.wrapping_mul(100).wrapping_add(self.x)).wrapping_mul(100).wrapping_add(self.y))
            .wrapping_mul(10)
            .wrapping_add(digit)
    }
}

fn map_block(area: u32, block: u32, digit: u32) -> u32 {
    (area * 100 + block) * 10 + digit
}

fn global_usage(flag: i64) -> Option<&'static str> {
    Some(match flag {
        0..=999 => "EVENTFLAG_Usage_Global_Story",
        1000..=2999 => "EVENTFLAG_Usage_Global_System",
        3000..=4999 => "EVENTFLAG_Usage_Global_Quests",
        6000..=6999 => "EVENTFLAG_Usage_Global_Constants",
        7000..=7999 => "EVENTFLAG_Usage_Global_World",
        9000..=9999 => "EVENTFLAG_Usage_Global_Bosses",
        60000..=60999 => "EVENTFLAG_Usage_Global_Key_Items",
        61000..=61999 => "EVENTFLAG_Usage_Global_Emevd",
        62000..=62999 => "EVENTFLAG_Usage_Global_Map_Display",
        63000..=63999 => "EVENTFLAG_Usage_Global_Map_Fragments",
        65000..=65999 => "EVENTFLAG_Usage_Global_Tears",
        66000..=66999 => "EVENTFLAG_Usage_Global_Pots",
        67000..=68999 => "EVENTFLAG_Usage_Global_Cookbooks",
        69000..=69999 => "EVENTFLAG_Usage_Global_Shop_Stock",
        71000..=76999 => "EVENTFLAG_Usage_Global_Graces",
        78000..=78999 => "EVENTFLAG_Usage_Global_Map_Points",
        82000..=82999 => "EVENTFLAG_Usage_Global_Map_Layers",
        100_000..=999_999 => "EVENTFLAG_Usage_Global_Items",
        _ => return None,
    })
}

fn map_usage(digit: u32) -> &'static str {
    match digit {
        0 => "EVENTFLAG_Usage_Map_0",
        2 => "EVENTFLAG_Usage_Map_2",
        7 => "EVENTFLAG_Usage_Map_7",
        8 => "EVENTFLAG_Usage_Map_8",
        9 => "EVENTFLAG_Usage_Map_9",
        _ => "EVENTFLAG_Usage_Map_Rare",
    }
}
