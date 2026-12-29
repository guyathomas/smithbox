//! Checks in the order the Navigation tool presents them. The opposite side of an NVC is checked only when loaded.

use std::collections::{HashMap, HashSet};

use sb_hkgeom::nav::DirectedGraph;
use sb_io::Result;
use sb_nav::nva::{Connector, Navmesh};

use super::cost_graph;
use crate::nav_model::mesh::{edges_of, user_edges_of};
use crate::nav_model::profile::{is_open_world, NO_NAME_ID};
use crate::nav_model::{
    gates, map_uid, model_id_of_name, packed_map_id, quarter_of, set_of, BinderKind, NavIssue, NavIssueCode,
    NavIssueSeverity, NavigationMap, NavmeshSet,
};

macro_rules! issue {
    ($level:ident,$code:ident,$file:expr $(,$value:expr)*) => {
        NavIssue::new(NavIssueSeverity::$level,NavIssueCode::$code,$file,vec![$(($value).to_string()),*])
    };
}

pub fn validate_missing(map_id: &str) -> NavIssue {
    issue!(Error, NvaMissing, format!("{map_id}.nva"))
}

pub fn validate<'a>(
    map: &NavigationMap,
    neighbour: impl Fn(&str) -> Option<&'a NavigationMap>,
) -> Result<Vec<NavIssue>> {
    let mut issues = Vec::new();
    let file = format!("{}.nva", map.map_id);
    validate_entries(map, &file, &mut issues);
    for bank in map.node_banks() {
        for face in &bank.faces {
            let id = face.collision_id as u32;
            let Some(i) = map.find_navmesh(face.collision_id) else {
                issues.push(issue!(Error, NodeBankNavmeshMissing, &file, bank.bank_id, id));
                continue;
            };
            let count = face_count(map, &map.navmeshes()[i]);
            if !(0..count).contains(&face.face_index) {
                let problem = issue!(Error, NodeBankFaceRange, &file, bank.bank_id, id, face.face_index, count);
                issues.push(located(problem, map, Some(id), None));
            }
        }
    }
    let mut owners = HashMap::new();
    for entry in map.navmeshes() {
        owners.entry(map.file_name_of(entry)).or_insert(entry.name_id as u32);
    }
    for f in map.files.values() {
        let owner = owners.get(&f.name).copied();
        let file = format!("{}.hkx", f.name);
        let mut push = |issue| issues.push(located(issue, map, owner, None));
        if map.profile.has_face_tree && f.face_count() > 0 && !f.has_mediator {
            push(issue!(Warning, MediatorMissing, &file, f.face_count()));
        }
        if let (Some(mesh), Some(id)) = (&f.mesh, cost_graph::graph_of(&f.document)) {
            let graph = DirectedGraph::read(&f.document.objects, id)?;
            if let Some(problem) = cost_graph::check(&graph, mesh)? {
                push(issue!(Error, CostGraphMismatch, &file, problem));
            }
        }
        if let Some(id) = f.binder_id {
            let (a, b) = (BinderKind::of_id(id), BinderKind::of_name(&f.name));
            let label = |k: Option<BinderKind>| k.map_or_else(|| "-".to_owned(), |k| k.to_string());
            if a != b {
                push(issue!(Error, BinderIdRange, &file, id, label(a), label(b)))
            }
        }
    }
    for connector in map.connectors() {
        check_connector(&mut issues, &file, connector, Some(map), Some(map));
    }
    for nvc in &map.nvcs {
        let file = format!("{}.nvc", nvc.name);
        let (a, b) = (nvc.map_a(), nvc.map_b());
        let other = neighbour(nvc.opposite(&map.map_id));
        let (map_a, map_b) = if a == map.map_id { (Some(map), other) } else { (other, Some(map)) };
        if matches!((packed_map_id(a),packed_map_id(b)),(Some(x),Some(y)) if x>y) {
            issues.push(issue!(Error, NvcNameOrder, &file, a, b));
        }
        if is_open_world(a) && is_open_world(b) && !grid_neighbours(a, b) {
            issues.push(issue!(Warning, NvcNotRequested, &file, a, b));
        }
        for (side, uid) in [(map_a, nvc.nvc.map_uid), (map_b, nvc.nvc.opposite_map_uid)] {
            let Some(side) = side else { continue };
            if let Some(expected) = map_uid(&side.nva).filter(|&id| id != uid) {
                issues.push(issue!(Error, NvcMapUid, &file, side.map_id, uid, expected));
            }
        }
        for connector in &nvc.nvc.connectors {
            check_connector(&mut issues, &file, connector, map_a, map_b);
        }
    }
    Ok(issues)
}

