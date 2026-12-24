//! The connect collisions of Elden Ring as the game reads them (`ConnectCollisions`): which map each one names, how many a
//! map can have, and what their values mean.

use std::collections::{BTreeSet, HashSet};

use sb_contract::{AppError, Project, Result};
use sb_io::Vector3;
use sb_msb::er::parts::{Collision, ConnectCollision, Part, PartData};
use sb_settings::Localization;

use super::tiles::{map_name, map_numbers, MapNumbers};
use crate::actions::{create, new_object, set_fields, Added, MapStep};
use crate::session::{EntityData, EntityKind, MapSession, NewValue, OpenMap};

/// The game has places for this many maps that a map connects to, and doesn't check the number.
pub const MAX_TARGETS: usize = 16;
/// The load of a map stops when its connects lead to more other areas.
pub const MAX_FOREIGN_AREAS: usize = 4;
/// The load levels of the open world that the game looks up. 0 means 20.
pub const LOAD_LEVELS: [u8; 5] = [0, 5, 10, 20, 30];
/// The conditions on the state of the world that the game tests. 255 is none.
pub const WORLD_STATES: [u8; 6] = [0, 10, 30, 11, 12, 255];
/// A collision that is farther from another, in metres, isn't offered to connect back.
pub const MAX_GAP: f32 = 5.0;

/// How far a connect can be from its collision and still count as being there.
const SAME: f32 = 0.001;
/// Thin boxes count as this thick.
const LEAST_EXTENT: f32 = 0.1;
const NONE: u8 = 0xFF;

/// The areas that have load levels.
pub fn is_open_world(area: u8) -> bool {
    (50..=88).contains(&area)
}

/// The map that a connect names. `None` when it names none.
pub fn target_name(map: MapNumbers) -> Option<String> {
    let is_set = |number: u8| number < 0x80;
    // The game takes 255 for 0
    is_set(map[0]).then(|| map_name(map.map(|number| if is_set(number) { number } else { 0 })))
}

/// Whether a connect names a map. With `wildcards`, as in Dark Souls and Dark Souls III, a 255 stands for any number:
/// there `12_00_*_*` is both `m12_00_00_00` and `m12_00_00_01`.
pub fn names_map(target: MapNumbers, map: &str, wildcards: bool) -> bool {
    if !wildcards {
        return target_name(target).is_some_and(|name| name.eq_ignore_ascii_case(map));
    }
    let mut parts = map.trim_start_matches(['m', 'M']).split('_').map(str::parse::<u8>);
    target.into_iter().all(|number| parts.next().is_some_and(|part| number == NONE || part == Ok(number)))
}

/// The numbers of a map as the maps of the game have them in their connects: with 255 instead of a 0 at the end. `None`
/// for a name of another form.
pub fn numbers_for(map: &str) -> Option<MapNumbers> {
    let [area, block, region, size] = map_numbers(map.trim())?;
    Some([area, block, region, if size == 0 { NONE } else { size }])
}

/// 10 for `m10_00_00_00`.
fn area_of(map: &str) -> Option<u8> {
    map.get(1..3)?.parse().ok()
}

/// The load level that the game uses.
pub fn load_level(connect: &ConnectCollision) -> u8 {
    if connect.unk_t08 == 0 {
        20
    } else {
        connect.unk_t08
    }
}

/// Whether the state of the world can ever let a connect work.
pub fn can_be_active(connect: &ConnectCollision) -> bool {
    connect.unk_t0b || !matches!(connect.unk_t0a, 11 | 12)
}

/// How many groups of its target a connect shows.
pub fn group_count(connect: &ConnectCollision) -> u32 {
    let groups = &connect.display_group_struct;
    let mut bits = groups.disp_groups;
    if let Ok(own @ 0..256) = usize::try_from(groups.condition) {
        bits[own / 32] |= 1 << (own % 32);
    }
    bits.iter().map(|bits| bits.count_ones()).sum()
}

/// The connects of a map. None in another game than Elden Ring.
pub fn connects(map: &OpenMap) -> impl Iterator<Item = (u32, &Part, &ConnectCollision)> {
    map.of_kind(EntityKind::Part).filter_map(|(id, _)| connect(map, id).map(|(part, connect)| (id, part, connect)))
}

