//! Newer games store a pair of mesh edges and clearance blocks. Older ones store boxes
//! that the game turns into links when the map loads. A setup can land in a different mesh.

use super::{
    data::{Edited, Source},
    display::{point, xyz, Hit},
    operation,
};
use sb_contract::{AppError, Result, TaskContext};
use sb_hkgeom::nav::user_edge_direction;
use sb_navmesh::{
    nav_model::{setups, FileChange, NavigationMap, NavmeshFile},
    nav_rules::user_edges::{self, MeshState, UserLink},
};
use sb_settings::Localization;
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use ts_rs::TS;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct LinkOptions {
    pub both: bool,
    pub data: u32,
    pub clearance: u8,
}
impl Default for LinkOptions {
    fn default() -> Self {
        Self { both: false, data: user_edges::DEFAULT_EDGE_DATA as u32, clearance: user_edges::DEFAULT_CLEARANCE }
    }
}

#[derive(Clone, Serialize, TS)]
pub struct Setup {
    pub both: bool,
    pub distance: f32,
    pub drop: f32,
    pub world: bool,
}

pub fn setups(source: &Source, hit: Option<Hit>) -> Result<Vec<Setup>> {
    let (Some(hit), Ok(map)) = (hit, source.modern()) else { return Ok(Vec::new()) };
    if map.profile.has_mesh_user_edges {
        return Ok(Vec::new());
    }
    let file = file(map, hit)?;
    Ok(setups::setups_of(&file.document.objects)?
        .into_iter()
        .map(|s| {
            let delta = s.transform_a.translation() - s.transform_b.translation();
            Setup {
                both: s.direction == user_edge_direction::BIDIRECTIONAL,
                distance: delta.length(),
                drop: delta.y,
                world: s.world_space,
            }
        })
        .collect())
}

fn file(map: &NavigationMap, hit: Hit) -> Result<&NavmeshFile> {
    let entry = map.navmeshes().get(hit.face.entry).ok_or_else(super::stale)?;
    map.file_of(entry).filter(|file| hit.face.face < file.face_count()).ok_or_else(super::stale)
}

enum Edit {
    Add(Hit, LinkOptions),
    Remove(usize),
}

pub fn add(cx: &TaskContext, source: &Source, start: Hit, target: Hit, options: LinkOptions) -> Result<Edited> {
    edit(cx, source, start, Edit::Add(target, options))
}

pub fn remove(cx: &TaskContext, source: &Source, start: Hit, edge: usize) -> Result<Edited> {
    edit(cx, source, start, Edit::Remove(edge))
}

fn edit(cx: &TaskContext, source: &Source, start: Hit, action: Edit) -> Result<Edited> {
    let map = source.modern()?;
    let a = file(map, start)?;
    let mesh = a.mesh.as_ref().ok_or_else(super::stale)?;
    let text = cx.shared().get::<Localization>();
    let mut link = None;
    let mut setup = None;
    let mut remove = None;
    match action {
        Edit::Add(target, options) => {
            let b = file(map, target)?;
            let inverse = source
                .entry_world(start.face.entry)
                .invert()
                .ok_or_else(|| AppError::invalid("Invalid link placement"))?;
            let p = point(xyz(point(start.point)?.transform(&inverse)))?;
            let q = point(xyz(point(target.point)?.transform(&inverse)))?;
            if map.profile.has_mesh_user_edges {
                if !std::ptr::eq(a, b) {
                    return Err(AppError::invalid(text.get("MAP_Navigation_Link_Error_Other_Navmesh")));
                }
                link = Some(UserLink {
                    from_face: start.face.face,
                    from_point: p,
                    to_face: target.face.face,
                    to_point: q,
                    bidirectional: options.both,
                    edge_data: options.data as i32,
                    clearance: options.clearance.min(user_edges::DEFAULT_CLEARANCE),
                });
            } else {
                setup = setups::make(mesh, start.face.face, p, q, options.both, map.profile)?;
            }
        }
        Edit::Remove(index) => {
            if map.profile.has_mesh_user_edges && user_edges::owner(mesh, index) != Some(start.face.face) {
                return Err(AppError::invalid(text.get("MAP_Navigation_Link_Error_Not_User_Edge")));
            }
            remove = Some(index);
        }
    }
    let change = if map.profile.has_mesh_user_edges {
        // A connector can name an alias of the same HKX. Renumbering any such edge would break it.
        let first = user_edges::original_edge_count(mesh) as i32;
        if map.navmeshes().iter().any(|e| {
            map.file_of(e).is_some_and(|f| std::ptr::eq(f, a))
                && user_edges::connections_name_edges_from(map, e.name_id, first)
        }) {
            return Err(AppError::invalid(text.get("MAP_Navigation_Link_Error_Connections")));
        }
        let mut state = MeshState::read(&a.document)?;
        match (link, remove) {
            (Some(link), _) => operation(cx, user_edges::add(&mut state, &link))?,
            (_, Some(index)) => operation(cx, user_edges::remove(&mut state, index))?,
            _ => return Err(super::stale()),
        };
        let mut document = (*a.document).clone();
        state.write(&mut document)?;
        FileChange { name: a.name.clone(), before: Some(a.document.clone()), after: Some(Arc::new(document)) }
    } else if let Some(i) = remove {
        operation(cx, setups::remove(a, i))?
    } else {
        operation(cx, setups::add(a, setup.as_ref()))?
    };
    let mut next = map.clone();
    next.replace_files(&[change])?;
    Ok(Edited::Havok(Box::new(next)))
}
