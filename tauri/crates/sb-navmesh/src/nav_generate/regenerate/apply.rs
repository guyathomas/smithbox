//! Commit a prepared regeneration to its snapshot. The live editor can install the resulting files together
//! or discard them, including on a failed Havok round trip.

use super::super::build_file;
use super::{grid::Faces, Cut, Neighbours, Prepared, Regenerated, TEMPLATE};
use crate::nav_model::{
    edit, entry_to_map, gates, map::entries_mut, EditError, EditResult, FileChange, NavMeshExt, NavigationMap,
    NavmeshSet, RemapResult,
};
use crate::nav_stitch::{self as stitch, Pair, Plan};
use indexmap::IndexMap;
use sb_havok::HavokDocument;
use sb_hkgeom::nav::NavMesh;
use sb_io::{Result, Vector3};
use sb_nav::nva::NodeBankFace;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::sync::Arc;

/// Original world-space face centres, in node-bank order, before any meshes are replaced.
pub struct NodeBankPlacements {
    map_id: String,
    banks: Vec<(i32, Vec<Option<Vector3>>)>,
}

impl NodeBankPlacements {
    pub fn capture(map: &NavigationMap) -> Result<Self> {
        let mut result = Vec::new();
        for bank in map.node_banks() {
            let mut places = Vec::new();
            for face in &bank.faces {
                let mut place = None;
                if let Some(i) = map.find_navmesh(face.collision_id) {
                    let entry = &map.navmeshes()[i];
                    if let Some(mesh) = map.mesh_of(entry) {
                        if (face.face_index as usize) < mesh.faces.len() {
                            place = Some(mesh.face_centre(face.face_index as usize)?.transform(&entry_to_map(entry)));
                        }
                    }
                }
                places.push(place);
            }
            result.push((bank.bank_id, places));
        }
        Ok(Self { map_id: map.map_id.clone(), banks: result })
    }

    /// Update references on a rebuilt map with the same node banks. Returns the numbers kept and dropped.
    pub fn remap(self, map: &mut NavigationMap, height: f32) -> Result<(usize, usize)> {
        if !height.is_finite()
            || height < 0.
            || map.map_id != self.map_id
            || !map.node_banks().iter().map(|b| b.bank_id).eq(self.banks.iter().map(|(id, _)| *id))
        {
            return Err(sb_io::Error::invalid_data("Invalid node bank placement or height"));
        }
        let (mut kept, mut dropped) = (0, 0);
        let mut grid = Faces::default();
        let mut entries = Vec::new();
        for (_, entry) in map.entries_of(NavmeshSet::N) {
            let Some(mesh) = map.mesh_of(entry) else { continue };
            let to_map = entry_to_map(entry);
            for f in 0..mesh.faces.len() {
                let mut c = mesh.face_corners(f)?;
                for v in &mut c {
                    *v = v.transform(&to_map)
                }
                grid.add(c)?;
                entries.push(NodeBankFace { collision_id: entry.name_id, face_index: f as i32 });
            }
        }
        for (bank, (_, points)) in entries_mut(&mut map.nva.node_banks).iter_mut().zip(self.banks) {
            bank.faces.clear();
            for point in points {
                if let Some(i) = point.and_then(|p| grid.under(p, height, height)) {
                    if !bank.faces.contains(&entries[i]) {
                        bank.faces.push(entries[i].clone())
                    }
                    kept += 1;
                } else {
                    dropped += 1
                }
            }
        }
        Ok((kept, dropped))
    }
}

fn disconnect(result: &mut Regenerated, neighbours: Option<&Neighbours<'_>>) {
    let map = &mut result.map;
    let names: HashSet<_> = map.navmeshes().iter().map(|e| e.name_id).collect();
    if let Some(connectors) = &mut map.nva.connectors {
        connectors.entries.clear()
    }
    for (i, nvc) in map.nvcs.iter_mut().enumerate() {
        let (a, b) = (nvc.map_a() == map.map_id, nvc.map_b() == map.map_id);
        let before = nvc.nvc.connectors.len();
        nvc.nvc
            .connectors
            .retain(|c| !(a && names.contains(&c.main_name_id) || b && names.contains(&c.target_name_id)));
        if before != nvc.nvc.connectors.len() {
            result.changes.nvcs_changed.insert(i);
            let other = nvc.opposite(&map.map_id);
            if other != map.map_id
                && neighbours.and_then(|find| find(other)).is_none()
                && !result.neighbours_not_loaded.iter().any(|name| name == other)
            {
                result.neighbours_not_loaded.push(other.to_owned());
            }
        }
    }
    for entry in map.navmeshes_mut() {
        entry.gate_nodes.clear()
    }
}

