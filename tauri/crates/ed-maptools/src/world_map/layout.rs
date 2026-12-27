//! Where the maps are on the image of the world map (`WorldMapLayout.cs`).

use sb_contract::ProjectType;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// An image of the world map.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum WorldMapSource {
    LandsBetween,
    ShadowOfTheErdtree,
    Limveld,
    Mountaintops,
    Crater,
    RottedWoods,
    Noklateo,
    ForsakenHollows,
}

use WorldMapSource as S;

impl WorldMapSource {
    /// Empty for a game that has no such image.
    pub fn of_game(game: ProjectType) -> &'static [Self] {
        match game {
            ProjectType::ER => &[S::LandsBetween, S::ShadowOfTheErdtree],
            ProjectType::NR => {
                &[S::Limveld, S::Mountaintops, S::Crater, S::RottedWoods, S::Noklateo, S::ForsakenHollows]
            }
            _ => &[],
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            S::LandsBetween => "MAP_MapInfo_Source_Lands_Between",
            S::ShadowOfTheErdtree => "MAP_MapInfo_Source_SotE",
            S::Limveld => "MAP_MapInfo_Source_Limveld",
            S::Mountaintops => "MAP_MapInfo_Source_Limveld_Mountaintops",
            S::Crater => "MAP_MapInfo_Source_Limveld_Crater",
            S::RottedWoods => "MAP_MapInfo_Source_Limveld_Rotted_Woods",
            S::Noklateo => "MAP_MapInfo_Source_Limveld_Noklateo",
            S::ForsakenHollows => "MAP_MapInfo_Source_Forsaken_Hollows",
        }
    }

    /// What the game calls its image.
    pub fn image(self) -> &'static str {
        match self {
            S::LandsBetween | S::Limveld => "M00",
            S::ShadowOfTheErdtree => "M10",
            S::Mountaintops => "M01",
            S::Crater => "M02",
            S::RottedWoods => "M03",
            S::ForsakenHollows => "M04",
            S::Noklateo => "M05",
        }
    }

    pub fn area(self) -> Option<&'static str> {
        match self {
            S::LandsBetween => Some("m60"),
            S::ShadowOfTheErdtree => Some("m61"),
            _ => None,
        }
    }

    /// Which of the variants of Limveld it is.
    fn variant(self) -> Option<char> {
        match self {
            S::LandsBetween | S::ShadowOfTheErdtree => None,
            S::Limveld => Some('0'),
            S::Mountaintops => Some('1'),
            S::Crater => Some('2'),
            S::RottedWoods => Some('3'),
            S::ForsakenHollows => Some('4'),
            S::Noklateo => Some('5'),
        }
    }

    /// Whether a map belongs to this variant.
    pub fn has(self, map: &str) -> bool {
        self.variant().is_none_or(|variant| {
            let mut last = map.chars().rev();
            matches!(last.next(), Some('0'..='2')) && last.next() == Some(variant)
        })
    }
}

/// How large a part of the world a map has. Each is twice as wide as the one before.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, TS)]
#[ts(rename = "WorldMapTileKind")]
pub enum TileKind {
    Small,
    Medium,
    Large,
}

impl TileKind {
    const ALL: [Self; 3] = [Self::Small, Self::Medium, Self::Large];
}

#[derive(Debug, Clone, PartialEq)]
pub struct Tile {
    pub name: String,
    pub kind: TileKind,
    /// Its upper left corner in pixels of the image's finest level.
    pub x: f32,
    pub y: f32,
    pub size: f32,
}

/// Where the maps of one size are. The image has 256 pixels for the smallest.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Grid {
    start_x: f32,
    start_y: f32,
    pub size: f32,
}

impl Grid {
    /// The small map `x`, `y` is in the lower left corner of the image.
    fn new(kind: TileKind, (x, y): (f32, f32)) -> Self {
        let size = 256.0 * (1 << kind as u32) as f32;
        Self { start_x: -x * 256.0, start_y: (y + 1.0) * 256.0 - size, size }
    }

    /// The upper left corner of a map. North is up, so a larger `y` is further up.
    pub fn origin(&self, x: i32, y: i32) -> (f32, f32) {
        (self.start_x + x as f32 * self.size, self.start_y - y as f32 * self.size)
    }
}

/// The grid of the large maps of Elden Ring, each of which has a tile of map information.
pub fn info_grid() -> Grid {
    Grid::new(TileKind::Large, ELDEN_RING)
}

const ELDEN_RING: (f32, f32) = (28.0, 64.0);
const NIGHTREIGN: (f32, f32) = (41.0, 40.0);

/// The maps of a source that the project has.
pub fn tiles(maps: &[&str], source: WorldMapSource) -> Vec<Tile> {
    let tile = |name: &str, grid: Grid, kind, x, y| {
        let (left, top) = grid.origin(x, y);
        Tile { name: name.to_owned(), kind, x: left, y: top, size: grid.size }
    };
    let Some(area) = source.area() else {
        let limveld = maps.iter().filter_map(|name| {
            let (area, x, y, last) = parts(name)?;
            let kind = *TileKind::ALL.get(usize::from(last[1]))?;
            (area == "m60").then(|| tile(name, Grid::new(kind, NIGHTREIGN), kind, x, y))
        });
        return limveld.collect();
    };
    // Columns and rows, for each size
    let ranges = match source {
        S::ShadowOfTheErdtree => [(42..=57, 30..=55), (21..=29, 17..=27), (10..=14, 8..=13)],
        _ => [(32..=59, 30..=63), (16..=29, 15..=31), (8..=14, 7..=15)],
    };
    let mut found = Vec::new();
    for (kind, (columns, rows)) in TileKind::ALL.into_iter().zip(ranges) {
        let grid = Grid::new(kind, ELDEN_RING);
        let first = found.len();
        found.extend(maps.iter().filter_map(|name| {
            let (of, x, y, last) = parts(name)?;
            let is_here = of == area && last == [0, kind as u8] && columns.contains(&x) && rows.contains(&y);
            is_here.then(|| tile(name, grid, kind, x, y))
        }));
        // Column by column from the left, each from above
        found[first..].sort_by(|a: &Tile, b: &Tile| a.x.total_cmp(&b.x).then(a.y.total_cmp(&b.y)));
    }
    found
}

/// `m60_44_50_02` as its area, column and row, and the two last digits.
fn parts(name: &str) -> Option<(&str, i32, i32, [u8; 2])> {
    let mut parts = name.split('_');
    let area = parts.next()?;
    let mut digits = || {
        let bytes = parts.next()?.as_bytes();
        let [a, b] = bytes else { return None };
        (a.is_ascii_digit() && b.is_ascii_digit()).then(|| [a - b'0', b - b'0'])
    };
    let [x, y, last] = [digits()?, digits()?, digits()?];
    let number = |[a, b]: [u8; 2]| i32::from(a) * 10 + i32::from(b);
    parts.next().is_none().then_some((area, number(x), number(y), last))
}
