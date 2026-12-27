//! Checks a map's navigation data against what the game's files always hold.

use std::collections::{HashMap, HashSet};

use sb_io::Result;
use sb_nav::nva::Navmesh;

use super::cost_graph;
use crate::nav_model::gates::{self, GateStatus};
use crate::nav_model::profile::{is_open_world, NO_NAME_ID};
use crate::nav_model::{
    map_uid, model_id_of_name, packed_map_id, quarter_of, set_of, BinderKind, NavIssue, NavIssueCode, NavIssueSeverity,
    NavigationMap, NavmeshFile, NavmeshSet, NvcFile,
};

/// Another map that is open, by its ID.
pub type Neighbours<'a> = dyn Fn(&str) -> Option<&'a NavigationMap> + 'a;

struct Checker<'a> {
    map: &'a NavigationMap,
    /// The name of the map's NVA
    file: String,
    issues: Vec<NavIssue>,
}

/// The issues of a map that is there. `neighbours` finds the maps on the other side of its NVC files; those that aren't
/// open are not looked at.
pub fn validate(map: &NavigationMap, neighbours: &Neighbours) -> Result<Vec<NavIssue>> {
    let mut checker = Checker { map, file: format!("{}.nva", map.map_id), issues: Vec::new() };
    checker.navmeshes();
    checker.node_banks();
    checker.files()?;
    checker.connectors();
    for nvc in &map.nvcs {
        checker.nvc(nvc, neighbours);
    }
    Ok(checker.issues)
}

/// The one issue of a map without an NVA.
pub fn missing_nva(map_id: &str) -> NavIssue {
    NavIssue::new(NavIssueSeverity::Error, NavIssueCode::NvaMissing, format!("{map_id}.nva"), [])
}

/// Marks the issues that the game's own files have too.
pub fn mark_inherited(issues: &mut [NavIssue], vanilla: &[NavIssue]) {
    let key = |issue: &NavIssue| (issue.code, issue.file.clone(), issue.args.clone());
    let known: HashSet<_> = vanilla.iter().map(key).collect();
    for issue in issues {
        issue.is_inherited |= known.contains(&key(issue));
    }
}

macro_rules! args {
    ($($arg:expr),* $(,)?) => { [$($arg.to_string()),*] };
}