fn located(mut issue: NavIssue, map: &NavigationMap, name_id: Option<u32>, gate: Option<usize>) -> NavIssue {
    issue.map_id = Some(map.map_id.clone());
    issue.name_id = name_id;
    issue.gate = gate;
    issue
}

fn validate_entries(map: &NavigationMap, file: &str, issues: &mut Vec<NavIssue>) {
    let profile = map.profile;
    if profile.has_map_uid && map_uid(&map.nva).is_none() {
        issues.push(issue!(Error, MapUidMissing, file))
    }
    let mut total = 0i32;
    let mut seen = HashSet::new();
    let mut by_id = HashMap::new();
    for n in map.navmeshes() {
        by_id.entry(n.name_id).or_insert(n);
    }
    let version = map.nva.navmeshes.as_ref().map_or(0, |s| s.version);
    for (i, n) in map.navmeshes().iter().enumerate() {
        let id = n.name_id as u32;
        let mut push = |issue| issues.push(located(issue, map, Some(id), None));
        if id != NO_NAME_ID && !seen.insert(id) {
            push(issue!(Error, NameIdDuplicate, file, id))
        }
        let set = set_of(n, profile);
        let partner = by_id.get(&(profile.unmirror_of(id) as i32));
        if set == NavmeshSet::N {
            if !(id == NO_NAME_ID && n.face_count == 0) {
                if let Some(expected) = profile.expected_name_id(&map.name_base, i, n.model_id).filter(|&v| v != id) {
                    push(issue!(Warning, NameIdRule, file, i, id, expected))
                }
            }
        } else if partner.is_none_or(|p| p.model_id != n.model_id) {
            push(issue!(Warning, OEntryUnpaired, file, id, n.model_id));
        }
        let expected = if profile.face_data_index_is_running_total {
            Some(total)
        } else if set == NavmeshSet::O {
            partner.map(|p| p.face_data_index)
        } else {
            None
        };
        if let Some(expected) = expected.filter(|&v| v != n.face_data_index) {
            push(issue!(Error, FaceDataIndex, file, id, n.face_data_index, expected));
        }
        total = total.wrapping_add(n.face_count);
        let name = map.file_name_of(n);
        if let Some(mesh) = map.file_of(n) {
            if mesh.face_count() as i32 != n.face_count {
                push(issue!(Error, FaceCountMismatch, file, id, n.face_count, name, mesh.face_count()))
            }
            if model_id_of_name(&name) != Some(n.model_id) {
                push(issue!(Error, ModelIdName, file, id, n.model_id, name))
            }
        } else if n.face_count > 0 {
            push(issue!(Error, MeshMissing, file, id, name))
        }
        if profile.unk4c_means_no_faces && n.unk4c & 1 != 0 && n.face_count > 0 {
            push(issue!(Error, PlaceholderHasFaces, file, id, n.face_count))
        }
        if profile.has_quarters && version < 4 {
            if let Some(q) = quarter_of(n, profile) {
                push(issue!(Warning, QuarterIgnored, file, id, q, version))
            }
        }
        check_gates(map, file, i, issues);
    }
}

