use sb_contract::{DocId, Project, Result};
use sb_fields::{FieldPath, Value};
use sb_maps::query_core::RandomSource;
use sb_settings::Settings;

use super::copier::{check_alone, links_among, Copier, NamesOf};
use super::ids::IdOptions;
use super::loose::Loose;
use super::places::{home_for, placed_objects, Place};
use super::random::RandomTurn;
use super::step::{Change, MapStep, Placement};
use super::texts;
use crate::entities::Places;
use crate::session::{EntityKind, MapSession};

/// Where copies go, and how they differ from their originals. By default each goes right after its original, and only
/// gets another name.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct DuplicateOptions {
    /// The map that all copies go into. They follow the last object of their class there, at the end of the tree.
    pub map: Option<DocId>,
    /// The node of the file for copies of lights, instead of that of the original.
    pub node: Option<u32>,
    /// After the last object of their class also in the same map.
    pub at_end: bool,
    pub ids: IdOptions,
    pub turn: Option<RandomTurn>,
    /// Copies in another map stay where their originals are in the world.
    pub keep_world: bool,
    /// Makes a selection group of the copies, one in each map.
    pub group: bool,
}

impl DuplicateOptions {
    /// What the user set in the Duplicate tool, for copies in the same map or in another one.
    pub fn from_settings(settings: &Settings, map: Option<DocId>) -> Self {
        let tool = &settings.map_editor;
        Self {
            map,
            node: None,
            at_end: tool.Toolbar_Duplicate_Place_at_List_End && map.is_none(),
            ids: IdOptions::for_duplicates(settings),
            turn: RandomTurn::from_settings(settings),
            keep_world: tool.MapEditor_Keep_World_Position_Across_Maps,
            group: false,
        }
    }
}

/// A step that makes copies.
pub struct Copies {
    pub step: MapStep,
    /// Each original with its copy, in the order they were given. One that is copied several times comes again.
    pub pairs: Vec<(u32, u32)>,
}

impl Copies {
    /// Also gives the copies other values, which `values` makes for an original (`DuplicateAsVariationAction`).
    /// [`described`](MapStep::described) says so in the history.
    #[must_use]
    pub fn with_values(mut self, values: impl Fn(u32) -> Vec<(FieldPath, Value)>) -> Self {
        let mut changes = Vec::new();
        for (original, copy) in &self.pairs {
            let set = |(path, value)| Change::Set { object: *copy, path, value };
            changes.extend(values(*original).into_iter().map(set));
        }
        self.step = self.step.with_more(changes);
        self
    }
}

/// Duplicates objects (`EntDuplicateAction`). Every copy gets a name that nothing in its map has, and is selected then.
/// `None` when none of the objects can be duplicated.
///
/// In Dark Souls II the copies of rows get IDs of their own. The C# leaves them with those of the originals, so that the
/// map can't be saved until the user changes them.
///
/// Copies refer to each other where the originals did. The C# leaves them referring to the originals. A name that an
/// object has of itself stays unless the options say otherwise.
pub fn duplicate(
    project: &Project,
    objects: &[u32],
    options: &DuplicateOptions,
    random: &mut dyn RandomSource,
) -> Result<Option<Copies>> {
    let session: &MapSession = project.parts.get()?;
    let objects = placed_objects(session, objects)?;
    let Some(first) = objects.first() else { return Ok(None) };
    let mut copier = Copier::new(project, NamesOf::Map);
    let mut frames = Vec::new();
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
        let place = (target.id() == map.id() && !options.at_end).then_some(Place::After(*object));
        let copy = copier.copy(target, entity.kind(), Loose::copy_of(project, entity.data())?, place, parent)?;
        if options.keep_world && target.id() != map.id() {
            frames.push((copy, Places::of(project, map).parent_world(*object)?));
        }
    }
    copier.link(&links_among(session, &objects)?, 0)?;
    copier.change_ids(&options.ids)?;
    if let Some(turn) = options.turn {
        copier.change_each(|_, _, copy| turn.apply(copy, random))?;
    }

    let name = match options.map {
        Some(map) => texts::about_map(project, "MAP_History_Duplicate_To_Map", &objects, session.map(map)?)?,
        None => texts::about(project, "MAP_History_Duplicate", &objects)?,
    };
    let copies = copier.ids();
    let groups = if options.group { copier.groups() } else { Vec::new() };
    let step = MapStep::new(session.map_of(*first)?.view(), copier.finish()?, name);
    let pairs = objects.iter().copied().zip(copies.iter().copied()).collect();
    let finish = |step: MapStep| step.with_more(groups).selecting(copies, objects).keeping_references([]);
    Ok(step.map(|step| Copies { step: finish(step).placing(Placement::InWorld(frames)), pairs }))
}
