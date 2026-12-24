//! Where the game puts the maps of its world (`MapConnections_ER`, `MapConnections_NR`).

use std::collections::HashMap;

use sb_contract::{Project, ProjectType, Result};
use sb_io::Vector3;
use sb_params::param::{Column, Param};
use sb_project::project_model::ProjectModel;

use super::table::doc;
use crate::entities::{Places, Transform};
use crate::session::MapSession;

/// The numbers in the name of a map: `[10, 0, 0, 0]` for `m10_00_00_00`.
pub type MapNumbers = [u8; 4];

const PARAM: &str = "WorldMapLegacyConvParam";
/// The side of a small tile.
const TILE: f32 = 256.0;

/// `None` for a name of another form.
pub fn map_numbers(name: &str) -> Option<MapNumbers> {
    let numbers: Option<Vec<u8>> = name.trim_start_matches('m').split('_').map(|part| part.parse().ok()).collect();
    numbers?.try_into().ok()
}

pub fn map_name([area, block, region, size]: MapNumbers) -> String {
    format!("m{area:02}_{block:02}_{region:02}_{size:02}")
}

/// The world of the base game or of the expansion.
fn is_world(area: u8) -> bool {
    matches!(area, 60 | 61)
}

/// A point, from the corner of a small tile of the world.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Spot {
    x: u8,
    z: u8,
    offset: Vector3,
}

/// Where the maps are that aren't tiles themselves, such as dungeons.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct WorldTiles {
    spots: HashMap<MapNumbers, Spot>,
}

/// A row that says where a point of one map is in another.
struct Link {
    from: MapNumbers,
    to: MapNumbers,
    from_point: Vector3,
    to_point: Vector3,
    is_base: bool,
}

