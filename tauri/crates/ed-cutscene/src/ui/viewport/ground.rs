//! CutsceneMapBackdrop. Stand on the collision below the camera at frame
//! zero or a manual override. Actors of the cut replace their map parts.
use super::poses::Role;
use crate::ui::scene::is_character;
use ed_map::{
    entities::{find_field, Role as KindOfPart},
    scene::{
        backdrop::{self, Backdrop},
        display::{EditSet, Loaded, Mode, Part},
    },
};
use sb_collision::world::{
    reader::{is_player_hit_filter, map_collision_source, MapBinder},
    CollisionSet, Kind, Mesh, TriangleTree,
};
use sb_contract::{Result, TaskContext};
use sb_fields::{FieldPath, Node, Object, Step, Value};
use sb_io::Vector3;
use sb_maps::read::{entries, read_options, MapFile};
use sb_msb::MsbEntry;
use sb_project::{project_model::ProjectModel, vfs::VfsPath};
use sb_settings::Settings;
use sb_viewport::{DisplayGroups, DisplayMask, DrawGroups};
use serde::Serialize;
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    sync::Arc,
};
use ts_rs::TS;

#[derive(Debug, Clone, Serialize, TS, PartialEq, Eq)]
pub(super) struct Collision {
    pub name: String,
    pub groups: u32,
}
#[derive(Debug, Default, Clone, Serialize, TS, PartialEq, Eq)]
pub(super) struct Standing {
    /// Collision under the camera, even while another is chosen.
    pub under: Option<String>,
    pub chosen: bool,
    pub on: Option<String>,
    pub active: Vec<u32>,
    pub visible: usize,
    pub hidden_cast: usize,
}
pub(super) struct Ground {
    pub collisions: Vec<Collision>,
    display: HashMap<String, Vec<u32>>,
    collision: CollisionSet,
    draw: Vec<DrawGroups>,
}

fn supports_player(game: &str, object: &dyn Object) -> bool {
    let part = Part { object, role: Some(KindOfPart::Collision) };
    let Some(hit) = part.value("HitFilterID") else { return true };
    hit.as_integer().and_then(|id| i32::try_from(id).ok()).is_some_and(|id| is_player_hit_filter(game, id))
}

fn merged(entry: &dyn MsbEntry) -> Option<Loaded> {
    let role = match entry.kind().name {
        "MapPiece" => Some(KindOfPart::MapPiece),
        "Asset" => Some(KindOfPart::Asset),
        "Collision" => Some(KindOfPart::Collision),
        "ConnectCollision" => Some(KindOfPart::ConnectCollision),
        _ => None,
    };
    let part = Part { object: entry, role };
    let mut groups = part.resolve(&part.pair(EditSet::Main), Mode::Merged)?;
    part.collision_zero_rule(&mut groups.display);
    Some(groups)
}

fn inherited(part: &dyn Object) -> Option<String> {
    let path = find_field(part, "CollisionName").or_else(|| find_field(part, "CollisionPartName"))?;
    let (Step::Field(name), parents) = path.steps().split_last()? else { return None };
    let Node::Object(owner) = FieldPath::from(parents.to_vec()).node(part)? else { return None };
    if owner.object_type().field(name)?.attribute("NoRenderGroupInheritence").is_some() {
        return None;
    }
    let Value::String(name) = path.get(part).ok()? else { return None };
    (!name.is_empty()).then_some(name)
}

fn draw_groups(msb: &MapFile, backdrop: &Backdrop) -> Vec<DrawGroups> {
    let mut names = HashMap::new();
    for entry in entries(msb.parts()) {
        names.entry(entry.name().to_ascii_lowercase()).or_insert(entry);
    }
    backdrop
        .parts
        .iter()
        .map(|part| {
            let load = || {
                let entry = msb.parts().entry(part.index)?;
                let owner = part
                    .character
                    .then(|| inherited(entry))
                    .flatten()
                    .and_then(|name| names.get(&name.to_ascii_lowercase()))
                    .copied()
                    .unwrap_or(entry);
                let draw = merged(owner)?.draw;
                draw.iter().any(|&w| w != 0).then_some(draw)
            };
            DrawGroups { groups: load(), is_character: part.character, ..Default::default() }
        })
        .collect()
}

fn replaced(map: &str, actors: &[Role]) -> HashSet<String> {
    actors
        .iter()
        .filter_map(|a| {
            if let Some(cast) = &a.cast {
                if cast.map.eq_ignore_ascii_case(map) {
                    return Some(cast.part.to_ascii_lowercase());
                }
            }
            a.model.as_deref().is_some_and(|m| !is_character(m)).then(|| a.name.to_ascii_lowercase())
        })
        .collect()
}

