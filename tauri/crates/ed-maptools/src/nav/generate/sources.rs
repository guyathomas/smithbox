//! Capture the inputs in one read. Navigation, collision and the MSB each have their own
//! undo histories. A placement, edited collision, seed or runtime-cut change must invalidate
//! a result even when the navigation files themselves did not change.

use super::{
    super::{
        data::{stale, Game},
        extra,
        stitch::Neighbours,
        Session, View,
    },
    tiles::Tile,
};
use ed_map::{
    entities::{Places, Role},
    havok_banks::HavokFiles,
    scene,
    session::{EntityKind, FileKind, MapSession, MapViews, OpenMap},
};
use indexmap::{IndexMap, IndexSet};
use sb_contract::{AppError, DocId, Project, Result};
use sb_edit::Edit;
use sb_io::{Matrix4x4, Vector3};
use sb_navmesh::{nav_ngp, nav_stitch};
use sb_project::project_model::ProjectModel;
use sb_viewport::BoundingBox;
use serde::Serialize;
use ts_rs::TS;

#[derive(Debug, Clone, Serialize, TS)]
pub struct SourcePart {
    pub id: u32,
    pub map: String,
    pub name: String,
    pub model: String,
    pub asset: bool,
    pub blocker: bool,
    pub flag: i32,
    pub sets: u8,
}

impl SourcePart {
    fn of(p: &Project, map: &OpenMap, id: u32, s: &Session) -> Option<Self> {
        let asset = match map.entity(id).ok()?.role()? {
            Role::Collision => false,
            Role::Asset if s.source.body.game() == Game::Havok => true,
            _ => return None,
        };
        let model = map.value(id, "ModelName").ok()?.as_str()?.to_owned();
        if model.is_empty() {
            return None;
        }
        let cut = if asset { extra::cut(p, &model).unwrap_or_default() } else { extra::Cut::default() };
        Some(Self {
            id,
            map: map.name().to_owned(),
            name: map.name_of(id).into_owned(),
            model,
            asset,
            blocker: s.generation.tags.contains(&id),
            flag: cut.flag,
            sets: cut.sets,
        })
    }
    pub fn model_id(&self) -> Option<i32> {
        if self.asset {
            return None;
        }
        let stem = self.model.split('.').next()?;
        let digits =
            stem.rsplit_once('_').map_or_else(|| stem.trim_start_matches(['h', 'H', 'l', 'L', 'f', 'F']), |(_, s)| s);
        digits.parse().ok().filter(|&n| n >= 0)
    }
}

#[derive(Serialize, TS)]
pub struct Sources {
    pub selection: Vec<u32>,
    pub selected: Vec<SourcePart>,
    pub blockers: Vec<SourcePart>,
    pub preferred: Option<i32>,
    pub small: bool,
}

pub fn list(p: &Project, args: View) -> Result<Option<Sources>> {
    let Some(s) = super::super::session(p, args.view) else { return Ok(None) };
    let maps = p.parts.get::<MapSession>()?;
    let selection = p.parts.get::<MapViews>()?.get(args.view)?.objects().to_vec();
    let source = |&id: &u32| SourcePart::of(p, maps.map_of(id).ok()?, id, s);
    let selected = selection.iter().filter_map(source).collect::<Vec<_>>();
    let preferred = selected.iter().find(|part| !part.blocker && !part.asset).and_then(SourcePart::model_id);
    let blockers = s.generation.tags.iter().filter_map(source).collect();
    Ok(Some(Sources { selection, selected, blockers, preferred, small: Tile::small(&s.source.name).is_some() }))
}

pub fn tag(p: &Project, view: u32, s: &Session, id: u32) -> Result<()> {
    let map = p.parts.get::<MapSession>()?.map_of(id)?;
    if s.source.body.game() != Game::Havok
        || SourcePart::of(p, map, id, s).is_none()
        || !p.parts.get::<MapViews>()?.get(view)?.is_selected(id)
    {
        return Err(stale());
    }
    Ok(())
}

pub struct Stamp {
    pub maps: extra::Stamp,
    selection: Vec<u32>,
    collisions: Vec<(DocId, Option<u32>)>,
    bounds: Vec<(u32, u32, Option<BoundingBox>)>,
    pub neighbours: Option<Neighbours>,
    pub seed_files: Vec<(DocId, String, bool)>,
}