struct Columns<'a> {
    from: [&'a Column; 3],
    to: [&'a Column; 3],
    from_point: [&'a Column; 3],
    to_point: [&'a Column; 3],
    is_base: &'a Column,
}

impl<'a> Columns<'a> {
    fn of(param: &'a Param) -> Option<Self> {
        let three = |names: [&str; 3]| {
            let [a, b, c] = names.map(|name| param.column(name));
            Some([a?, b?, c?])
        };
        Some(Self {
            from: three(["srcAreaNo", "srcGridXNo", "srcGridZNo"])?,
            to: three(["dstAreaNo", "dstGridXNo", "dstGridZNo"])?,
            from_point: three(["srcPosX", "srcPosY", "srcPosZ"])?,
            to_point: three(["dstPosX", "dstPosY", "dstPosZ"])?,
            is_base: param.column("isBasePoint")?,
        })
    }

    fn link(&self, param: &Param, row: usize) -> Option<Link> {
        let map = |columns: [&Column; 3]| {
            let [area, x, z] = columns
                .map(|column| param.value(row, column).and_then(|value| value.to_i32()).map(|value| value as u8));
            Some([area.ok()?, x.ok()?, z.ok()?, 0])
        };
        let point = |columns: [&Column; 3]| {
            let [x, y, z] = columns.map(|column| param.value(row, column).and_then(|value| value.to_f32()));
            Some(Vector3::new(x.ok()?, y.ok()?, z.ok()?))
        };
        Some(Link {
            from: map(self.from)?,
            to: map(self.to)?,
            from_point: point(self.from_point)?,
            to_point: point(self.to_point)?,
            is_base: param.value(row, self.is_base).ok()?.to_i32().ok()? != 0,
        })
    }
}

impl WorldTiles {
    /// From `WorldMapLegacyConvParam`. `None` when it lacks a field, or for a game without such a world.
    pub fn of(game: ProjectType, param: &Param) -> Option<Self> {
        if !has_world(game) {
            return None;
        }
        let columns = Columns::of(param)?;
        let links: Vec<_> = (0..param.rows().len()).filter_map(|row| columns.link(param, row)).collect();
        let mut spots = HashMap::new();
        for link in links.iter().filter(|link| link.is_base && is_world(link.to[0])) {
            let [_, x, z, _] = link.to;
            if game != ProjectType::ER || is_right(link) {
                spots.entry(link.from).or_insert(Spot { x, z, offset: link.to_point - link.from_point });
            }
        }
        // Maps that are only known by their place in another. One pass finds them all
        for link in links.iter().filter(|link| !is_world(link.to[0])) {
            if let (false, Some(from)) = (spots.contains_key(&link.to), spots.get(&link.from).copied()) {
                let offset = from.offset + link.from_point - link.to_point;
                spots.insert(link.to, Spot { offset, ..from });
            }
        }
        if game == ProjectType::ER {
            add_unlinked(&mut spots);
        }
        Some(Self { spots })
    }

    /// Where the origin of a map is, from the corner of a small tile.
    fn origin(&self, map: MapNumbers, (from_x, from_z): (i32, i32)) -> Option<Vector3> {
        let [area, x, z, size] = map;
        // A sky is where its map is
        let size = if size == 99 { 0 } else { size };
        let (x, z, offset) = if is_world(area) && x > 0 && z > 0 {
            let (factor, middle) = match size % 10 {
                1 => (2, 128.0),
                2 => (4, 384.0),
                _ => (1, 0.0),
            };
            (i32::from(x) * factor, i32::from(z) * factor, Vector3::new(middle, 0.0, middle))
        } else {
            let spot = self.spots.get(&[area, x, z, size])?;
            (spot.x.into(), spot.z.into(), spot.offset)
        };
        Some(offset + Vector3::new(((x - from_x) * 256) as f32, 0.0, ((z - from_z) * 256) as f32))
    }

    /// The nearest of some other maps, and how far a map is from it. The first of several that are as near.
    pub fn nearest<T>(
        &self,
        map: MapNumbers,
        others: impl IntoIterator<Item = (MapNumbers, T)>,
    ) -> Option<(T, Vector3)> {
        let far = self.origin(map, (0, 0))?;
        // From the nearest corner, for the most digits
        let nearest = |value: f32| f64::from(value / TILE).round_ties_even() as i32;
        let corner = (nearest(far.x), nearest(far.z));
        let origin = self.origin(map, corner)?;
        let mut found: Option<(T, Vector3, f32)> = None;
        for (other, value) in others {
            let Some(place) = self.origin(other, corner) else { continue };
            let distance = origin.distance_squared(place);
            if distance < found.as_ref().map_or(f32::INFINITY, |(.., least)| *least) {
                found = Some((value, origin - place, distance));
            }
        }
        found.map(|(value, offset, _)| (value, offset))
    }
}

fn has_world(game: ProjectType) -> bool {
    matches!(game, ProjectType::ER | ProjectType::NR)
}

/// Some maps are linked to several places that don't fit together, and these are the right ones.
fn is_right(link: &Link) -> bool {
    match link.from {
        // Farum Azula: from the Bestial Sanctum, and not from the Forge of the Giants
        [13, 0, 0, 0] => link.to == [60, 51, 43, 0],
        // The Haligtree: from Ordina
        [15, 0, 0, 0] => link.to == [60, 48, 57, 0],
        _ => true,
    }
}

/// Maps of Elden Ring that no row has.
fn add_unlinked(spots: &mut HashMap<MapNumbers, Spot>) {
    // Only loaded from m11_05 and m19_00, so it has the same origin
    if let Some(ashen) = spots.get(&[11, 5, 0, 0]).copied() {
        spots.insert([11, 71, 0, 0], ashen);
    }
    // The origin of m60_00_00_99 is that of m60_10_08_02
    spots.insert([60, 0, 0, 0], Spot { x: 40, z: 32, offset: Vector3::new(384.0, 0.0, 384.0) });
    // The colosseums, which are at the same place in the world as those one sees from outside
    if let Some(leyndell) = spots.get(&[11, 0, 0, 0]).copied() {
        let offset = leyndell.offset + Vector3::new(-359.44, 32.74, -492.72);
        spots.insert([45, 0, 0, 0], Spot { offset, ..leyndell });
    }
    spots.insert([45, 1, 0, 0], Spot { x: 47, z: 42, offset: Vector3::new(-2.34, 150.4, -43.36) });
    spots.insert([45, 2, 0, 0], Spot { x: 42, z: 40, offset: Vector3::new(-24.47, 208.82, -66.69) });
}

/// Where a map belongs beside those that are open: as far from the nearest of them as in the game. `None` when no other
/// is open that has a place in the world, or for a game without one.
pub fn place_in_world(project: &Project, map: &str) -> Result<Option<Transform>> {
    let game = project.parts.get::<ProjectModel>()?.descriptor.project_type;
    let tiles = doc(project, PARAM).filter(|_| has_world(game)).and_then(|doc| WorldTiles::of(game, doc.param()));
    let (Some(tiles), Some(numbers)) = (tiles, map_numbers(map)) else { return Ok(None) };
    let open = project.parts.get::<MapSession>()?.in_file_order(project)?.into_iter();
    let others = open.filter(|other| other.name() != map).filter_map(|open| Some((map_numbers(open.name())?, open)));
    let Some((other, offset)) = tiles.nearest(numbers, others) else { return Ok(None) };
    let root = Places::of(project, other).local_transform(other.root())?;
    Ok(Some(Transform::new(root.position + offset, root.euler())))
}