impl Checker<'_> {
    /// An issue of a navmesh of the map.
    fn on(
        &mut self,
        entry: &Navmesh,
        severity: NavIssueSeverity,
        code: NavIssueCode,
        args: impl IntoIterator<Item = String>,
    ) -> &mut NavIssue {
        let mut issue = NavIssue::new(severity, code, &self.file, args);
        issue.map_id = Some(self.map.map_id.clone());
        issue.name_id = Some(entry.name_id as u32);
        self.issues.push(issue);
        self.issues.last_mut().unwrap()
    }

    fn navmeshes(&mut self) {
        use NavIssueCode::*;
        use NavIssueSeverity::{Error, Warning};
        let (map, profile) = (self.map, self.map.profile);
        let navmeshes = map.navmeshes();
        if profile.has_map_uid && map_uid(&map.nva).is_none() {
            self.issues.push(NavIssue::new(Error, MapUidMissing, &self.file, []));
        }
        let version = map.nva.navmeshes.as_ref().map_or(0, |section| section.version);

        let mut face_total = 0i32;
        let mut seen = HashSet::new();
        let mut by_name_id = HashMap::new();
        for entry in navmeshes {
            by_name_id.entry(entry.name_id as u32).or_insert(entry);
        }
        for (i, entry) in navmeshes.iter().enumerate() {
            let name_id = entry.name_id as u32;
            let set = set_of(entry, profile);
            let n_entry = by_name_id.get(&profile.unmirror_of(name_id)).copied();
            if name_id != NO_NAME_ID && !seen.insert(name_id) {
                self.on(entry, Error, NameIdDuplicate, args![name_id]);
            }
            match set {
                NavmeshSet::N => {
                    let is_unnamed = name_id == NO_NAME_ID && entry.face_count == 0;
                    let expected = profile.expected_name_id(&map.name_base, i, entry.model_id);
                    if let Some(expected) = expected.filter(|&expected| !is_unnamed && expected != name_id) {
                        self.on(entry, Warning, NameIdRule, args![i, name_id, expected]);
                    }
                }
                NavmeshSet::O => {
                    if n_entry.is_none_or(|n| n.model_id != entry.model_id) {
                        self.on(entry, Warning, OEntryUnpaired, args![name_id, entry.model_id]);
                    }
                }
            }

            // A value for each model in DB_NT, the same in both sets
            let expected = if profile.face_data_index_is_running_total {
                Some(face_total)
            } else {
                n_entry.filter(|_| set == NavmeshSet::O).map(|n| n.face_data_index)
            };
            if let Some(expected) = expected.filter(|&expected| expected != entry.face_data_index) {
                self.on(entry, Error, FaceDataIndex, args![name_id, entry.face_data_index, expected]);
            }
            face_total = face_total.wrapping_add(entry.face_count);

            let name = map.file_name_of(entry);
            if let Some(file) = map.file_of(entry) {
                if file.face_count() as i64 != i64::from(entry.face_count) {
                    self.on(entry, Error, FaceCountMismatch, args![name_id, entry.face_count, name, file.face_count()]);
                }
                // The game takes the ModelID from the file's name, so a file with another one is never found
                if model_id_of_name(&name) != Some(entry.model_id) {
                    self.on(entry, Error, ModelIdName, args![name_id, entry.model_id, name]);
                }
            } else if entry.face_count > 0 {
                self.on(entry, Error, MeshMissing, args![name_id, name]);
            }

            // The game skips an entry with this bit: it never gets a mesh
            if profile.unk4c_means_no_faces && entry.unk4c & 1 != 0 && entry.face_count > 0 {
                self.on(entry, Error, PlaceholderHasFaces, args![name_id, entry.face_count]);
            }
            // Quarters are only read from version 4
            if let Some(quarter) = quarter_of(entry, profile).filter(|_| version < 4) {
                self.on(entry, Warning, QuarterIgnored, args![name_id, quarter, version]);
            }
            self.gates(i, entry);
        }
    }

    fn gates(&mut self, owner: usize, entry: &Navmesh) {
        use NavIssueCode::*;
        use NavIssueSeverity::{Error, Warning};
        let map = self.map;
        let id = entry.name_id as u32;
        let count = entry.gate_nodes.len();
        if count > map.profile.max_gates() {
            self.on(entry, Error, GateCount, args![id, count]);
        }
        for (g, gate) in entry.gate_nodes.iter().enumerate() {
            let target = usize::try_from(gate.connected_navmesh_index).ok();
            let Some((target, other)) = target.and_then(|i| Some((i, map.navmeshes().get(i)?))) else {
                let args = args![id, gate.connected_navmesh_index, map.navmeshes().len()];
                self.on(entry, Warning, GateNodeNavmeshIndex, args).gate = Some(g);
                continue;
            };
            let other = other.name_id as u32;
            match gates::status(map, owner, g) {
                GateStatus::Unpaired => self.on(entry, Warning, GateUnpaired, args![id, g, other]).gate = Some(g),
                GateStatus::Broken if gates::neighbours(map, owner).contains(&target) => {
                    self.on(entry, Error, GatePairBroken, args![id, g, other, gate.node_sub_id]).gate = Some(g);
                }
                GateStatus::Broken => self.on(entry, Error, GateNotConnected, args![id, g, other]).gate = Some(g),
                GateStatus::Paired | GateStatus::UnpairedFull => {}
            }

            let costs = &gate.neighbour_gate_node_costs;
            if costs.len() != map.profile.gate_cost_slots(count) {
                self.on(entry, Error, GateCostCount, args![id, g, costs.len()]).gate = Some(g);
            }
            if let Some(cost) = costs.get(g).filter(|&&cost| cost != 0) {
                self.on(entry, Error, GateCostSelf, args![id, g, cost]).gate = Some(g);
            }
            for (h, other) in entry.gate_nodes.iter().enumerate().skip(g + 1) {
                let (there, back) = (costs.get(h), other.neighbour_gate_node_costs.get(g));
                if let (Some(&there), Some(&back)) = (there, back) {
                    if there != back {
                        let args = args![id, g, h, there as u16, back as u16];
                        self.on(entry, Warning, GateCostAsymmetric, args).gate = Some(g);
                    }
                }
            }
        }
    }

    fn node_banks(&mut self) {
        let map = self.map;
        for bank in map.node_banks() {
            for face in &bank.faces {
                let name_id = face.collision_id as u32;
                let Some(entry) = map.find_navmesh(face.collision_id).map(|i| &map.navmeshes()[i]) else {
                    let args = args![bank.bank_id, name_id];
                    let code = NavIssueCode::NodeBankNavmeshMissing;
                    self.issues.push(NavIssue::new(NavIssueSeverity::Error, code, &self.file, args));
                    continue;
                };
                let faces = face_count(entry, map.file_of(entry));
                if !(0..faces).contains(&i64::from(face.face_index)) {
                    let args = args![bank.bank_id, name_id, face.face_index, faces];
                    self.on(entry, NavIssueSeverity::Error, NavIssueCode::NodeBankFaceRange, args);
                }
            }
        }
    }

    fn files(&mut self) -> Result<()> {
        use NavIssueCode::*;
        use NavIssueSeverity::{Error, Warning};
        let map = self.map;
        let mut owners = HashMap::new();
        for entry in map.navmeshes() {
            owners.entry(map.file_name_of(entry)).or_insert(entry.name_id as u32);
        }
        for (key, file) in &map.files {
            let mut found = Vec::new();
            if map.profile.has_face_tree && file.face_count() > 0 && !file.has_mediator {
                found.push((Warning, MediatorMissing, args![file.face_count()].to_vec()));
            }
            // With another graph the game's long paths go through faces that aren't there
            if let (Some(mesh), Some(graph)) = (&file.mesh, cost_graph::of(&file.document)?) {
                if let Some(problem) = cost_graph::check(&graph, mesh)? {
                    found.push((Error, CostGraphMismatch, vec![problem]));
                }
            }
            // The game reads the set and the quarter from the ID in the binder, not from the name
            if let Some(id) = file.binder_id {
                let kinds = [BinderKind::of_id(id), BinderKind::of_name(&file.name)];
                if kinds[0] != kinds[1] {
                    let [actual, expected] =
                        kinds.map(|kind| kind.map_or_else(|| "-".to_owned(), |kind| kind.to_string()));
                    found.push((Error, BinderIdRange, vec![id.to_string(), actual, expected]));
                }
            }
            for (severity, code, args) in found {
                let mut issue = NavIssue::new(severity, code, format!("{}.hkx", file.name), args);
                issue.map_id = Some(map.map_id.clone());
                issue.name_id = owners.get(key).copied();
                self.issues.push(issue);
            }
        }
        Ok(())
    }

    fn connectors(&mut self) {
        let map = self.map;
        let file = self.file.clone();
        for connector in map.connectors() {
            let a = self.end(&file, map, connector.main_name_id);
            let b = self.end(&file, map, connector.target_name_id);
            for c in &connector.nav_mesh_connections {
                self.side(&file, a, c.face_index, c.edge_index);
                self.side(&file, b, c.opposite_face_index, c.opposite_edge_index);
            }
        }
    }

    fn nvc(&mut self, nvc: &NvcFile, neighbours: &Neighbours) {
        use NavIssueCode::*;
        use NavIssueSeverity::{Error, Warning};
        let file = format!("{}.nvc", nvc.name);
        let (a, b) = (nvc.map_a(), nvc.map_b());
        let other = neighbours(nvc.opposite(&self.map.map_id));
        let maps = if a == self.map.map_id { [Some(self.map), other] } else { [other, Some(self.map)] };

        // The game asks for one file for two maps, that with the smaller packed ID first
        if matches!((packed_map_id(a), packed_map_id(b)), (Some(a), Some(b)) if a > b) {
            self.issues.push(NavIssue::new(Error, NvcNameOrder, &file, args![a, b]));
        }
        // A tile of the open world asks for the files of the eight around it. No game file names others
        if is_open_world(a) && is_open_world(b) && !are_grid_neighbours(a, b) {
            self.issues.push(NavIssue::new(Warning, NvcNotRequested, &file, args![a, b]));
        }
        for (map, uid) in maps.into_iter().zip([nvc.nvc.map_uid, nvc.nvc.opposite_map_uid]) {
            let Some(map) = map else { continue };
            if let Some(expected) = map_uid(&map.nva).filter(|&expected| expected != uid) {
                self.issues.push(NavIssue::new(Error, NvcMapUid, &file, args![map.map_id, uid, expected]));
            }
        }
        for connector in &nvc.nvc.connectors {
            let a = maps[0].and_then(|map| self.end(&file, map, connector.main_name_id));
            let b = maps[1].and_then(|map| self.end(&file, map, connector.target_name_id));
            for c in &connector.nav_mesh_connections {
                self.side(&file, a, c.face_index, c.edge_index);
                self.side(&file, b, c.opposite_face_index, c.opposite_edge_index);
            }
        }
    }

    /// The navmesh on one side of a connector, which must be there.
    fn end<'m>(&mut self, file: &str, map: &'m NavigationMap, name_id: i32) -> Option<Side<'m>> {
        let entry = map.find_navmesh(name_id).map(|i| &map.navmeshes()[i]);
        if entry.is_none() {
            let args = args![name_id as u32, map.map_id];
            let code = NavIssueCode::ConnectorNavmeshMissing;
            self.issues.push(NavIssue::new(NavIssueSeverity::Error, code, file, args));
        }
        entry.map(|entry| Side { map, entry, file: map.file_of(entry) })
    }

    /// Checks that one side of a connection names a face and one of its edges.
    fn side(&mut self, file: &str, side: Option<Side>, face: i32, edge: i32) {
        let Some(Side { map, entry, file: mesh_file }) = side else { return };
        let name_id = entry.name_id as u32;
        let count = face_count(entry, mesh_file);
        let index = usize::try_from(face).ok();
        let mut issue = if !(0..count).contains(&i64::from(face)) {
            let args = args![name_id, face, count];
            NavIssue::new(NavIssueSeverity::Error, NavIssueCode::ConnectionFaceRange, file, args)
        } else {
            let mesh = mesh_file.and_then(|file| file.mesh.as_ref());
            let Some(f) = mesh.and_then(|mesh| mesh.faces.get(index?)) else { return };
            if super::user_edges::has_edge(f, edge) {
                return;
            }
            let args = args![name_id, face, edge];
            let mut issue = NavIssue::new(NavIssueSeverity::Error, NavIssueCode::ConnectionEdgeNotOnFace, file, args);
            issue.face = index;
            issue
        };
        issue.map_id = Some(map.map_id.clone());
        issue.name_id = Some(name_id);
        self.issues.push(issue);
    }
}

/// A navmesh that a connector names.
#[derive(Clone, Copy)]
struct Side<'a> {
    map: &'a NavigationMap,
    entry: &'a Navmesh,
    file: Option<&'a NavmeshFile>,
}

fn face_count(entry: &Navmesh, file: Option<&NavmeshFile>) -> i64 {
    file.map_or(i64::from(entry.face_count), |file| file.face_count() as i64)
}

fn are_grid_neighbours(a: &str, b: &str) -> bool {
    let (Some(a), Some(b)) = (packed_map_id(a), packed_map_id(b)) else { return false };
    let [x, z] = [16, 8].map(|shift| (a >> shift & 0xFF).abs_diff(b >> shift & 0xFF));
    a >> 24 == b >> 24 && x <= 1 && z <= 1 && (x | z) != 0
}