impl Stamp {
    fn collisions(p: &Project) -> Result<Vec<(DocId, Option<u32>)>> {
        Ok(p.parts
            .get::<MapSession>()?
            .maps()
            .iter()
            .flat_map(|m| m.files())
            .filter(|f| f.kind == FileKind::Collision)
            .map(|f| (f.doc, p.documents().version(f.doc)))
            .collect())
    }
    pub fn check(&self, p: &Project, view: u32) -> Result<()> {
        if !self.maps.matches(p)
            || self.selection != p.parts.get::<MapViews>()?.get(view)?.objects()
            || self.collisions != Self::collisions(p)?
            || self.bounds.iter().any(|&(owner, id, b)| scene::local_bounds(p, owner, id) != b)
            || self.neighbours.as_ref().is_some_and(|n| !n.matches(p))
        {
            return Err(stale());
        }
        if !self.seed_files.is_empty() {
            let bank = p.parts.get::<HavokFiles>()?;
            for (map, name, changed) in &self.seed_files {
                if bank.find(*map, FileKind::Collision, name).is_none_or(|file| file.is_added_or_changed() != *changed)
                {
                    return Err(stale());
                }
            }
        }
        Ok(())
    }
}

pub struct Part {
    pub info: SourcePart,
    pub doc: DocId,
    pub world: Matrix4x4,
    pub bounds: Option<BoundingBox>,
    pub selected: bool,
    pub groups: [u32; 4],
}

impl Part {
    pub fn group_bit(&self) -> i32 {
        nav_ngp::group_bit(&self.groups).map_or(-1, |v| v as i32)
    }
    pub fn blocker_bounds(&self) -> Option<BoundingBox> {
        self.bounds.filter(|b| b.max.x > b.min.x && b.max.z > b.min.z)
    }
}

pub fn groups(map: &OpenMap, id: u32, stem: &str) -> [u32; 4] {
    std::array::from_fn(|i| map.value(id, &format!("{stem}{i}")).ok().and_then(|v| v.as_integer()).unwrap_or(0) as u32)
}

