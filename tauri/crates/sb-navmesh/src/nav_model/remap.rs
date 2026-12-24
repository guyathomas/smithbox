//! Keeps the connections pointing at the right faces and edges when a navmesh's are renumbered.

use std::collections::BTreeSet;

use sb_nav::nva::{Connector, NavMeshConnection};

use super::map::{entries, entries_mut, NavigationMap};

/// A connection between two navmesh face edges, from an NVA connector (within a map) or an NVC connector (between two
/// maps).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ConnectionView<'a> {
    /// The NVC file it is in, by position in [`NavigationMap::nvcs`].
    pub nvc: Option<usize>,
    /// Side A, the connector's main navmesh.
    pub main_name_id: i32,
    /// Side B, the connector's target.
    pub target_name_id: i32,
    pub connection: &'a NavMeshConnection,
}

impl ConnectionView<'_> {
    pub fn is_cross_map(&self) -> bool {
        self.nvc.is_some()
    }
}

/// Every connection that names a navmesh of the map, within the map and across its NVC files.
pub fn connections(map: &NavigationMap) -> impl Iterator<Item = ConnectionView<'_>> {
    fn views(nvc: Option<usize>, connectors: &[Connector]) -> impl Iterator<Item = ConnectionView<'_>> {
        connectors.iter().flat_map(move |connector| {
            connector.nav_mesh_connections.iter().map(move |connection| ConnectionView {
                nvc,
                main_name_id: connector.main_name_id,
                target_name_id: connector.target_name_id,
                connection,
            })
        })
    }
    let across = map.nvcs.iter().enumerate().flat_map(|(i, nvc)| views(Some(i), &nvc.nvc.connectors));
    views(None, entries(&map.nva.connectors)).chain(across)
}

/// What a renumbering of a navmesh's faces or edges changed.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RemapResult {
    pub changed: usize,
    pub dropped: usize,
    pub is_nva_changed: bool,
    /// Positions in [`NavigationMap::nvcs`].
    pub nvcs_changed: BTreeSet<usize>,
}

/// Applies a renumbering of one navmesh of the map to every connection and node bank that names it. The maps return the new
/// index for an old one, or -1 when it no longer exists, which drops the connection.
pub fn remap_navmesh(
    map: &mut NavigationMap,
    name_id: i32,
    face_map: &dyn Fn(i32) -> i32,
    edge_map: &dyn Fn(i32) -> i32,
) -> RemapResult {
    let mut result = RemapResult::default();

    for connector in entries_mut(&mut map.nva.connectors) {
        let sides = (connector.main_name_id == name_id, connector.target_name_id == name_id);
        let is_changed = remap_connector(&mut connector.nav_mesh_connections, sides, face_map, edge_map, &mut result);
        result.is_nva_changed |= is_changed;
    }

    // Node banks list faces too, whose flags an event script changes by the bank's entity ID
    for bank in entries_mut(&mut map.nva.node_banks) {
        bank.faces.retain_mut(|face| {
            if face.collision_id != name_id {
                return true;
            }
            let new = face_map(face.face_index);
            let is_kept = new >= 0;
            if !is_kept {
                result.dropped += 1;
            } else if new != face.face_index {
                face.face_index = new;
                result.changed += 1;
            } else {
                return true;
            }
            result.is_nva_changed = true;
            is_kept
        });
    }

    for (i, nvc) in map.nvcs.iter_mut().enumerate() {
        // NameIDs repeat between m60 and m61, so a side only counts when its map is this one
        let (is_a, is_b) = (nvc.map_a() == map.map_id, nvc.map_b() == map.map_id);
        for connector in &mut nvc.nvc.connectors {
            let sides = (is_a && connector.main_name_id == name_id, is_b && connector.target_name_id == name_id);
            if remap_connector(&mut connector.nav_mesh_connections, sides, face_map, edge_map, &mut result) {
                result.nvcs_changed.insert(i);
            }
        }
    }
    result
}

/// Returns whether anything changed.
fn remap_connector(
    connections: &mut Vec<NavMeshConnection>,
    (side_a, side_b): (bool, bool),
    face_map: &dyn Fn(i32) -> i32,
    edge_map: &dyn Fn(i32) -> i32,
    result: &mut RemapResult,
) -> bool {
    if !side_a && !side_b {
        return false;
    }
    let mut is_changed = false;
    connections.retain_mut(|connection| {
        let mut new = connection.clone();
        if side_a {
            new.face_index = face_map(new.face_index);
            new.edge_index = edge_map(new.edge_index);
        }
        if side_b {
            new.opposite_face_index = face_map(new.opposite_face_index);
            new.opposite_edge_index = edge_map(new.opposite_edge_index);
        }
        let indices = [new.face_index, new.edge_index, new.opposite_face_index, new.opposite_edge_index];
        let is_kept = indices.iter().all(|&index| index >= 0);
        if !is_kept {
            result.dropped += 1;
        } else if new != *connection {
            *connection = new;
            result.changed += 1;
        } else {
            return true;
        }
        is_changed = true;
        is_kept
    });
    is_changed
}