impl Ground {
    pub fn read(
        cx: &TaskContext,
        project: &ProjectModel,
        map: &str,
        msb: &MapFile,
        backdrop: &Backdrop,
    ) -> Result<Self> {
        let game = project.descriptor.project_type;
        let options = read_options(game, &cx.shared().get::<Settings>());
        let fs = project.files.fs();
        let read = |path: &str| fs.try_read(&VfsPath::new(path)?);
        let mut binders = HashMap::new();
        let mut collision = CollisionSet::default();
        let mut names = BTreeMap::new();
        let mut display = HashMap::new();
        for (index, entry) in entries(msb.parts()).enumerate() {
            cx.check()?;
            if entry.kind().name != "Collision" || !supports_player(game.folder(), entry) {
                continue;
            }
            let Some(model) = backdrop::model(entry).filter(|s| s.len() > 1) else { continue };
            // FirstPersonCollisionReader selects the player's geometry, not
            // the walkable-looking surface of the render mesh. High first.
            let mut errors = Vec::new();
            let local = ['h', 'l'].into_iter().find_map(|layer| {
                let (path, Some(name)) = map_collision_source(game.folder(), map, &model, layer)? else { return None };
                let binder = binders
                    .entry(path)
                    .or_insert_with_key(|path| {
                        MapBinder::read_at(read, game.folder(), path, &options).unwrap_or_else(|e| {
                            tracing::debug!("{path}: {e}");
                            None
                        })
                    })
                    .as_ref()?;
                binder.read_triangles(&name, &mut errors).ok()?.filter(|t| !t.vertices.is_empty())
            });
            let Some(triangles) = local else { continue };
            let world = backdrop::world(entry);
            let name = entry.name().to_owned();
            let key = name.to_ascii_lowercase();
            collision.add(Mesh {
                kind: Kind::Map,
                map_id: map.to_owned(),
                entity: index as u32,
                part_name: name.clone(),
                source: format!("cutscene|{map}|{name}"),
                world,
                tree: Arc::new(TriangleTree::new(&triangles.place(&world))),
            });
            names.entry(key.clone()).or_insert(name);
            if let Some(groups) = merged(entry) {
                display.insert(key, groups.ground().to_vec());
            }
        }
        let collisions = names
            .into_iter()
            .map(|(key, name)| Collision {
                groups: display.get(&key).into_iter().flatten().map(|w| w.count_ones()).sum(),
                name,
            })
            .collect();
        Ok(Self { collisions, collision, display, draw: draw_groups(msb, backdrop) })
    }
    pub fn point(&self, from: Vector3, direction: Vector3) -> Option<Vector3> {
        let length = direction.length();
        if !length.is_finite() || length == 0. {
            return None;
        }
        Some(self.collision.ray_cast(from, direction / length, 5000.)?.point)
    }
    fn standing(&self, start: Option<Vector3>, use_groups: bool, chosen: Option<&str>) -> Standing {
        let under = start
            .and_then(|at| self.collision.ray_cast(at + Vector3::UNIT_Y * 0.5, -Vector3::UNIT_Y, 2000.))
            .map(|hit| hit.mesh.part_name.clone());
        let choice = chosen.and_then(|name| self.collisions.iter().find(|c| c.name.eq_ignore_ascii_case(name)));
        let on = use_groups.then(|| choice.map(|c| &c.name).or(under.as_ref()).cloned()).flatten();
        let active =
            on.as_ref().and_then(|name| self.display.get(&name.to_ascii_lowercase())).cloned().unwrap_or_default();
        Standing { under, on, chosen: use_groups && choice.is_some(), active, ..Default::default() }
    }
    pub fn apply(
        &self,
        map: &str,
        backdrop: &Backdrop,
        actors: &[Role],
        start: Option<Vector3>,
        use_groups: bool,
        chosen: Option<&str>,
    ) -> Standing {
        let mut standing = self.standing(start, use_groups, chosen);
        let mask = standing
            .active
            .iter()
            .any(|&w| w != 0)
            .then(|| DisplayMask { groups: standing.active.clone(), ..Default::default() });
        let groups = DisplayGroups { mask, ..Default::default() };
        let excluded = replaced(map, actors);
        for (part, draw) in backdrop.parts.iter().zip(&self.draw) {
            let cast = excluded.contains(&part.name.to_ascii_lowercase());
            let visible = !cast && groups.shows(draw);
            part.mesh.change(|look| look.visible = visible);
            standing.visible += usize::from(visible);
            standing.hidden_cast += usize::from(cast);
        }
        standing
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn camera_and_enemy_collision_cannot_be_selected_as_the_floor() {
        let mut collision = sb_msb::er::parts::Collision::default();
        assert!(supports_player("ER", &collision));
        for filter in [0, 1, 7, 11, 100, 255] {
            collision.hit_filter_id = filter;
            assert!(!supports_player("ER", &collision));
        }
        collision.hit_filter_id = 100;
        assert!(supports_player("DS2S", &collision));
    }

    #[test]
    fn choosing_a_collision_selects_its_mask_only_when_groups_are_enabled() {
        let ground = Ground {
            collision: CollisionSet::default(),
            display: HashMap::from([("h001".to_owned(), vec![0, 7])]),
            collisions: vec![Collision { name: "H001".into(), groups: 3 }],
            draw: vec![],
        };
        let off = ground.standing(None, false, Some("h001"));
        assert!(off.on.is_none() && off.active.is_empty() && !off.chosen);
        let on = ground.standing(None, true, Some("h001"));
        assert_eq!(on.on.as_deref(), Some("H001"));
        assert!(on.chosen);
        assert_eq!(on.active, [0, 7]);
        let absent = ground.standing(None, true, Some("missing"));
        assert!(!absent.chosen && absent.active.is_empty());
    }
}