fn replace_models(
    result: &mut Regenerated,
    template: &HavokDocument,
    meshes: &IndexMap<NavmeshSet, IndexMap<i32, NavMesh>>,
) -> EditResult<()> {
    let map = &mut result.map;
    let profile = map.profile;
    let ids: BTreeSet<_> = meshes.values().flat_map(|m| m.keys().copied()).collect();
    let mut files = IndexMap::<String, FileChange>::new();
    let mut collect = |change: edit::ModelEdit| {
        for file in change.files {
            if let Some(existing) = files.get_mut(&file.name) {
                existing.after = file.after;
            } else {
                files.insert(file.name.clone(), file);
            }
        }
        result.changes.nvcs_changed.extend(change.changes.nvcs_changed);
    };
    let document = |set: NavmeshSet, id: i32| -> EditResult<Arc<HavokDocument>> {
        let doc = if let Some(mesh) = meshes.get(&set).and_then(|parts| parts.get(&id)) {
            build_file(template, mesh)?.ok_or(TEMPLATE)?
        } else {
            edit::empty_copy(template)?
        };
        Ok(Arc::new(doc))
    };
    let documents = |id| -> EditResult<_> {
        let n = document(NavmeshSet::N, id)?;
        let o = profile.has_o_set.then(|| document(NavmeshSet::O, id)).transpose()?;
        Ok((n, o))
    };
    let removable = edit::removable(map);
    let slots = edit::free_slots(map);
    for model in map.models() {
        let remove = removable.contains(&model);
        let id = model.model_id;
        if ids.contains(&id) {
            if !remove && !slots.contains(&model) {
                result.skipped.push(id);
                continue;
            }
            let (n, o) = documents(id)?;
            match edit::generate(map, &model, &n, o.as_ref(), None) {
                Ok(change) => {
                    collect(change);
                    result.replaced += 1;
                }
                Err(EditError::Refused(_)) => result.skipped.push(id),
                Err(e) => return Err(e),
            }
        } else if remove {
            match edit::remove(map, &model) {
                Ok(change) => {
                    collect(change);
                    result.removed += 1;
                }
                Err(EditError::Refused(_)) => {}
                Err(e) => return Err(e),
            }
        }
    }
    let existing: HashSet<_> = map.models().into_iter().map(|m| m.model_id).collect();
    for id in ids.iter().copied().filter(|i| !existing.contains(i)) {
        let (n, o) = documents(id)?;
        match edit::add(map, id, &n, o.as_ref(), None) {
            Ok(change) => {
                collect(change);
                result.added += 1;
            }
            Err(EditError::Refused(_)) => result.skipped.push(id),
            Err(e) => return Err(e),
        }
    }
    result.files = files.into_values().collect();
    map.replace_files(&result.files)?;
    // Geometry is already in map space. Reapplying the old transform would move the generated faces a second time.
    for entry in map.navmeshes_mut() {
        if ids.contains(&entry.model_id) && !result.skipped.contains(&entry.model_id) {
            (entry.position, entry.rotation, entry.scale) = (Vector3::ZERO, Vector3::ZERO, Vector3::ONE);
        }
    }
    Ok(())
}

fn join_parts(result: &mut Regenerated, cuts: IndexMap<NavmeshSet, Vec<Cut>>) -> Result<()> {
    let map = &mut result.map;
    let mut plan = Plan {
        map_id: map.map_id.clone(),
        set: NavmeshSet::N,
        checked: 0,
        broken: vec![],
        added: vec![],
        missing_reverse: 0,
        neighbours: vec![],
        new_nvcs: vec![],
    };
    for (set, list) in cuts {
        let mut names = HashMap::new();
        for model in map.models() {
            if let Some(i) = model.entry(set) {
                names.entry(model.model_id).or_insert(map.navmeshes()[i].name_id);
            }
        }
        for cut in list {
            let (Some(&a), Some(&b)) = (names.get(&cut.model_a), names.get(&cut.model_b)) else { continue };
            plan.added.push(Pair {
                map_a: map.map_id.clone(),
                name_a: a,
                face_a: cut.face_a as i32,
                edge_a: cut.edge_a as i32,
                map_b: map.map_id.clone(),
                name_b: b,
                face_b: cut.face_b as i32,
                edge_b: cut.edge_b as i32,
            });
        }
    }
    result.connections = stitch::apply(map, &plan, false, true).changed;
    let owners: Vec<_> =
        map.navmeshes().iter().enumerate().filter_map(|(i, e)| (e.face_count > 0).then_some(i)).collect();
    result.gates = gates::rebuild(map, &owners, &|_, e| entry_to_map(e), gates::DEFAULT_RUN_JOIN)?.added;
    Ok(())
}

pub fn apply(prepared: Prepared, neighbours: Option<&Neighbours<'_>>) -> EditResult<Regenerated> {
    let Prepared { source, template, sets, whole, meshes, cuts, current_face_height, stitch_neighbours } = prepared;
    let mut result = Regenerated {
        map: source,
        files: vec![],
        changes: RemapResult { is_nva_changed: true, ..Default::default() },
        sets,
        whole,
        replaced: 0,
        added: 0,
        removed: 0,
        skipped: vec![],
        connections: 0,
        gates: 0,
        node_bank_faces_kept: 0,
        node_bank_faces_dropped: 0,
        cross_map_connections: 0,
        neighbours_not_loaded: vec![],
    };
    let neighbours = neighbours.filter(|_| stitch_neighbours);
    let places = NodeBankPlacements::capture(&result.map)?;
    disconnect(&mut result, neighbours);
    replace_models(&mut result, &template, &meshes)?;
    join_parts(&mut result, cuts)?;
    (result.node_bank_faces_kept, result.node_bank_faces_dropped) =
        places.remap(&mut result.map, current_face_height)?;
    if let Some(find) = neighbours {
        for &set in result.map.profile.sets() {
            let mut plan = stitch::plan(&result.map, set, find, &stitch::PlanOptions::default())?;
            plan.added.retain(|p| p.map_a != p.map_b);
            let applied = stitch::apply(&mut result.map, &plan, false, true);
            result.cross_map_connections += applied.changed;
            result.changes.nvcs_changed.extend(applied.nvcs_changed);
        }
    }
    edit::recompute_face_data_index(&mut result.map.nva, result.map.profile);
    Ok(result)
}
