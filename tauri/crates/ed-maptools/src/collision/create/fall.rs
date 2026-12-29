//! Fall protection follows outer edges in world space. The drop test considers
//! nearby visible collision from other loaded maps, preferring high over low.
use super::{geometry::Geometry, stale, Stamp};
use ed_map::{
    entities::Role,
    havok_banks::{read_files, HavokFiles, Layer},
    scene,
    session::{EntityKind, FileKind, MapSession},
};
use sb_collision::{
    fall_shapes,
    fall_walls::{self, Direction, DropFilter, Ground, Walls, PROBE_DISTANCE, PROBE_RISE},
    naming::Naming,
};
use sb_contract::{AppError, DocId, Project, ProjectType, Result, TaskContext};
use sb_fields::Value;
use sb_havok::HavokDocument;
use sb_io::{Matrix4x4, Vector3};
use sb_project::project_model::containers_game;
use sb_viewport::BoundingBox;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use ts_rs::TS;

#[derive(Serialize, Deserialize, TS, Clone, Copy)]
pub enum WallDirection {
    All,
    North,
    East,
    South,
    West,
}

impl From<WallDirection> for Direction {
    fn from(v: WallDirection) -> Self {
        match v {
            WallDirection::All => Self::All,
            WallDirection::North => Self::North,
            WallDirection::East => Self::East,
            WallDirection::South => Self::South,
            WallDirection::West => Self::West,
        }
    }
}

#[derive(Serialize, Deserialize, TS, Clone, Copy)]
pub struct FallOptions {
    direction: WallDirection,
    height: f32,
    drop: Option<f32>,
    filter: u32,
}

impl FallOptions {
    pub fn check(self) -> Result<()> {
        if self.height < 0.01
            || !self.height.is_finite()
            || self.drop.is_some_and(|drop| drop < 0.0 || !drop.is_finite())
            || self.filter > i32::MAX as u32
        {
            return Err(AppError::invalid("Invalid fall protection height, minimum drop or filter"));
        }
        Ok(())
    }
}

#[derive(Serialize, TS)]
pub struct Stats {
    outer: usize,
    facing: usize,
    kept: usize,
    triangles: usize,
    bodies: usize,
}

#[derive(PartialEq)]
struct Neighbour {
    map: DocId,
    object: u32,
    world: Matrix4x4,
    file: String,
}

fn nearby(p: &Project, stamp: &Stamp, name: &str, bounds: BoundingBox) -> Result<Vec<Neighbour>> {
    let mut result = Vec::new();
    if scene::stage(p, stamp.view).is_err() {
        return Ok(result);
    }
    let maps = p.parts.get::<MapSession>()?;
    let files = p.parts.get::<HavokFiles>()?;
    let naming = Naming::new(containers_game(stamp.game)?);
    for source in &stamp.maps {
        let map = maps.map(source.id)?;
        let ids: Vec<_> = map
            .of_kind(EntityKind::Part)
            .filter_map(|(id, e)| (e.role() == Some(Role::Collision)).then_some(id))
            .collect();
        if ids.is_empty() {
            continue;
        }
        let visible = scene::tool_visible(p, stamp.view, &ids)?;
        if visible.is_empty() {
            continue;
        }
        for part in scene::object_models(p, stamp.view, &visible)? {
            let Some(b) = part.bounds else { continue };
            if b.max.x < bounds.min.x
                || b.min.x > bounds.max.x
                || b.max.y < bounds.min.y
                || b.min.y > bounds.max.y
                || b.max.z < bounds.min.z
                || b.min.z > bounds.max.z
            {
                continue;
            }
            let Ok(Value::String(model)) = map.value(part.object, "ModelName") else {
                continue;
            };
            if model.eq_ignore_ascii_case(name) {
                continue;
            }
            let Some(id) = naming.id_from_model(&model) else {
                continue;
            };
            for layer in [Layer::High, Layer::Low] {
                let file = naming.file_name(&layer.letter().to_string(), &source.name, &id)?;
                if let Some(found) = files.find(source.id, FileKind::Collision, &file) {
                    result.push(Neighbour {
                        map: source.id,
                        object: part.object,
                        world: part.world,
                        file: found.name().to_owned(),
                    });
                    break;
                }
            }
        }
    }
    Ok(result)
}

