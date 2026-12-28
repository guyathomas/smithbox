use super::{
    fields::{self, EditSet, Loaded, Mode, Pair, Part},
    Stamp, State,
};
use ed_map::{
    entities::{Places, Role},
    scene,
    session::{EntityKind, MapSession},
};
use indexmap::IndexMap;
use sb_contract::{DocId, Project, ProjectType, Result};
use sb_viewport::{BoundingBox, DrawGroups};
use std::collections::{HashMap, HashSet};

pub(super) struct Item<'a> {
    pub id: u32,
    pub map: DocId,
    pub name: String,
    pub part: Part<'a>,
    pub owner: u32,
    pub bounds: BoundingBox,
    pub stored: Pair,
    pub loaded: Option<Loaded>,
}
impl Item<'_> {
    pub fn collision(&self) -> bool {
        self.part.role == Some(Role::Collision)
    }
    pub fn connects(&self) -> bool {
        self.part.role == Some(Role::ConnectCollision)
    }
}

pub(super) struct Board<'a> {
    pub game: ProjectType,
    pub maps: IndexMap<DocId, String>,
    pub items: IndexMap<u32, Item<'a>>,
    pub stamp: Stamp,
    pub width: usize,
}

pub(super) struct Target {
    pub id: u32,
    pub owner: u32,
    pub pair: Pair,
}

impl<'a> Board<'a> {
    pub fn read(p: &'a Project, state: &State, stamp: Stamp) -> Result<Self> {
        let game = super::game(p)?;
        let maps = p.parts.get::<MapSession>()?.maps().iter().filter(|m| m.view() == stamp.view);
        let mut info = IndexMap::new();
        let mut items = IndexMap::new();
        let displayed: HashMap<_, _> = scene::object_models(p, stamp.view, &[])
            .unwrap_or_default()
            .into_iter()
            .filter_map(|m| m.bounds.filter(|b| b.min != b.max).map(|b| (m.object, b)))
            .collect();
        for map in maps {
            info.insert(map.id(), map.name().into());
            let places = Places::of(p, map);
            for (id, _) in map.of_kind(EntityKind::Part) {
                let Some(part) = Part::get(map, id) else { continue };
                let owner = scene::group_owner(map, id);
                let stored = part.pair(EditSet::Main);
                let loaded = part.resolve(&stored, state.mode);
                if loaded.is_none() && owner == id && part.connect().is_none() && !part.has("NvmGroups") {
                    continue;
                }
                let bounds = displayed.get(&id).copied().unwrap_or_else(|| {
                    let point = places.world_matrix(id).map(|m| m.translation()).unwrap_or_default();
                    BoundingBox::new(point, point)
                });
                items.insert(
                    id,
                    Item { id, map: map.id(), name: map.name_of(id).into_owned(), owner, part, bounds, stored, loaded },
                );
            }
        }
        Ok(Self { game, maps: info, items, stamp, width: fields::width(game) })
    }

    pub fn render(&self, item: &Item) -> Option<&Loaded> {
        self.items.get(&item.owner)?.loaded.as_ref()
    }

    pub fn groups(&self, item: &Item) -> Option<DrawGroups> {
        let loaded = self.render(item)?;
        Some(DrawGroups {
            groups: Some(loaded.draw.clone()),
            map: Some(item.map.0),
            is_character: item.part.role.is_some_and(Role::is_character),
            zero_groups_hidden: loaded.zero_hidden,
        })
    }
    pub fn apply(&self, p: &Project, state: &State, display: sb_viewport::DisplayGroups) -> Result<()> {
        if scene::stage(p, self.stamp.view).is_err() {
            return Ok(());
        }
        let overrides = if state.mode == Mode::Stored {
            Vec::new()
        } else {
            self.items.values().filter_map(|i| Some((i.id, self.groups(i)?))).collect()
        };
        scene::set_draw_groups(p, self.stamp.view, &overrides)?;
        scene::set_display_mask(p, self.stamp.view, display)
    }
    pub fn sets(&self) -> Vec<EditSet> {
        use EditSet::*;
        let mut sets = vec![Main];
        if fields::loader_modes(self.game) {
            sets.extend([Alternate, AlternateMask, StandingDraw]);
        }
        if matches!(self.game, ProjectType::DS3 | ProjectType::BB) {
            sets.push(Backread);
        }
        if self.width == 4 {
            sets.push(Navmesh);
        }
        if self.items.values().any(|i| i.part.connect().is_some()) {
            sets.push(ConnectTarget);
        }
        sets
    }
    pub fn selected(&self) -> impl Iterator<Item = &Item<'a>> {
        self.stamp.selection.iter().filter_map(|id| self.items.get(id))
    }
    pub fn targets(&self, set: EditSet) -> Vec<Target> {
        let mut used = HashSet::new();
        self.selected()
            .filter_map(|i| {
                let id = if set == EditSet::Main { i.owner } else { i.id };
                let t = self.items.get(&id)?;
                if !used.insert(id) {
                    return None;
                }
                let pair = if set == EditSet::Main { t.stored.clone() } else { t.part.pair(set) };
                Some(Target { id, owner: i.owner, pair })
            })
            .collect()
    }
    pub fn members(&self, bit: usize, by_display: bool) -> Vec<u32> {
        self.items
            .values()
            .filter_map(|item| {
                let groups = self.render(item)?;
                let values = if !by_display {
                    &groups.draw[..]
                } else if item.collision() {
                    groups.ground()
                } else {
                    return None;
                };
                values.get(bit / 32).is_some_and(|w| w & (1 << (bit % 32)) != 0).then_some(item.id)
            })
            .collect()
    }
}
