//! A strip or selection paint can depend on other maps and asynchronously loaded model
//! bounds. Capture the exact same inputs at dispatch and at the transaction boundary.
use super::super::{
    data::stale,
    display::{point, xyz},
    extra, generate, Session,
};
use ed_map::{
    entities::{Places, Role},
    scene,
    session::{EntityKind, MapSession, MapViews},
};
use sb_contract::{Project, Result};
use sb_io::{Matrix4x4, Vector3};
use sb_viewport::BoundingBox;
use serde::Serialize;
use ts_rs::TS;

#[derive(Serialize, TS)]
pub struct LadderInfo {
    pub name: String,
    pub model: String,
    pub height: f32,
    pub ladder: bool,
}
pub struct Ladder {
    pub info: LadderInfo,
    pub foot: Vector3,
    pub forward: Vector3,
    pub top: f32,
}
pub struct Targets {
    pub stamp: Stamp,
    pub bounds: Vec<(Matrix4x4, Vector3, Vector3)>,
    pub ladders: Vec<Ladder>,
}
pub struct Stamp {
    maps: extra::Stamp,
    pub selection: Vec<u32>,
    bounds: Vec<(u32, u32, Option<BoundingBox>)>,
}

impl Stamp {
    pub fn check(&self, p: &Project, view: u32) -> Result<()> {
        if !self.maps.matches(p)
            || self.selection != p.parts.get::<MapViews>()?.get(view)?.objects()
            || self.bounds.iter().any(|&(owner, id, b)| scene::local_bounds(p, owner, id) != b)
        {
            return Err(stale());
        }
        Ok(())
    }
}

impl Targets {
    pub fn read(p: &Project, view: u32, s: &Session) -> Result<Self> {
        let selection = p.parts.get::<MapViews>()?.get(view)?.objects().to_vec();
        let mut stamp = Stamp { maps: extra::Stamp::current(p)?, selection, bounds: Vec::new() };
        let mut bounds = Vec::new();
        let mut ladders = Vec::new();
        let maps = p.parts.get::<MapSession>()?;
        let local = s.source.world.invert();
        for &id in &stamp.selection {
            let Ok(map) = maps.map_of(id) else { continue };
            let Ok(entity) = map.entity(id) else { continue };
            if entity.role() == Some(Role::Navmesh) {
                continue;
            }
            let world = Places::of(p, map).world_matrix(id)?;
            let box_ = scene::local_bounds(p, map.view(), id);
            stamp.bounds.push((map.view(), id, box_));
            if let Some(b) = box_.filter(|b| b.max.x >= b.min.x && b.max.y >= b.min.y && b.max.z >= b.min.z) {
                bounds.push((world, b.min, b.max))
            }
            let Some(local) = local else { continue };
            if entity.kind() != EntityKind::Part || map.type_name(id)? != "Object" {
                continue;
            }
            let Some((foot, forward, top)) = generate::ladder_source(world, local, box_) else { continue };
            if !top.is_finite()
                || !(top - foot.y).is_finite()
                || point(xyz(foot)).is_err()
                || point(xyz(forward)).is_err()
            {
                continue;
            }
            let model = map.value(id, "ModelName")?.as_str().unwrap_or_default().to_owned();
            let info = LadderInfo {
                name: map.name_of(id).into_owned(),
                ladder: generate::ladder_model(&model),
                model,
                height: top - foot.y,
            };
            ladders.push(Ladder { info, foot, forward, top });
        }
        Ok(Self { stamp, bounds, ladders })
    }
}