pub struct Input {
    pub stamp: Stamp,
    pub model: ProjectModel,
    pub parts: Vec<Part>,
    pub seeds: Vec<Vector3>,
    pub mesh_groups: Vec<i32>,
    pub ladders: Vec<(Vector3, Vector3, f32)>,
    pub related: IndexMap<DocId, Matrix4x4>,
    pub parents: IndexSet<String>,
    pub to_local: Matrix4x4,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Scope {
    Selected,
    Blockers,
    Regenerate,
}

fn inverse(world: Matrix4x4) -> Result<Matrix4x4> {
    world.invert().ok_or_else(|| AppError::invalid("Invalid map placement"))
}

impl Input {
    pub fn read(p: &Project, view: u32, s: &Session, scope: Scope, selection: Option<&[u32]>) -> Result<Self> {
        let selected = p.parts.get::<MapViews>()?.get(view)?;
        if selection.is_some_and(|ids| ids != selected.objects()) {
            return Err(stale());
        }
        let maps = p.parts.get::<MapSession>()?;
        let mut input = Self {
            model: p.parts.get::<ProjectModel>()?.clone(),
            stamp: Stamp {
                maps: extra::Stamp::current(p)?,
                selection: selected.objects().to_vec(),
                collisions: Stamp::collisions(p)?,
                bounds: Vec::new(),
                neighbours: None,
                seed_files: Vec::new(),
            },
            parts: Vec::new(),
            seeds: Vec::new(),
            mesh_groups: Vec::new(),
            ladders: Vec::new(),
            related: IndexMap::new(),
            parents: IndexSet::new(),
            to_local: if scope == Scope::Blockers { Matrix4x4::IDENTITY } else { inverse(s.source.world)? },
        };
        let own = maps.map(s.source.id)?;
        let g = &s.generation;
        let ngp = s.source.body.game() == Game::Ngp;
        if scope == Scope::Regenerate && ngp {
            let data = s.source.ngp()?;
            if data.parts.len() != data.ngp.meshes.len() {
                return Err(AppError::invalid("Navmesh part count mismatch"));
            }
            for mesh in &data.parts {
                input.mesh_groups.push(
                    mesh.object
                        .and_then(|id| nav_ngp::group_bit(&groups(own, id, "NavmeshGroup")))
                        .map_or(-1, |v| v as i32),
                );
            }
        }
        let tile =
            if scope == Scope::Regenerate && g.options.related_tiles { Tile::small(&s.source.name) } else { None };
        for map in maps.maps() {
            let is_own = map.id() == own.id();
            let places = Places::of(p, map);
            if scope == Scope::Regenerate && !is_own {
                let Some(parent) = tile.and_then(|t| t.related(map.name())) else { continue };
                let Some(offset) = nav_stitch::tile_offset(own.name(), map.name()) else { continue };
                if parent {
                    input.parents.insert(map.name().to_owned());
                }
                let local = inverse(places.world_matrix(map.root())?)?;
                input.related.insert(map.id(), local * Matrix4x4::from_translation(offset));
            }
            for (id, entity) in map.of_kind(EntityKind::Part) {
                let picked = selected.is_selected(id);
                if scope == Scope::Regenerate && is_own && matches!(entity.role(), Some(Role::Enemy | Role::Player)) {
                    input.seeds.push((places.world_matrix(id)? * input.to_local).translation());
                }
                if scope != Scope::Regenerate && !g.tags.contains(&id) && !(picked && scope == Scope::Selected) {
                    continue;
                }
                let ladder = ngp
                    && scope == Scope::Regenerate
                    && g.options.ladders
                    && entity.role() == Some(Role::Asset)
                    && map.value(id, "ModelName").is_ok_and(|v| v.as_str().is_some_and(ladder_model));
                if ladder {
                    let bounds = scene::local_bounds(p, map.view(), id);
                    input.stamp.bounds.push((map.view(), id, bounds));
                    if let Some(l) = ladder_source(places.world_matrix(id)?, input.to_local, bounds) {
                        input.ladders.push(l)
                    }
                    continue;
                }
                let Some(info) = SourcePart::of(p, map, id, s) else { continue };
                if scope == Scope::Regenerate && !is_own && !info.asset {
                    continue;
                }
                if scope != Scope::Regenerate && info.blocker && info.flag != 0 && !g.options.bake_runtime_cuts {
                    continue;
                }
                let bounds = if scope != Scope::Regenerate && info.blocker {
                    let bounds = scene::local_bounds(p, map.view(), id);
                    input.stamp.bounds.push((map.view(), id, bounds));
                    bounds
                } else {
                    None
                };
                input.parts.push(Part {
                    info,
                    doc: map.id(),
                    world: places.world_matrix(id)?,
                    bounds,
                    selected: picked,
                    groups: if ngp {
                        groups(map, id, "NvmGroup")
                    } else if s.source.body.game() == Game::Nvm {
                        std::array::from_fn(|i| {
                            map.value(id, &format!("NvmGroups[{i}]")).ok().and_then(|v| v.as_integer()).unwrap_or(0)
                                as u32
                        })
                    } else {
                        [0; 4]
                    },
                });
            }
            if scope == Scope::Regenerate && ngp && is_own {
                for &id in map.objects() {
                    let kind = map.entity(id)?.kind();
                    if kind == EntityKind::DS2Generator
                        || (kind == EntityKind::Region && map.type_name(id)? == "StartPoint")
                    {
                        input.seeds.push(places.world_matrix(id)?.translation().transform(&input.to_local));
                    }
                }
            }
        }
        if scope == Scope::Selected {
            let order: std::collections::HashMap<_, _> =
                selected.objects().iter().enumerate().map(|(i, &id)| (id, i)).collect();
            input.parts.sort_by_key(|p| order.get(&p.info.id).copied().unwrap_or(usize::MAX));
        }
        Ok(input)
    }
}

pub fn ladder_model(model: &str) -> bool {
    matches!(model.as_bytes(), [b'o' | b'O', b'0'..=b'9', b'0'..=b'9', b'_', b'0', b'9', b'0'..=b'9', b'0'..=b'9'])
}

pub fn ladder_source(
    world: Matrix4x4,
    to_local: Matrix4x4,
    bounds: Option<BoundingBox>,
) -> Option<(Vector3, Vector3, f32)> {
    let foot = world.translation().transform(&to_local);
    let mut forward = Vector3::UNIT_Z.transform_normal(&world);
    forward.y = 0.;
    if forward.length_squared() < 1e-8 {
        return None;
    }
    let top = bounds.filter(|b| b.max.y > b.min.y).map_or(foot.y + 3., |b| {
        b.corners().iter().map(|p| p.transform(&world).transform(&to_local).y).fold(f32::MIN, f32::max)
    });
    Some((foot, forward.normalize(), top))
}