/// Those that belong to a collision, by its name.
pub fn connects_of<'a>(
    map: &'a OpenMap,
    collision: &'a str,
) -> impl Iterator<Item = (u32, &'a Part, &'a ConnectCollision)> {
    connects(map).filter(move |(.., connect)| connect.collision_name.as_deref() == Some(collision))
}

fn part(map: &OpenMap, id: u32) -> Option<&Part> {
    map.entity(id).ok()?.data().downcast_ref()
}

fn connect(map: &OpenMap, id: u32) -> Option<(&Part, &ConnectCollision)> {
    let part = part(map, id)?;
    match &part.data {
        PartData::ConnectCollision(connect) => Some((part, connect)),
        _ => None,
    }
}

fn collision(map: &OpenMap, id: u32) -> Option<(&Part, &Collision)> {
    let part = part(map, id)?;
    match &part.data {
        PartData::Collision(collision) => Some((part, collision)),
        _ => None,
    }
}

fn no_collision() -> AppError {
    AppError::invalid("The object isn't a collision of a map of Elden Ring")
}

/// The other maps that the connects of a map lead to, as the game counts them when it loads the map.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Targets {
    pub maps: HashSet<String>,
    /// Those of them that aren't the map's own.
    pub areas: BTreeSet<u8>,
}

impl Targets {
    /// `except` leaves one connect out, such as the one that gets another target.
    pub fn of(map: &OpenMap, except: Option<u32>) -> Self {
        let own_area = area_of(map.name());
        let mut targets = Self::default();
        for (_, _, connect) in connects(map).filter(|(id, ..)| Some(*id) != except) {
            let Some(name) = target_name(connect.map_id).filter(|name| name != map.name()) else { continue };
            targets.maps.insert(name);
            let area = connect.map_id[0];
            if Some(area) != own_area {
                targets.areas.insert(area);
            }
        }
        targets
    }
}

/// Why a map can't get a new connect to another, for the user. `None` when it can.
pub fn problem_with(map: &OpenMap, target: &str, words: &Localization) -> Option<String> {
    let Some(numbers) = numbers_for(target) else {
        return Some(words.format("MAP_ConnectCollision_Create_Bad_Map", &[&target]));
    };
    let name = target_name(numbers).unwrap_or_default();
    if name == map.name() {
        return Some(words.get("MAP_ConnectCollision_Create_Own_Map").to_owned());
    }
    let used = Targets::of(map, None);
    if !used.maps.contains(&name) && used.maps.len() >= MAX_TARGETS {
        return Some(words.format("MAP_ConnectCollision_Create_Too_Many_Targets", &[&MAX_TARGETS]));
    }
    let area = numbers[0];
    if Some(area) != area_of(map.name()) && !used.areas.contains(&area) && used.areas.len() >= MAX_FOREIGN_AREAS {
        return Some(words.format("MAP_ConnectCollision_Create_Too_Many_Areas", &[&MAX_FOREIGN_AREAS]));
    }
    None
}

/// Adds a connect to a collision, beside it (`ConnectCollisions.Prepare`). It has the model, the place and the groups of
/// the collision, and else what those of the game have: no state of the world, and no groups of the target yet.
pub fn create_connect(project: &Project, collision_id: u32, target: &str) -> Result<Option<Added>> {
    let map = project.parts.get::<MapSession>()?.map_of(collision_id)?;
    let (of, collision) = collision(map, collision_id).ok_or_else(no_collision)?;
    if let Some(problem) = problem_with(map, target, &project.shared.get::<Localization>()) {
        return Err(AppError::refused(problem));
    }
    let mut object = new_object(map, EntityKind::Part, "ConnectCollision")?;
    let new = || AppError::internal("A new connect collision isn't one");
    let mut part: Part = object.data.downcast_ref::<Part>().ok_or_else(new)?.clone();
    let PartData::ConnectCollision(connect) = &mut part.data else { return Err(new()) };
    connect.collision_name = Some(of.name.clone());
    connect.map_id = numbers_for(target).unwrap_or_default();
    connect.display_data_struct = collision.display_data_struct.clone();
    connect.unk_t0a = NONE;
    connect.tile_load_config.map_id = [NONE; 4];
    connect.tile_load_config.tile_load_config_unk0c = -1;
    connect.tile_load_config.culling_height_behavior = -1;
    connect.display_group_struct.condition = -1;
    connect.display_group_struct.unk26 = -1;
    part.model_name.clone_from(&of.model_name);
    (part.position, part.rotation, part.scale) = (of.position, of.rotation, of.scale);
    object.data = EntityData::entry(part);
    let parent = map.entity(collision_id)?.parent().unwrap_or(map.root());
    create(project, map.id(), object, Vec::new(), Some(parent), None)
}