fn check_gates(map: &NavigationMap, file: &str, i: usize, issues: &mut Vec<NavIssue>) {
    let entries = map.navmeshes();
    let n = &entries[i];
    let id = n.name_id as u32;
    let gates = &n.gate_nodes;
    if gates.len() > map.profile.max_gates() {
        issues.push(located(issue!(Error, GateCount, file, id, gates.len()), map, Some(id), None));
    }
    for (g, gate) in gates.iter().enumerate() {
        let mut push = |issue| issues.push(located(issue, map, Some(id), Some(g)));
        let other = gate.connected_navmesh_index as usize;
        let Some(target) = entries.get(other) else {
            push(issue!(Warning, GateNodeNavmeshIndex, file, id, gate.connected_navmesh_index, entries.len()));
            continue;
        };
        let to = target.name_id as u32;
        match gates::status(map, i, g) {
            gates::GateStatus::Unpaired => push(issue!(Warning, GateUnpaired, file, id, g, to)),
            gates::GateStatus::Broken if gates::neighbours(map, i).contains(&other) => {
                push(issue!(Error, GatePairBroken, file, id, g, to, gate.node_sub_id))
            }
            gates::GateStatus::Broken => push(issue!(Error, GateNotConnected, file, id, g, to)),
            _ => {}
        }
        let costs = &gate.neighbour_gate_node_costs;
        if costs.len() != map.profile.gate_cost_slots(gates.len()) {
            push(issue!(Error, GateCostCount, file, id, g, costs.len()))
        }
        if g < costs.len() && costs[g] != 0 {
            push(issue!(Error, GateCostSelf, file, id, g, costs[g]))
        }
        for (h, other) in gates.iter().enumerate().skip(g + 1) {
            if let (Some(&a), Some(&b)) = (costs.get(h), other.neighbour_gate_node_costs.get(g)) {
                if a != b {
                    push(issue!(Warning, GateCostAsymmetric, file, id, g, h, a as u16, b as u16))
                }
            }
        }
    }
}

fn face_count(map: &NavigationMap, n: &Navmesh) -> i32 {
    map.file_of(n).map_or(n.face_count, |file| file.face_count() as i32)
}

fn grid_neighbours(a: &str, b: &str) -> bool {
    let (Some(a), Some(b)) = (packed_map_id(a), packed_map_id(b)) else { return false };
    let (a, b) = (a.to_be_bytes(), b.to_be_bytes());
    let dx = a[1].abs_diff(b[1]);
    let dz = a[2].abs_diff(b[2]);
    a[0] == b[0] && dx <= 1 && dz <= 1 && (dx | dz) != 0
}

fn check_connector(
    issues: &mut Vec<NavIssue>,
    file: &str,
    connector: &Connector,
    a: Option<&NavigationMap>,
    b: Option<&NavigationMap>,
) {
    let ends = [(a, connector.main_name_id), (b, connector.target_name_id)].map(|(map, name)| {
        let map = map?;
        let Some(i) = map.find_navmesh(name) else {
            issues.push(issue!(Error, ConnectorNavmeshMissing, file, name as u32, map.map_id));
            return None;
        };
        Some((map, &map.navmeshes()[i]))
    });
    for c in &connector.nav_mesh_connections {
        for (end, (face, edge)) in
            ends.iter().zip([(c.face_index, c.edge_index), (c.opposite_face_index, c.opposite_edge_index)])
        {
            let Some((map, n)) = end else { continue };
            let id = n.name_id as u32;
            let count = face_count(map, n);
            if !(0..count).contains(&face) {
                issues.push(located(issue!(Error, ConnectionFaceRange, file, id, face, count), map, Some(id), None));
                continue;
            }
            let Some(f) = map.mesh_of(n).and_then(|m| m.faces.get(face as usize)) else { continue };
            if !edges_of(f).contains(&edge) && !user_edges_of(f).contains(&edge) {
                let mut problem =
                    located(issue!(Error, ConnectionEdgeNotOnFace, file, id, face, edge), map, Some(id), None);
                problem.face = Some(face as usize);
                issues.push(problem);
            }
        }
    }
}

/// Compare by issue, file and message arguments. Selection positions and severity are independent of inheritance.
pub fn mark_inherited(issues: &mut [NavIssue], vanilla: &[NavIssue]) {
    let key = |issue: &NavIssue| (issue.code, issue.file.clone(), issue.args.clone());
    let known: HashSet<_> = vanilla.iter().map(key).collect();
    for issue in issues {
        issue.is_inherited |= known.contains(&key(issue));
    }
}

pub fn describe(issue: &NavIssue) -> String {
    format!("{:?} {:?} in {}: {}", issue.severity, issue.code, issue.file, issue.args.join(", "))
}