pub struct GroundCheck {
    bounds: BoundingBox,
    nearby: Vec<Neighbour>,
}

impl GroundCheck {
    pub fn verify(&self, p: &Project, stamp: &Stamp, name: &str) -> Result<()> {
        if self.nearby != nearby(p, stamp, name, self.bounds)? {
            return Err(stale());
        }
        Ok(())
    }
}

pub struct Protection {
    pub check: Option<GroundCheck>,
    pub walls: Walls,
    filter: u32,
}

impl Protection {
    pub fn build(
        cx: &TaskContext,
        stamp: &Stamp,
        model: &str,
        mesh: &Geometry,
        world: &Matrix4x4,
        settings: FallOptions,
    ) -> Result<Self> {
        settings.check()?;
        let corners = mesh.corners();
        let mut check = None;
        let mut ground = Ground::default();
        if let Some(drop) = settings.drop {
            ground.add(&corners, world);
            let mut bounds = BoundingBox::from_points(corners.iter().map(|p| p.transform(world))).ok_or_else(stale)?;
            let reach = PROBE_DISTANCE + 0.5;
            bounds.min -= Vector3::new(reach, drop + reach, reach);
            bounds.max += Vector3::new(reach, PROBE_RISE + reach, reach);
            let users = cx.read(|p| {
                stamp.verify(p)?;
                nearby(p, stamp, model, bounds)
            })?;
            let mut names = HashMap::<_, HashSet<_>>::new();
            for n in &users {
                names.entry(n.map).or_default().insert(n.file.clone());
            }
            for (map, names) in names {
                let requested: Vec<_> = names.into_iter().collect();
                for (file, doc) in read_files(cx, map, FileKind::Collision, Some(&requested))? {
                    cx.check()?;
                    let parts = sb_hkgeom::collision::submeshes(&doc.objects);
                    for n in users.iter().filter(|n| n.map == map && n.file == file) {
                        for part in &parts.meshes {
                            ground.add(part, &n.world);
                        }
                    }
                }
            }
            check = Some(GroundCheck { nearby: users, bounds });
        }
        let filter = settings.drop.map(|d| DropFilter::new(&ground, d));
        let walls =
            fall_walls::build_walls(&[corners], world, settings.direction.into(), settings.height, filter.as_ref());
        if walls.bodies.iter().flat_map(|b| &b.vertices).any(|&p| !super::super::finite(p)) {
            return Err(AppError::invalid("Fall protection has invalid wall coordinates"));
        }
        Ok(Self { walls, check, filter: settings.filter })
    }
    pub fn info(&self, game: ProjectType) -> Stats {
        let w = &self.walls;
        Stats {
            outer: w.outer_edges,
            facing: w.facing_edges,
            kept: w.kept_edges,
            triangles: w.triangle_count(),
            bodies: if game == ProjectType::AC6 { w.bodies.len().min(1) } else { w.bodies.len() },
        }
    }
    pub fn write(&self, doc: &mut HavokDocument, game: ProjectType) -> Result<()> {
        let system = fall_shapes::system(doc)?.ok_or_else(|| AppError::invalid("Missing fall protection system"))?;
        let motion = if game == ProjectType::DB_NT { 0 } else { fall_shapes::NO_MOTION_PROPERTIES };
        let records = fall_shapes::make_bodies(&mut doc.objects, &self.walls.bodies, self.filter, motion)?;
        doc.objects.get_mut(system).ok_or_else(stale)?.set("bodyCinfos", records)?;
        Ok(())
    }
}