/// Whether a connect has the model and the place of its collision, as all of those in the game do.
pub fn fits(connect: &Part, collision: &Part) -> bool {
    let model = |part: &Part| part.model_name.clone().unwrap_or_default();
    let is_same = |a: Vector3, b: Vector3| a.distance(b) < SAME;
    model(connect).eq_ignore_ascii_case(&model(collision))
        && is_same(connect.position, collision.position)
        && is_same(connect.rotation, collision.rotation)
        && is_same(connect.scale, collision.scale)
}

/// Gives connects the model and the place of their collision (`MatchCollision`). `None` when they have them.
pub fn fit_to_collision(project: &Project, connect_ids: &[u32], collision_id: u32) -> Result<Option<MapStep>> {
    let session = project.parts.get::<MapSession>()?;
    let (of, _) = collision(session.map_of(collision_id)?, collision_id).ok_or_else(no_collision)?;
    let mut values = Vec::new();
    for id in connect_ids {
        if connect(session.map_of(*id)?, *id).is_none() {
            return Err(AppError::invalid("The object isn't a connect collision"));
        }
        let model = of.model_name.as_deref().map_or(sb_fields::Value::Null, Into::into);
        let new = [
            ("ModelName", model),
            ("Position", of.position.into()),
            ("Rotation", of.rotation.into()),
            ("Scale", of.scale.into()),
        ];
        for (field, value) in new {
            values.push(NewValue { object: *id, path: field.parse()?, value });
        }
    }
    set_fields(project, values)
}

/// The corners of a box around a collision, in the world. The renderer knows it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Bounds {
    pub min: Vector3,
    pub max: Vector3,
}

impl Bounds {
    /// How far apart two boxes are. 0 when they touch.
    fn gap(self, other: Self) -> f32 {
        (self.min - other.max).max(other.min - self.max).max(Vector3::ZERO).length()
    }

    /// How much of the smaller box is in the other, from 0 to 1.
    fn overlap(self, other: Self) -> f32 {
        let volume = |size: Vector3| {
            let size = size.max(Vector3::splat(LEAST_EXTENT));
            size.x * size.y * size.z
        };
        let shared = self.max.min(other.max) - self.min.max(other.min);
        if shared.x < 0.0 || shared.y < 0.0 || shared.z < 0.0 {
            return 0.0;
        }
        let smaller = volume(self.max - self.min).min(volume(other.max - other.min));
        (volume(shared) / smaller).min(1.0)
    }
}

/// A collision that could connect back to the map a connect comes from.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WayBack {
    pub collision: u32,
    /// In metres. 0 when the boxes touch.
    pub gap: f32,
    /// How much of the smaller box is in the other, from 0 to 1.
    pub overlap: f32,
    /// It has a connect to the map already.
    pub is_linked: bool,
}

/// The collisions of a connect's target that are nearest to its own collision, at most `max`: first those that share the
/// most of their boxes, then by the gap (`ReciprocalCandidates`). `bounds` gives the box of a collision, or `None` when
/// its mesh isn't loaded; without it one can't say where a collision is, as most have the origin as their place.
pub fn ways_back(
    from: &OpenMap,
    from_bounds: Bounds,
    target: &OpenMap,
    max: usize,
    bounds: impl Fn(u32) -> Option<Bounds>,
) -> Vec<WayBack> {
    let way_back = |(id, _)| {
        let (part, _) = collision(target, id)?;
        let bounds = bounds(id)?;
        let gap = from_bounds.gap(bounds);
        let leads_back =
            |connect: &ConnectCollision| target_name(connect.map_id).is_some_and(|name| name == from.name());
        (gap <= MAX_GAP).then(|| WayBack {
            collision: id,
            gap,
            overlap: from_bounds.overlap(bounds),
            is_linked: connects_of(target, &part.name).any(|(.., connect)| leads_back(connect)),
        })
    };
    let mut found: Vec<_> = target.of_kind(EntityKind::Part).filter_map(way_back).collect();
    found.sort_by(|a, b| b.overlap.total_cmp(&a.overlap).then(a.gap.total_cmp(&b.gap)));
    found.truncate(max);
    found
}
