use sb_contract::{DocId, Project, Result};
use sb_io::Vector3;
use sb_maps::query_core::RandomSource;
use sb_settings::Settings;

use super::copier::{check_alone, links_among, Copier, NamesOf};
use super::duplicate::Copies;
use super::ids::IdOptions;
use super::loose::Loose;
use super::places::{home_for, placed_objects, Place};
use super::random::Scramble;
use super::step::MapStep;
use super::texts;
use crate::session::{EntityKind, MapSession};

/// Where the copies of an object go, which is no copy itself.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Pattern {
    /// All where it is. A [`Scramble`] spreads them.
    Group { count: u32 },
    /// Each farther away from it, along some of the axes.
    Line { count: u32, distance: i32, axes: [bool; 3] },
    /// Around it, the first one on the side of positive X.
    Circle { count: u32, radius: f32 },
    /// Along the sides of a rectangle, on whose corner it is. Each side has this many, but one corner is its own.
    Square { per_side: u32, width: f32, depth: f32 },
}

impl Pattern {
    /// The one that the Replicate tool shows.
    pub fn from_settings(settings: &Settings) -> Self {
        let settings = &settings.map_editor;
        let count = |count: i32| count.max(0) as u32;
        if settings.Replicator_Mode_Square {
            let (width, depth) = (settings.Replicator_Square_Width, settings.Replicator_Square_Depth);
            return Self::Square { per_side: count(settings.Replicator_Square_Size), width, depth };
        }
        if settings.Replicator_Mode_Circle {
            let radius = settings.Replicator_Circle_Radius;
            return Self::Circle { count: count(settings.Replicator_Circle_Size), radius };
        }
        if settings.Replicator_Mode_Line {
            let distance = settings.Replicator_Line_Position_Offset;
            return Self::Line {
                count: count(settings.Replicator_Line_Clone_Amount),
                distance: if settings.Replicator_Line_Offset_Direction_Flipped {
                    distance.wrapping_neg()
                } else {
                    distance
                },
                axes: [
                    settings.Replicator_Line_Position_Offset_Axis_X,
                    settings.Replicator_Line_Position_Offset_Axis_Y,
                    settings.Replicator_Line_Position_Offset_Axis_Z,
                ],
            };
        }
        Self::Group { count: count(settings.Replicator_Group_Clone_Amount) }
    }

    /// How many copies each object gets.
    pub fn count(&self) -> u32 {
        match *self {
            Self::Group { count } | Self::Line { count, .. } | Self::Circle { count, .. } => count,
            Self::Square { per_side, .. } => per_side.saturating_mul(4).saturating_sub(1),
        }
    }

    /// Where the copy with this index goes. Its original is at `from`.
    pub fn position(&self, from: Vector3, index: u32) -> Vector3 {
        let mut to = from;
        match *self {
            Self::Group { .. } => {}
            Self::Line { distance, axes, .. } => {
                let offset = distance.wrapping_mul((index as i32).wrapping_add(1)) as f32;
                let moved = |old: f32, is_on: bool| if is_on { old + offset } else { old };
                to = Vector3::new(moved(from.x, axes[0]), moved(from.y, axes[1]), moved(from.z, axes[2]));
            }
            Self::Circle { count, radius } => {
                let angle = 360.0 / f64::from(count) * f64::from(index) * (std::f64::consts::PI / 180.0);
                to.x += (f64::from(radius) * angle.cos()) as f32;
                to.z += (f64::from(radius) * angle.sin()) as f32;
            }
            Self::Square { per_side, width, depth } => {
                let per_side = per_side.max(1);
                // Each side counts down to its corner. That of the original is left out on the second one
                let next = index.saturating_add(1);
                let (side, left) = match index {
                    index if index < per_side => (0, per_side - index),
                    _ => (next / per_side, per_side - next % per_side),
                };
                let along = |length: f32| length / per_side as f32 * left as f32;
                if side <= 2 {
                    to.x -= if side == 1 { width } else { along(width) };
                }
                if side >= 1 {
                    to.z += if side == 2 { depth } else { along(depth) };
                }
            }
        }
        to
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ReplicateOptions {
    /// The map that all copies go into, at the end. By default each goes right after its original.
    pub map: Option<DocId>,
    /// The node of the file for copies of lights, instead of that of the original.
    pub node: Option<u32>,
    pub pattern: Pattern,
    pub ids: IdOptions,
    /// Moves, turns and scales each copy in its place of the pattern.
    pub scramble: Option<Scramble>,
}

impl ReplicateOptions {
    /// What the user set in the Replicate tool. Copies in a group are always scrambled.
    pub fn from_settings(settings: &Settings) -> Self {
        let tool = &settings.map_editor;
        let is_scrambled = tool.Replicator_Apply_Scramble_Configuration || tool.Replicator_Mode_Group;
        Self {
            map: None,
            node: None,
            pattern: Pattern::from_settings(settings),
            ids: IdOptions::for_replicas(settings),
            scramble: is_scrambled.then(|| Scramble::from_settings(settings)),
        }
    }
}

/// Makes several copies of each object, in a pattern (`EntReplicateAction`). They are selected then. `None` when there
/// is nothing to copy. Parts, regions, generators and event locations take part in the pattern. Other objects stay where
/// they are, but for a scramble.
///
/// With several objects, each has the pattern around itself, and copies of the same round refer to each other where the
/// originals do.
pub fn replicate(
    project: &Project,
    objects: &[u32],
    options: &ReplicateOptions,
    random: &mut dyn RandomSource,
) -> Result<Option<Copies>> {
    let session: &MapSession = project.parts.get()?;
    let objects = placed_objects(session, objects)?;
    let Some(first) = objects.first() else { return Ok(None) };
    let view = session.map_of(*first)?.view();
    let links = links_among(session, &objects)?;
    let mut copier = Copier::new(project, NamesOf::List);
    let mut pairs = Vec::new();
    for _ in 0..options.pattern.count() {
        let round = copier.count();
        for object in &objects {
            let map = session.map_of(*object)?;
            let entity = map.entity(*object)?;
            check_alone(map, *object)?;
            let target = options.map.map_or(Ok(map), |target| session.map(target))?;
            let node = options.node.filter(|_| entity.kind() == EntityKind::Light);
            let parent = match (node, entity.parent()) {
                (None, Some(parent)) if options.map.is_none() => (parent, Place::After(*object)),
                _ => (home_for(project, target, entity.kind(), node)?, Place::End),
            };
            let place = if target.id() == map.id() { Place::After(*object) } else { Place::End };
            let id =
                copier.copy(target, entity.kind(), Loose::copy_of(project, entity.data())?, Some(place), parent)?;
            pairs.push((*object, id));
        }
        copier.link(&links, round)?;
    }
    copier.change_ids(&options.ids)?;
    copier.change_each(|index, kind, copy| {
        if is_in_pattern(kind) {
            let from = copy.transform().position;
            let round = (index / objects.len()) as u32;
            copy.set_position(options.pattern.position(from, round))?;
        }
        options.scramble.map_or(Ok(()), |scramble| scramble.apply_to(copy, random))
    })?;

    let name = texts::about(project, "MAP_History_Replicate", &objects)?;
    let copies = copier.ids();
    let step = MapStep::new(view, copier.finish()?, name);
    Ok(step.map(|step| Copies { step: step.selecting(copies, objects).keeping_references([]), pairs }))
}

fn is_in_pattern(kind: EntityKind) -> bool {
    use EntityKind::{DS2EventLocation, DS2Generator, Part, Region};
    matches!(kind, Part | Region | DS2Generator | DS2EventLocation)
}
